//! Low-level input hooks (WH_MOUSE_LL + WH_KEYBOARD_LL).
//!
//! Port of the hook thread + callbacks in `Skypro.Core/Input/InputRelayEngine.cs`.
//! Callbacks are lock-free: they only read atomics, classify the event with pure
//! `decide_*_hook` functions and enqueue onto `relay::queue()`. Swallowing is
//! gated by `relay::swallow_enabled()` (an atomic refreshed by the relay poll
//! thread only when the hub flag is on, the relay is running and the VHID
//! backend reports cached-ready), so a hook callback never touches a mutex.
//!
//! G-29 self-recovery: `self_check_tick()` is called by the relay poll thread;
//! when hooks are wanted but not live it triggers a throttled reinstall.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use crate::relay::{self, RelayItem, DEFAULT_QUEUE_CAPACITY};
use crate::vhid;
use crate::{ffi, log};

pub const VK_PACKET: u32 = 0xE7;
pub const HOOK_INSTALL_TIMEOUT_MS: u32 = 2000;
pub const SELF_CHECK_RETRY_MS: u32 = 5000;
const STOP_WAIT_STEP_MS: u32 = 10;
const STOP_WAIT_ATTEMPTS: u32 = 150;

static HOOKS_SHOULD_RUN: AtomicBool = AtomicBool::new(false);
static HOOKS_READY: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ALIVE: AtomicBool = AtomicBool::new(false);
static HOOK_TID: AtomicU32 = AtomicU32::new(0);
static LAST_RECOVERY_TICK: AtomicU64 = AtomicU64::new(0);
static MS_HOOK: AtomicIsize = AtomicIsize::new(0);
static KBD_HOOK: AtomicIsize = AtomicIsize::new(0);
/// R11: manual-reset event signalled by the hook thread when `HOOKS_READY` has
/// its final value (success or rollback), so `install()` waits on the event
/// instead of polling HOOKS_READY in 10 ms `Sleep` steps (was 10-20 ms of the
/// startup path).
static HOOK_READY_EVENT: AtomicIsize = AtomicIsize::new(0);

static HOOK_HANDLE: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static HOOK_LIFE: Mutex<()> = Mutex::new(());

fn now_tick() -> u32 {
    unsafe { ffi::GetTickCount() }
}

fn ready_event() -> ffi::HANDLE {
    let ev = HOOK_READY_EVENT.load(Ordering::Acquire);
    if ev != 0 {
        return ev;
    }
    let created = unsafe { ffi::CreateEventW(std::ptr::null_mut(), 1, 0, std::ptr::null()) };
    if created == 0 {
        return 0;
    }
    match HOOK_READY_EVENT.compare_exchange(0, created, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => created,
        Err(prev) => {
            unsafe { ffi::CloseHandle(created) };
            prev
        }
    }
}

fn signal_ready() {
    let ev = HOOK_READY_EVENT.load(Ordering::Acquire);
    if ev != 0 {
        unsafe { ffi::SetEvent(ev) };
    }
}

// ---------------------------------------------------------------------------
// Pure classification (unit-testable, no Win32 state)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseDecision {
    PassThrough,
    ResetAllAndPassThrough,
    Swallow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyDecision {
    PassThrough,
    ResetAllAndPassThrough,
    UnicodePassthrough,
    Swallow,
}

pub fn mouse_injected(flags: u32) -> bool {
    (flags & (ffi::LLMHF_INJECTED | ffi::LLMHF_LOWER_IL_INJECTED)) != 0
}

pub fn key_injected(flags: u32) -> bool {
    (flags & (ffi::LLKHF_INJECTED | ffi::LLKHF_LOWER_IL_INJECTED)) != 0
}

/// O-9: true when a low-level hook event carries this process's own relay tag
/// (`vhid::RELAY_EXTRA_INFO`, written to every Interception stroke's
/// `information`). The tag can reach `dwExtraInfo` as the zero-extended u32 or
/// sign-extended; accept both. Mirrors macOS `sd_event_tap.m`'s
/// `isVHIDOrigin` guard: our own relayed hardware-level events pass through
/// untouched and never trigger the physical-input ResetAll.
pub fn is_self_relay_extra(extra_info: usize) -> bool {
    let m = vhid::RELAY_EXTRA_INFO as usize;
    extra_info == m || extra_info == (vhid::RELAY_EXTRA_INFO as i32 as isize as usize)
}

