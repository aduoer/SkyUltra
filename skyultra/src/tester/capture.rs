//! Low-level input capture: WH_MOUSE_LL / WH_KEYBOARD_LL hook thread plus
//! Raw Input device tracking (hDevice). Events are queued and the UI thread
//! is woken with `WM_APP_HOOK`; the UI drains them on a 20 ms timer.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::classifier;
use crate::ffi::{self, Handle, Hwnd};
use crate::models::{HookEvent, InputKind};

static HOOK_QUEUE: Mutex<Vec<HookEvent>> = Mutex::new(Vec::new());
static WAKE_HWND: AtomicIsize = AtomicIsize::new(0);
static WAKE_PENDING: AtomicBool = AtomicBool::new(false);

static LAST_MOUSE_DEV: AtomicU64 = AtomicU64::new(0);
static LAST_KB_DEV: AtomicU64 = AtomicU64::new(0);

pub fn set_wake_window(hwnd: Hwnd) {
    WAKE_HWND.store(hwnd, Ordering::SeqCst);
}

fn push_event(ev: HookEvent) {
    if let Ok(mut q) = HOOK_QUEUE.lock() {
        q.push(ev);
    }
    if !WAKE_PENDING.swap(true, Ordering::SeqCst) {
        let hwnd = WAKE_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                ffi::PostMessageW(hwnd, ffi::WM_APP_HOOK, 0, 0);
            }
        }
    }
}

/// Take all queued hook events (called from the UI thread).
pub fn drain_events() -> Vec<HookEvent> {
    WAKE_PENDING.store(false, Ordering::SeqCst);
    match HOOK_QUEUE.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => Vec::new(),
    }
}

/// Most recent Raw Input `hDevice` for the given input kind.
pub fn last_device(kind: InputKind) -> u64 {
    match kind {
        InputKind::Mouse => LAST_MOUSE_DEV.load(Ordering::SeqCst),
        InputKind::Key => LAST_KB_DEV.load(Ordering::SeqCst),
    }
}

pub fn reset_devices() {
    LAST_MOUSE_DEV.store(0, Ordering::SeqCst);
    LAST_KB_DEV.store(0, Ordering::SeqCst);
}

/// O-11: `WH_MOUSE_LL` reports `pt` in physical pixels even for a DPI-unaware process,
/// while this window's client layout (and `ScreenToClient`) live in logical pixels.
/// Scale a physical point by the desktop's logical/physical ratio (identity at 100%).
pub fn physical_to_logical(x: i32, y: i32, lw: i32, lh: i32, pw: i32, ph: i32) -> (i32, i32) {
    if pw <= 0 || ph <= 0 || lw <= 0 || lh <= 0 {
        return (x, y);
    }
    let lx = ((x as i64 * lw as i64 + (pw as i64) / 2) / pw as i64) as i32;
    let ly = ((y as i64 * lh as i64 + (ph as i64) / 2) / ph as i64) as i32;
    (lx, ly)
}