pub fn is_mouse_button_down(msg: u32) -> bool {
    matches!(msg, ffi::WM_LBUTTONDOWN | ffi::WM_RBUTTONDOWN | ffi::WM_MBUTTONDOWN)
}

pub fn is_mouse_relay_msg(msg: u32) -> bool {
    matches!(
        msg,
        ffi::WM_MOUSEMOVE
            | ffi::WM_LBUTTONDOWN
            | ffi::WM_LBUTTONUP
            | ffi::WM_RBUTTONDOWN
            | ffi::WM_RBUTTONUP
            | ffi::WM_MBUTTONDOWN
            | ffi::WM_MBUTTONUP
            | ffi::WM_MOUSEWHEEL
            | ffi::WM_MOUSEHWHEEL
    )
}

pub fn is_key_msg(msg: u32) -> bool {
    matches!(msg, ffi::WM_KEYDOWN | ffi::WM_KEYUP | ffi::WM_SYSKEYDOWN | ffi::WM_SYSKEYUP)
}

/// Build a relay item from a low-level mouse message. `None` for messages the
/// relay does not forward.
pub fn build_mouse_item(msg: u32, x: i32, y: i32, mouse_data: u32) -> Option<RelayItem> {
    match msg {
        ffi::WM_MOUSEMOVE => Some(RelayItem::mouse_move(x, y)),
        ffi::WM_LBUTTONDOWN => Some(RelayItem::mouse_button(x, y, vhid::BTN_LEFT, true)),
        ffi::WM_LBUTTONUP => Some(RelayItem::mouse_button(x, y, vhid::BTN_LEFT, false)),
        ffi::WM_RBUTTONDOWN => Some(RelayItem::mouse_button(x, y, vhid::BTN_RIGHT, true)),
        ffi::WM_RBUTTONUP => Some(RelayItem::mouse_button(x, y, vhid::BTN_RIGHT, false)),
        ffi::WM_MBUTTONDOWN => Some(RelayItem::mouse_button(x, y, vhid::BTN_MIDDLE, true)),
        ffi::WM_MBUTTONUP => Some(RelayItem::mouse_button(x, y, vhid::BTN_MIDDLE, false)),
        ffi::WM_MOUSEWHEEL => Some(RelayItem::mouse_wheel(x, y, relay::wheel_delta(mouse_data), false)),
        ffi::WM_MOUSEHWHEEL => Some(RelayItem::mouse_wheel(x, y, relay::wheel_delta(mouse_data), true)),
        _ => None,
    }
}

/// Mouse hook decision.
/// - physical (not injected): a button-down while virtual state is held resets
///   the virtual state, everything else passes straight through (G-25).
///   An own-relay-tagged event (`extra_info == RELAY_EXTRA_INFO`) is NOT
///   physical: it passes through without the reset (O-9).
/// - injected: swallowed only when the relay gate is open; physical events are
///   never swallowed.
pub fn decide_mouse_hook(msg: u32, flags: u32, extra_info: usize, virtual_held: bool, swallow: bool) -> MouseDecision {
    if !mouse_injected(flags) {
        if is_mouse_button_down(msg) && virtual_held && !is_self_relay_extra(extra_info) {
            return MouseDecision::ResetAllAndPassThrough;
        }
        return MouseDecision::PassThrough;
    }
    if !swallow || !is_mouse_relay_msg(msg) {
        return MouseDecision::PassThrough;
    }
    MouseDecision::Swallow
}