fn hook_scale() -> (i32, i32, i32, i32) {
    use std::sync::OnceLock;
    static S: OnceLock<(i32, i32, i32, i32)> = OnceLock::new();
    *S.get_or_init(|| unsafe {
        let hdc = ffi::GetDC(0);
        let (pw, ph) = if hdc != 0 {
            let a = ffi::GetDeviceCaps(hdc, ffi::DESKTOPHORZRES);
            let b = ffi::GetDeviceCaps(hdc, ffi::DESKTOPVERTRES);
            ffi::ReleaseDC(0, hdc);
            (a, b)
        } else {
            (0, 0)
        };
        (
            ffi::GetSystemMetrics(ffi::SM_CXSCREEN),
            ffi::GetSystemMetrics(ffi::SM_CYSCREEN),
            pw,
            ph,
        )
    })
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code == ffi::HC_ACTION && lparam != 0 {
        let info = &*(lparam as *const ffi::MSLLHOOKSTRUCT);
        let (lw, lh, pw, ph) = hook_scale();
        let (lx, ly) = physical_to_logical(info.pt.x, info.pt.y, lw, lh, pw, ph);
        push_event(HookEvent {
            kind: InputKind::Mouse,
            wparam: wparam as u32,
            injected_flags: classifier::f41_from_flags(
                info.flags & ffi::LLMHF_INJECTED != 0,
                info.flags & ffi::LLMHF_LOWER_IL_INJECTED != 0,
            ),
            x: lx,
            y: ly,
            mouse_data: info.mouseData,
            vk: 0,
            scan: 0,
            time_ms: info.time,
            extra: info.dwExtraInfo as u64,
        });
    }
    ffi::CallNextHookEx(0, code, wparam, lparam)
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code == ffi::HC_ACTION && lparam != 0 {
        let info = &*(lparam as *const ffi::KBDLLHOOKSTRUCT);
        let wp = match wparam as u32 {
            ffi::WM_SYSKEYDOWN => ffi::WM_SYSKEYDOWN,
            ffi::WM_SYSKEYUP => ffi::WM_SYSKEYUP,
            ffi::WM_KEYUP => ffi::WM_KEYUP,
            _ => ffi::WM_KEYDOWN,
        };
        push_event(HookEvent {
            kind: InputKind::Key,
            wparam: wp,
            injected_flags: classifier::f41_from_flags(
                info.flags & ffi::LLKHF_INJECTED != 0,
                info.flags & ffi::LLKHF_LOWER_IL_INJECTED != 0,
            ),
            x: 0,
            y: 0,
            mouse_data: 0,
            vk: info.vkCode,
            scan: info.scanCode,
            time_ms: info.time,
            extra: info.dwExtraInfo as u64,
        });
    }
    ffi::CallNextHookEx(0, code, wparam, lparam)
}