/// Keyboard hook decision.
/// - physical: Esc-down while virtual state is held resets it (G-25); all pass.
///   Own-relay-tagged events pass without the reset (O-9).
/// - injected: passthrough VKs (VK_PACKET unicode, IME/process keys) always
///   pass; otherwise swallowed only when the relay gate is open and the VK maps
///   to a HID usage or modifier bit.
pub fn decide_keyboard_hook(msg: u32, vk: u32, flags: u32, extra_info: usize, virtual_held: bool, swallow: bool) -> KeyDecision {
    if !is_key_msg(msg) {
        return KeyDecision::PassThrough;
    }
    let is_up = (flags & ffi::LLKHF_UP) != 0;
    if !key_injected(flags) {
        if !is_up && vk as usize == ffi::VK_ESCAPE && virtual_held && !is_self_relay_extra(extra_info) {
            return KeyDecision::ResetAllAndPassThrough;
        }
        return KeyDecision::PassThrough;
    }
    if vhid::is_passthrough_vk(vk) {
        return if vk == VK_PACKET { KeyDecision::UnicodePassthrough } else { KeyDecision::PassThrough };
    }
    if !swallow {
        return KeyDecision::PassThrough;
    }
    let extended = (flags & ffi::LLKHF_EXTENDED) != 0;
    if vhid::vk_to_modifier_bit(vk) == 0 && vhid::vk_to_hid_usage(vk, extended) == 0 {
        return KeyDecision::PassThrough;
    }
    KeyDecision::Swallow
}

// ---------------------------------------------------------------------------
// Hook callbacks (lock-free)
// ---------------------------------------------------------------------------

fn call_next(hook: isize, code: i32, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    unsafe { ffi::CallNextHookEx(hook, code, wp, lp) }
}

extern "system" fn mouse_hook_proc(code: i32, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    let hook = MS_HOOK.load(Ordering::Relaxed);
    if code < 0 || lp == 0 {
        return call_next(hook, code, wp, lp);
    }
    let info = unsafe { &*(lp as *const ffi::MSLLHOOKSTRUCT) };
    let msg = wp as u32;
    if !mouse_injected(info.flags) {
        relay::bump_physical_fast_path();
        relay::note_physical_activity(now_tick());
    }
    match decide_mouse_hook(msg, info.flags, info.dwExtraInfo, relay::virtual_held(), relay::swallow_enabled()) {
        MouseDecision::PassThrough => call_next(hook, code, wp, lp),
        MouseDecision::ResetAllAndPassThrough => {
            relay::enqueue_reset_all();
            call_next(hook, code, wp, lp)
        }
        MouseDecision::Swallow => match build_mouse_item(msg, info.pt.x, info.pt.y, info.mouseData) {
            Some(item) => {
                relay::enqueue_from_hook(item);
                1
            }
            None => call_next(hook, code, wp, lp),
        },
    }
}

extern "system" fn keyboard_hook_proc(code: i32, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    let hook = KBD_HOOK.load(Ordering::Relaxed);
    if code < 0 || lp == 0 {
        return call_next(hook, code, wp, lp);
    }
    let info = unsafe { &*(lp as *const ffi::KBDLLHOOKSTRUCT) };
    let msg = wp as u32;
    if !key_injected(info.flags) {
        relay::bump_physical_fast_path();
        relay::note_physical_activity(now_tick());
    }
    match decide_keyboard_hook(msg, info.vkCode, info.flags, info.dwExtraInfo, relay::virtual_held(), relay::swallow_enabled()) {
        KeyDecision::PassThrough => call_next(hook, code, wp, lp),
        KeyDecision::UnicodePassthrough => {
            relay::bump_unicode_passthrough();
            call_next(hook, code, wp, lp)
        }
        KeyDecision::ResetAllAndPassThrough => {
            relay::enqueue_reset_all();
            call_next(hook, code, wp, lp)
        }
        KeyDecision::Swallow => {
            let is_up = (info.flags & ffi::LLKHF_UP) != 0;
            let extended = (info.flags & ffi::LLKHF_EXTENDED) != 0;
            relay::enqueue_from_hook(RelayItem::key(info.vkCode, extended, !is_up));
            1
        }
    }
}

// ---------------------------------------------------------------------------
// Hook thread lifecycle
// ---------------------------------------------------------------------------

fn hook_thread() {
    HOOK_THREAD_ALIVE.store(true, Ordering::Release);
    unsafe { ffi::SetThreadPriority(ffi::GetCurrentThread(), ffi::THREAD_PRIORITY_HIGHEST) };
    let hmod = unsafe { ffi::GetModuleHandleW(std::ptr::null()) };
    let mouse = unsafe { ffi::SetWindowsHookExW(ffi::WH_MOUSE_LL, mouse_hook_proc, hmod, 0) };
    let kbd = if mouse != 0 {
        unsafe { ffi::SetWindowsHookExW(ffi::WH_KEYBOARD_LL, keyboard_hook_proc, hmod, 0) }
    } else {
        0
    };
    if mouse == 0 || kbd == 0 {
        if mouse != 0 {
            unsafe { ffi::UnhookWindowsHookEx(mouse) };
        }
        if kbd != 0 {
            unsafe { ffi::UnhookWindowsHookEx(kbd) };
        }
        HOOKS_READY.store(false, Ordering::Release);
        HOOK_TID.store(0, Ordering::Release);
        HOOK_THREAD_ALIVE.store(false, Ordering::Release);
        log::log_line("input-relay: failed to install both WH_MOUSE_LL and WH_KEYBOARD_LL; rolled back");
        signal_ready();
        return;
    }
    MS_HOOK.store(mouse, Ordering::Relaxed);
    KBD_HOOK.store(kbd, Ordering::Relaxed);
    HOOK_TID.store(unsafe { ffi::GetCurrentThreadId() }, Ordering::Release);
    HOOKS_READY.store(true, Ordering::Release);
    signal_ready();
    log::log_line(&format!(
        "input-relay: WH_MOUSE_LL + WH_KEYBOARD_LL installed (async queue cap={})",
        DEFAULT_QUEUE_CAPACITY
    ));
    if HOOKS_SHOULD_RUN.load(Ordering::Acquire) {
        let mut msg: ffi::MSG = unsafe { std::mem::zeroed() };
        while unsafe { ffi::GetMessageW(&mut msg, 0, 0, 0) } > 0 {
            unsafe {
                ffi::TranslateMessage(&msg);
                ffi::DispatchMessageW(&msg);
            }
        }
    }
    unsafe { ffi::UnhookWindowsHookEx(mouse) };
    unsafe { ffi::UnhookWindowsHookEx(kbd) };
    MS_HOOK.store(0, Ordering::Relaxed);
    KBD_HOOK.store(0, Ordering::Relaxed);
    HOOKS_READY.store(false, Ordering::Release);
    HOOK_TID.store(0, Ordering::Release);
    HOOK_THREAD_ALIVE.store(false, Ordering::Release);
    log::log_line("input-relay: hooks uninstalled cleanly");
}

fn stop_thread() {
    HOOKS_SHOULD_RUN.store(false, Ordering::Release);
    let handle = {
        let mut g = HOOK_HANDLE.lock().unwrap_or_else(|e| e.into_inner());
        g.take()
    };
    if let Some(h) = handle {
        // Post WM_QUIT repeatedly until the thread exits: covers the window
        // where the hook thread has not created its message queue yet.
        for _ in 0..STOP_WAIT_ATTEMPTS {
            let tid = HOOK_TID.load(Ordering::Acquire);
            if tid != 0 {
                unsafe { ffi::PostThreadMessageW(tid, ffi::WM_QUIT, 0, 0) };
            }
            if !HOOK_THREAD_ALIVE.load(Ordering::Acquire) {
                break;
            }
            unsafe { ffi::Sleep(STOP_WAIT_STEP_MS) };
        }
        let _ = h.join();
    }
    HOOKS_READY.store(false, Ordering::Release);
    HOOK_TID.store(0, Ordering::Release);
}