/// Handle for the hook thread; call [`stop`](Hooks::stop) on teardown.
pub struct Hooks {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl Hooks {
    pub fn stop(&mut self) {
        if let Some(join) = self.join.take() {
            let mut posted = false;
            for _ in 0..60 {
                unsafe {
                    if ffi::PostThreadMessageW(self.thread_id, ffi::WM_QUIT, 0, 0) != 0 {
                        posted = true;
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = posted;
            let _ = join.join();
            WAKE_HWND.store(0, Ordering::SeqCst);
            WAKE_PENDING.store(false, Ordering::SeqCst);
            // Drop any events that were queued right before teardown.
            if let Ok(mut q) = HOOK_QUEUE.lock() {
                q.clear();
            }
        }
    }
}

/// Install global low-level mouse + keyboard hooks on a dedicated thread
/// that pumps its own message loop.
pub fn start_hooks() -> Result<Hooks, String> {
    let (tx, rx) = mpsc::channel::<Result<u32, String>>();
    let join = std::thread::Builder::new()
        .name("sky-tester-hooks".to_string())
        .spawn(move || unsafe {
            let module = ffi::GetModuleHandleW(std::ptr::null());
            let mouse = ffi::SetWindowsHookExW(ffi::WH_MOUSE_LL, mouse_hook_proc, module, 0);
            if mouse == 0 {
                let err = ffi::GetLastError();
                let _ = tx.send(Err(format!("SetWindowsHookExW(WH_MOUSE_LL) failed: error {}", err)));
                return;
            }
            let kb = ffi::SetWindowsHookExW(ffi::WH_KEYBOARD_LL, keyboard_hook_proc, module, 0);
            if kb == 0 {
                let err = ffi::GetLastError();
                ffi::UnhookWindowsHookEx(mouse);
                let _ = tx.send(Err(format!("SetWindowsHookExW(WH_KEYBOARD_LL) failed: error {}", err)));
                return;
            }
            let _ = tx.send(Ok(ffi::GetCurrentThreadId()));
            let mut msg = ffi::MSG::default();
            while ffi::GetMessageW(&mut msg, 0, 0, 0) > 0 {}
            ffi::UnhookWindowsHookEx(kb);
            ffi::UnhookWindowsHookEx(mouse);
        })
        .map_err(|e| format!("failed to spawn hook thread: {}", e))?;

    match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(thread_id)) => Ok(Hooks { thread_id, join: Some(join) }),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("hook thread did not report readiness".to_string()),
    }
}

/// Register Raw Input for mouse + keyboard, delivered to `hwnd` even when it
/// is not in the foreground (RIDEV_INPUTSINK).
pub fn register_raw_input(hwnd: Hwnd) -> Result<(), String> {
    let devices = [
        ffi::RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: ffi::RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
        ffi::RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: ffi::RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
    ];
    let ok = unsafe {
        ffi::RegisterRawInputDevices(
            devices.as_ptr(),
            devices.len() as u32,
            std::mem::size_of::<ffi::RAWINPUTDEVICE>() as u32,
        )
    };
    if ok == 0 {
        Err(format!("RegisterRawInputDevices failed: error {}", unsafe {
            ffi::GetLastError()
        }))
    } else {
        Ok(())
    }
}

/// Remember the Raw Input device handle for `dw_type`, keeping the last *known*
/// device when Windows reports `hDevice == 0`.
///
/// Software-injected input (SendInput / our own synthetic clicks) arrives through
/// `WM_INPUT` with `hDevice = 0`. Unconditionally storing that value erased the
/// device id of the last real mouse/keyboard; the next hook event (for example a
/// SkyUltra relay stroke, which is hardware-level and carries no injected flag)
/// was then classified with `f87 = 0` — "系统事件(f41=0,f87=0)" instead of
/// "✅硬件/放行". Spec: keep the last known device, ignore the 0 handle.
/// Returns `true` when the stored device changed.
pub fn record_device(dw_type: u32, dev: u64) -> bool {
    if dev == 0 {
        return false;
    }
    let slot = match dw_type {
        ffi::RIM_TYPEMOUSE => &LAST_MOUSE_DEV,
        ffi::RIM_TYPEKEYBOARD => &LAST_KB_DEV,
        _ => return false,
    };
    slot.store(dev, Ordering::SeqCst);
    true
}

/// Parse a WM_INPUT lParam and remember the device handle for that kind.
/// Returns `(dwType, hDevice)`.
pub fn handle_raw_input(lparam: isize) -> Option<(u32, u64)> {
    let mut raw = ffi::RAWINPUT {
        header: ffi::RAWINPUTHEADER::default(),
        data: [0u8; 64],
    };
    let mut size = std::mem::size_of::<ffi::RAWINPUT>() as u32;
    let n = unsafe {
        ffi::GetRawInputData(
            lparam as Handle,
            ffi::RID_INPUT,
            &mut raw as *mut ffi::RAWINPUT as *mut std::ffi::c_void,
            &mut size,
            std::mem::size_of::<ffi::RAWINPUTHEADER>() as u32,
        )
    };
    if n == 0 || n == u32::MAX {
        return None;
    }
    let dev = raw.header.hDevice as u64;
    record_device(raw.header.dwType, dev);
    Some((raw.header.dwType, dev))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(kind: InputKind, wparam: u32) -> HookEvent {
        HookEvent {
            kind,
            wparam,
            injected_flags: 0,
            x: 10,
            y: 20,
            mouse_data: 0,
            vk: 0x41,
            scan: 0x1E,
            time_ms: 1234,
            extra: 0,
        }
    }

    #[test]
    fn rawinput_struct_is_large_enough() {
        // RAWINPUTHEADER (24) + union of RAWMOUSE (24) / RAWKEYBOARD (16).
        assert_eq!(std::mem::size_of::<ffi::RAWINPUT>(), 88);
    }

    #[test]
    fn queue_roundtrip_preserves_order() {
        // Serialize with other tests in this module via a local lock-free drain:
        // tests may run in parallel, so drain first and check our two events.
        let _ = drain_events();
        WAKE_HWND.store(0, Ordering::SeqCst);
        push_event(sample(InputKind::Mouse, 0x0201));
        push_event(sample(InputKind::Key, 0x0100));
        let evs = drain_events();
        assert!(evs.len() >= 2);
        let tail = &evs[evs.len() - 2..];
        assert_eq!(tail[0].kind, InputKind::Mouse);
        assert_eq!(tail[0].wparam, 0x0201);
        assert_eq!(tail[1].kind, InputKind::Key);
        assert!(drain_events().is_empty());
    }

    #[test]
    fn hook_point_physical_to_logical_at_150_percent() {
        // 3840x2160 physical at 150% -> 2560x1440 logical; hook pt (1920,899) -> (1280,599).
        assert_eq!(super::physical_to_logical(1920, 899, 2560, 1440, 3840, 2160), (1280, 599));
        assert_eq!(super::physical_to_logical(1920, 899, 3840, 2160, 3840, 2160), (1920, 899));
        assert_eq!(super::physical_to_logical(5, 6, 0, 0, 0, 0), (5, 6));
    }

    #[test]
    fn device_tracking_resets() {
        LAST_MOUSE_DEV.store(0x1234, Ordering::SeqCst);
        LAST_KB_DEV.store(0x5678, Ordering::SeqCst);
        assert_eq!(last_device(InputKind::Mouse), 0x1234);
        assert_eq!(last_device(InputKind::Key), 0x5678);
        reset_devices();
        assert_eq!(last_device(InputKind::Mouse), 0);
        assert_eq!(last_device(InputKind::Key), 0);
    }

    #[test]
    fn zero_hdevice_keeps_last_known_device() {
        // R8: a SendInput event arrives with hDevice=0; it must not clobber the
        // device id of the last real hardware device (else the following relay
        // up/down is misread as 系统事件 / 疑似伪造 f87=0).
        reset_devices();
        assert!(record_device(ffi::RIM_TYPEMOUSE, 0x1004e));
        assert_eq!(last_device(InputKind::Mouse), 0x1004e);
        assert!(!record_device(ffi::RIM_TYPEMOUSE, 0));
        assert_eq!(last_device(InputKind::Mouse), 0x1004e);

        // Keyboard track is independent.
        assert!(record_device(ffi::RIM_TYPEKEYBOARD, 0x10045));
        assert!(!record_device(ffi::RIM_TYPEKEYBOARD, 0));
        assert_eq!(last_device(InputKind::Key), 0x10045);
        assert_eq!(last_device(InputKind::Mouse), 0x1004e);

        // A fresh real device still replaces the remembered one.
        assert!(record_device(ffi::RIM_TYPEMOUSE, 0x1004f));
        assert_eq!(last_device(InputKind::Mouse), 0x1004f);

        // Zero before any device was seen simply stays unknown.
        reset_devices();
        assert!(!record_device(ffi::RIM_TYPEMOUSE, 0));
        assert_eq!(last_device(InputKind::Mouse), 0);

        // Other HID collections are not tracked.
        assert!(!record_device(2, 0xbeef));
        assert_eq!(last_device(InputKind::Mouse), 0);
        assert_eq!(last_device(InputKind::Key), 0);
    }

    #[test]
    fn relay_event_after_injected_zero_device_still_passes_as_hardware() {
        // End-to-end classification of the reported R7 sequence: real device seen
        // (relay down) -> synthetic SendInput event carries hDevice=0 -> relay up.
        reset_devices();
        record_device(ffi::RIM_TYPEMOUSE, 0x1004e);
        record_device(ffi::RIM_TYPEMOUSE, 0); // injected event
        let up = record_device(ffi::RIM_TYPEMOUSE, 0);
        assert!(!up);
        let f87 = last_device(InputKind::Mouse);
        let cls = classifier::classify(0, f87, classifier::RELAY_EXTRA_INFO, true, None);
        assert_eq!(cls.verdict, classifier::Verdict::HardwarePass);
        assert_eq!(cls.verdict.tag(), "✅硬件/放行");
        reset_devices();
    }
}