fn install_inner() -> bool {
    HOOKS_SHOULD_RUN.store(true, Ordering::Release);
    {
        let mut g = HOOK_HANDLE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = g.take() {
            let _ = old.join();
        }
        HOOKS_READY.store(false, Ordering::Release);
        let ev = ready_event();
        if ev != 0 {
            unsafe { ffi::ResetEvent(ev) };
        }
        match thread::Builder::new().name("skyultra-hooks".to_string()).spawn(hook_thread) {
            Ok(h) => *g = Some(h),
            Err(e) => {
                log::log_line(&format!("input-relay: spawn hook thread failed: {}", e));
                return false;
            }
        }
    }
    // R11: wait for the hook thread's ready event (signalled once HOOKS_READY
    // has its final value) instead of polling in 10 ms steps.
    let ev = ready_event();
    if ev != 0 {
        unsafe { ffi::WaitForSingleObject(ev, HOOK_INSTALL_TIMEOUT_MS) };
        return HOOKS_READY.load(Ordering::Acquire);
    }
    // Fallback (event creation failed): step-poll, as before.
    let start = now_tick();
    while now_tick().wrapping_sub(start) < HOOK_INSTALL_TIMEOUT_MS {
        if HOOKS_READY.load(Ordering::Acquire) {
            return true;
        }
        if !HOOK_THREAD_ALIVE.load(Ordering::Acquire) {
            unsafe { ffi::Sleep(STOP_WAIT_STEP_MS) };
            if !HOOK_THREAD_ALIVE.load(Ordering::Acquire) {
                return HOOKS_READY.load(Ordering::Acquire);
            }
        }
        unsafe { ffi::Sleep(STOP_WAIT_STEP_MS) };
    }
    HOOKS_READY.load(Ordering::Acquire)
}

/// Install both hooks and wait (up to 2s) until they are live.
pub fn install() -> bool {
    let _life = HOOK_LIFE.lock().unwrap_or_else(|e| e.into_inner());
    if HOOKS_READY.load(Ordering::Acquire) {
        HOOKS_SHOULD_RUN.store(true, Ordering::Release);
        return true;
    }
    install_inner()
}

/// Tear down and install both hooks again.
pub fn reinstall() -> bool {
    let _life = HOOK_LIFE.lock().unwrap_or_else(|e| e.into_inner());
    stop_thread();
    install_inner()
}

pub fn is_ready() -> bool {
    HOOKS_READY.load(Ordering::Acquire)
}

/// G-26 shutdown fallback: stop the hook thread if it is still around.
pub fn shutdown() {
    let _life = HOOK_LIFE.lock().unwrap_or_else(|e| e.into_inner());
    stop_thread();
}

/// G-29: called from the relay poll thread. If hooks are wanted but not live,
/// schedule a reinstall on a helper thread (throttled to one attempt per 5s).
pub fn self_check_tick() {
    if !HOOKS_SHOULD_RUN.load(Ordering::Acquire) || HOOKS_READY.load(Ordering::Acquire) {
        return;
    }
    let now = now_tick() as u64;
    let last = LAST_RECOVERY_TICK.load(Ordering::Acquire);
    if last != 0 && now.saturating_sub(last) < SELF_CHECK_RETRY_MS as u64 {
        return;
    }
    LAST_RECOVERY_TICK.store(now, Ordering::Release);
    log::log_line("input-relay: hooks self-check failed; reinstalling WH_MOUSE_LL + WH_KEYBOARD_LL");
    let _ = thread::Builder::new().name("skyultra-hooks-recover".to_string()).spawn(|| {
        let _ = reinstall();
    });
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hooks_decide_mouse_physical_passes_and_resets() {
        assert_eq!(decide_mouse_hook(ffi::WM_MOUSEMOVE, 0, 0, false, true), MouseDecision::PassThrough);
        assert_eq!(decide_mouse_hook(ffi::WM_LBUTTONDOWN, 0, 0, false, true), MouseDecision::PassThrough);
        assert_eq!(decide_mouse_hook(ffi::WM_LBUTTONDOWN, 0, 0, true, true), MouseDecision::ResetAllAndPassThrough);
        assert_eq!(decide_mouse_hook(ffi::WM_RBUTTONDOWN, 0, 0, true, false), MouseDecision::ResetAllAndPassThrough);
        assert_eq!(decide_mouse_hook(ffi::WM_MBUTTONDOWN, 0, 0, true, true), MouseDecision::ResetAllAndPassThrough);
        assert_eq!(decide_mouse_hook(ffi::WM_LBUTTONUP, 0, 0, true, true), MouseDecision::PassThrough);
        // Physical events are never swallowed even if gate is open.
        assert_eq!(decide_mouse_hook(ffi::WM_MOUSEMOVE, 0, 0, true, true), MouseDecision::PassThrough);
    }

    #[test]
    fn hooks_decide_mouse_injected_requires_swallow() {
        assert_eq!(decide_mouse_hook(ffi::WM_MOUSEMOVE, ffi::LLMHF_INJECTED, 0, false, false), MouseDecision::PassThrough);
        assert_eq!(decide_mouse_hook(ffi::WM_MOUSEMOVE, ffi::LLMHF_INJECTED, 0, false, true), MouseDecision::Swallow);
        assert_eq!(
            decide_mouse_hook(ffi::WM_LBUTTONDOWN, ffi::LLMHF_LOWER_IL_INJECTED, 0, false, true),
            MouseDecision::Swallow
        );
        assert_eq!(
            decide_mouse_hook(ffi::WM_LBUTTONDOWN, ffi::LLMHF_INJECTED | ffi::LLMHF_LOWER_IL_INJECTED, 0, true, true),
            MouseDecision::Swallow
        );
        // Injected button-down is not a physical reset trigger.
        assert_eq!(decide_mouse_hook(ffi::WM_LBUTTONDOWN, ffi::LLMHF_INJECTED, 0, true, false), MouseDecision::PassThrough);
        // Non-relay messages always pass.
        assert_eq!(decide_mouse_hook(0x0209, ffi::LLMHF_INJECTED, 0, true, true), MouseDecision::PassThrough);
    }

    #[test]
    fn hooks_build_mouse_item_buttons_and_wheel() {
        let mv = build_mouse_item(ffi::WM_MOUSEMOVE, 10, 20, 0).unwrap();
        assert_eq!((mv.kind, mv.x, mv.y), (relay::KIND_MOUSE_MOVE, 10, 20));
        let ld = build_mouse_item(ffi::WM_LBUTTONDOWN, 5, 6, 0).unwrap();
        assert_eq!((ld.kind, ld.button_mask, ld.down), (relay::KIND_MOUSE_BUTTON, vhid::BTN_LEFT, true));
        let lu = build_mouse_item(ffi::WM_LBUTTONUP, 5, 6, 0).unwrap();
        assert_eq!((lu.button_mask, lu.down), (vhid::BTN_LEFT, false));
        let rd = build_mouse_item(ffi::WM_RBUTTONDOWN, 1, 2, 0).unwrap();
        assert_eq!((rd.button_mask, rd.down), (vhid::BTN_RIGHT, true));
        let ru = build_mouse_item(ffi::WM_RBUTTONUP, 1, 2, 0).unwrap();
        assert_eq!((ru.button_mask, ru.down), (vhid::BTN_RIGHT, false));
        let md = build_mouse_item(ffi::WM_MBUTTONDOWN, 1, 2, 0).unwrap();
        assert_eq!((md.button_mask, md.down), (vhid::BTN_MIDDLE, true));
        let mu = build_mouse_item(ffi::WM_MBUTTONUP, 1, 2, 0).unwrap();
        assert_eq!((mu.button_mask, mu.down), (vhid::BTN_MIDDLE, false));
        let w = build_mouse_item(ffi::WM_MOUSEWHEEL, 3, 4, 120 << 16).unwrap();
        assert_eq!((w.kind, w.wheel_delta, w.x, w.y), (relay::KIND_MOUSE_WHEEL, 1, 3, 4));
        let hw = build_mouse_item(ffi::WM_MOUSEHWHEEL, 3, 4, (-120i16 as u16 as u32) << 16).unwrap();
        assert_eq!((hw.kind, hw.wheel_delta), (relay::KIND_MOUSE_HWHEEL, -1));
        assert!(build_mouse_item(0x0200 + 0x99, 0, 0, 0).is_none());
    }

    #[test]
    fn hooks_decide_keyboard_physical_and_escape() {
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0x41, 0, 0, true, true), KeyDecision::PassThrough);
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYDOWN, ffi::VK_ESCAPE as u32, 0, 0, true, true),
            KeyDecision::ResetAllAndPassThrough
        );
        assert_eq!(
            decide_keyboard_hook(ffi::WM_SYSKEYDOWN, ffi::VK_ESCAPE as u32, 0, 0, true, false),
            KeyDecision::ResetAllAndPassThrough
        );
        // Esc up is not a reset; Esc with nothing held is not a reset.
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYUP, ffi::VK_ESCAPE as u32, ffi::LLKHF_UP, 0, true, true),
            KeyDecision::PassThrough
        );
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYDOWN, ffi::VK_ESCAPE as u32, 0, 0, false, true),
            KeyDecision::PassThrough
        );
        // Non-key messages pass.
        assert_eq!(decide_keyboard_hook(ffi::WM_MOUSEMOVE, 0x41, 0, 0, true, true), KeyDecision::PassThrough);
    }

    #[test]
    fn hooks_decide_keyboard_injected_swallow_matrix() {
        let inj = ffi::LLKHF_INJECTED;
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0x41, inj, 0, false, false), KeyDecision::PassThrough);
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0x41, inj, 0, false, true), KeyDecision::Swallow);
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYUP, 0x41, inj | ffi::LLKHF_UP, 0, false, true), KeyDecision::Swallow);
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYDOWN, 0x41, ffi::LLKHF_LOWER_IL_INJECTED, 0, false, true),
            KeyDecision::Swallow
        );
        // Modifier and extended key mappings stay swallowable.
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0xA0, inj, 0, false, true), KeyDecision::Swallow);
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYDOWN, 0x0D, inj | ffi::LLKHF_EXTENDED, 0, false, true),
            KeyDecision::Swallow
        );
        // Passthrough VKs always pass: VK_PACKET counts unicode, others silent.
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYDOWN, VK_PACKET, inj, 0, false, true),
            KeyDecision::UnicodePassthrough
        );
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0x5F, inj, 0, false, true), KeyDecision::PassThrough);
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0xAD, inj, 0, false, true), KeyDecision::PassThrough);
        // Unmapped VK passes even with the gate open.
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0xFF, inj, 0, false, true), KeyDecision::PassThrough);
        // Physical events are never swallowed.
        assert_eq!(decide_keyboard_hook(ffi::WM_KEYDOWN, 0x41, 0, 0, false, true), KeyDecision::PassThrough);
    }

    #[test]
    fn hooks_self_relay_tag_is_not_physical() {
        // O-9: a non-injected event tagged with our own relay marker is the relayed
        // hardware-level stroke, not real hardware input: no ResetAll, no swallow.
        let tag = vhid::RELAY_EXTRA_INFO as usize;
        let tagged_esc = vhid::RELAY_EXTRA_INFO as i32 as isize as usize;
        assert!(is_self_relay_extra(tag));
        assert!(is_self_relay_extra(tagged_esc));
        assert!(!is_self_relay_extra(0));
        assert!(!is_self_relay_extra(0x8080_8080));
        // Relayed button-down while virtual state is held: pass through (no reset).
        assert_eq!(
            decide_mouse_hook(ffi::WM_LBUTTONDOWN, 0, tag, true, true),
            MouseDecision::PassThrough
        );
        assert_eq!(
            decide_mouse_hook(ffi::WM_RBUTTONDOWN, 0, tag, true, true),
            MouseDecision::PassThrough
        );
        // Untagged physical button-down still resets.
        assert_eq!(
            decide_mouse_hook(ffi::WM_LBUTTONDOWN, 0, 0, true, true),
            MouseDecision::ResetAllAndPassThrough
        );
        // A different extra-info value is not our tag.
        assert_eq!(
            decide_mouse_hook(ffi::WM_LBUTTONDOWN, 0, 0x1234, true, true),
            MouseDecision::ResetAllAndPassThrough
        );
        // Injected events ignore the tag (injected wins, as on macOS f41 != 0).
        assert_eq!(
            decide_mouse_hook(ffi::WM_LBUTTONDOWN, ffi::LLMHF_INJECTED, tag, true, true),
            MouseDecision::Swallow
        );
        // Relayed Esc-down passes without reset; untagged Esc still resets.
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYDOWN, ffi::VK_ESCAPE as u32, 0, tag, true, true),
            KeyDecision::PassThrough
        );
        assert_eq!(
            decide_keyboard_hook(ffi::WM_KEYDOWN, ffi::VK_ESCAPE as u32, 0, 0, true, true),
            KeyDecision::ResetAllAndPassThrough
        );
    }

    #[test]
    fn hooks_ready_flag_defaults_off() {
        assert!(!is_ready());
        assert!(!HOOKS_SHOULD_RUN.load(Ordering::Acquire));
    }
}
