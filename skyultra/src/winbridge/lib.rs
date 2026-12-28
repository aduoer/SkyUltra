//! SkyUltra WinBridge — Rust cdylib exposing the Win32 UI layer to the Rattle app.
//!
//! The Rattle program (SkyUltra.exe) owns all logic and state; it polls events with
//! `wb_next_event` (blocking) and pushes state/text back with `wb_set_state` /
//! `wb_set_text`. Everything here is a plain C-ABI function that Rattle calls.

#![allow(non_snake_case, dead_code)]

mod clip;
mod dlg;
mod driver;
mod ffi;
mod gfx;
mod hooks;
mod icon;
mod log;
mod mirror;
mod panel;
mod pipe;
mod relay;
mod state;
mod ui;
mod vhid;

use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use state::{NUM_SLOTS, WbCounters, WbEvent, WbState};

static MUTEX: AtomicIsize = AtomicIsize::new(0);
static UI_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

// ---------------------------------------------------------------------------
// Exported C ABI
// ---------------------------------------------------------------------------

/// 0 = ok (single instance, UI thread running), 1 = another instance already
/// owns the mutex, 2/3 = internal failure. Call once, first thing in `main`.
#[no_mangle]
pub extern "C" fn wb_init() -> i32 {
    let name = ffi::wide(r"Local\SkyUltraWindowsInstance");
    let h = unsafe { ffi::CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if h == 0 {
        log::log_line(&format!("wb_init: CreateMutexW failed err={}", unsafe { ffi::GetLastError() }));
        return 2;
    }
    let already = unsafe { ffi::GetLastError() } == ffi::ERROR_ALREADY_EXISTS;
    if already {
        unsafe { ffi::CloseHandle(h) };
        log::log_line("wb_init: another instance holds Local\\SkyUltraWindowsInstance; exiting");
        return 1;
    }
    MUTEX.store(h, Ordering::SeqCst);

    let (tx, rx) = mpsc::channel::<()>();
    match thread::Builder::new().name("skyultra-ui".to_string()).spawn(move || {
        ui::ui_thread(tx);
    }) {
        Ok(handle) => {
            if let Ok(mut g) = UI_THREAD.lock() {
                *g = Some(handle);
            }
            let _ = rx.recv();
        }
        Err(e) => {
            log::log_line(&format!("wb_init: spawn ui thread failed: {}", e));
            return 2;
        }
    }
    let ready = ui::is_ready();
    log::log_line(&format!("wb_init: ready={} pid={}", ready as i32, std::process::id()));
    if ready { 0 } else { 3 }
}

/// Ask the UI thread to quit, join it, release the mutex. 0 = ok.
#[no_mangle]
pub extern "C" fn wb_shutdown() -> i32 {
    state::set_exiting();
    ui::request_quit();
    let handle = UI_THREAD.lock().ok().and_then(|mut g| g.take());
    if let Some(h) = handle {
        let _ = h.join();
    }
    let h = MUTEX.swap(0, Ordering::SeqCst);
    if h != 0 {
        unsafe { ffi::CloseHandle(h) };
    }
    log::log_line("wb_shutdown: done");
    0
}

/// Block until an event arrives (timeout_ms < 0 = forever, 0 = poll).
/// Returns 1 when `ev` was filled, 0 when nothing arrived (or exiting).
#[no_mangle]
pub extern "C" fn wb_next_event(ev: *mut WbEvent, timeout_ms: i32) -> i32 {
    if ev.is_null() {
        return 0;
    }
    unsafe { *ev = WbEvent::default() };
    match state::wait_event(timeout_ms) {
        Some(e) => {
            unsafe { *ev = e };
            1
        }
        None => 0,
    }
}

/// Copy the whole UI state snapshot. Returns 0, or -1 on null.
#[no_mangle]
pub extern "C" fn wb_set_state(st: *const WbState) -> i32 {
    if st.is_null() {
        return -1;
    }
    // Copy first, then lock: the caller's memory belongs to the Rattle side.
    let snap = unsafe { *st };
    if let Ok(mut g) = state::bridge().0.lock() {
        g.state = snap;
    }
    ui::notify_refresh();
    0
}

/// Set one text slot (UTF-8, not NUL terminated). Returns 0, or -1 on bad args.
#[no_mangle]
pub extern "C" fn wb_set_text(slot: i32, ptr: *const u8, len: usize) -> i32 {
    if slot < 0 || slot as usize >= NUM_SLOTS || len > 4096 {
        return -1;
    }
    let s = if ptr.is_null() || len == 0 {
        String::new()
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf8_lossy(bytes).into_owned()
    };
    if let Ok(mut g) = state::bridge().0.lock() {
        g.texts[slot as usize] = s;
    }
    ui::notify_refresh();
    0
}

#[no_mangle]
pub extern "C" fn wb_panel_toggle() -> i32 {
    ui::request_toggle()
}

#[no_mangle]
pub extern "C" fn wb_panel_show(bring: i32) -> i32 {
    ui::request_show(bring != 0)
}

#[no_mangle]
pub extern "C" fn wb_panel_hide() -> i32 {
    ui::request_hide()
}

#[no_mangle]
pub extern "C" fn wb_panel_visible() -> i32 {
    ui::panel_visible() as i32
}

/// -1 while no tray icon exists, otherwise the active count (0..=2) last drawn.
#[no_mangle]
pub extern "C" fn wb_tray_active() -> i32 {
    match ui::tray_active() {
        255 => -1,
        v => v,
    }
}

/// 0 = system language is Chinese, 1 = anything else (PR17 DetectSystemLanguage).
#[no_mangle]
pub extern "C" fn wb_system_lang() -> i32 {
    let mut buf = [0u16; 85];
    let n = unsafe { ffi::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n < 2 {
        return 1;
    }
    let c0 = (buf[0] as u8).to_ascii_lowercase();
    let c1 = (buf[1] as u8).to_ascii_lowercase();
    if c0 == b'z' && c1 == b'h' { 0 } else { 1 }
}

/// 0 = auto, 1 = zh, 2 = en (PR17 AppLanguageSetting from HKCU\Software\SkyUltra).
#[no_mangle]
pub extern "C" fn wb_get_lang_setting() -> i32 {
    match ffi::reg_get_string(r"Software\SkyUltra", "LanguageSetting") {
        Some(s) if s.eq_ignore_ascii_case("zh") => 1,
        Some(s) if s.eq_ignore_ascii_case("en") => 2,
        _ => 0,
    }
}

/// Persist the language setting. 0 = ok, -1 = registry write failed.
#[no_mangle]
pub extern "C" fn wb_set_lang_setting(v: i32) -> i32 {
    let s = match v {
        1 => "zh",
        2 => "en",
        _ => "auto",
    };
    if ffi::reg_set_string(r"Software\SkyUltra", "LanguageSetting", s) {
        0
    } else {
        log::log_line(&format!("wb_set_lang_setting: registry write failed value={}", s));
        -1
    }
}

/// Open the log folder in Explorer. 0 = ok.
#[no_mangle]
pub extern "C" fn wb_open_log_folder() -> i32 {
    let dir = log::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let op = ffi::wide("open");
    let path = ffi::wide(&dir.to_string_lossy());
    let rc = unsafe {
        ffi::ShellExecuteW(0, op.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), 1)
    };
    if rc > 32 {
        0
    } else {
        log::log_line(&format!("wb_open_log_folder: ShellExecuteW rc={}", rc));
        -1
    }
}

/// Copy the UTF-8 log file path (no NUL) into `ptr`; returns length or -1.
#[no_mangle]
pub extern "C" fn wb_get_log_path(ptr: *mut u8, cap: usize) -> i32 {
    if ptr.is_null() {
        return -1;
    }
    let p = log::log_path();
    let s = p.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() > cap {
        return -1;
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len()) };
    bytes.len() as i32
}

/// Append one line to the shared log file.
#[no_mangle]
pub extern "C" fn wb_log(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() || len == 0 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    log::log_line(&String::from_utf8_lossy(bytes));
    0
}

/// Debug helper: write the panel window rect (x,y,w,h) when shown. 1 = shown.
#[no_mangle]
pub extern "C" fn wb_debug_panel_rect(out: *mut i32) -> i32 {
    if out.is_null() {
        return -1;
    }
    match ui::panel_rect() {
        Some((x, y, w, h)) => {
            unsafe {
                *out.add(0) = x;
                *out.add(1) = y;
                *out.add(2) = w;
                *out.add(3) = h;
            }
            1
        }
        None => 0,
    }
}

// ---------------------------------------------------------------------------
// WP-0 contract freeze exports (see docs/plan/round1/wp0-contracts.md).
// Only wb_abi_version / wb_state_sizeof / wb_release_mutex and the flags
// setters are real here; every other export is a typed stub that the owning
// WP replaces in place (signature and return semantics are frozen).
// ---------------------------------------------------------------------------

/// ABI self-check: (sizeof(WbState) << 16) | NUM_SLOTS. Frozen at 0x003C0060
/// (3932256). Rattle calls this once at startup (WP-A wires it into app.rt).
#[no_mangle]
pub extern "C" fn wb_abi_version() -> i32 {
    ((std::mem::size_of::<WbState>() << 16) | NUM_SLOTS) as i32
}

/// Size of `WbState` in bytes (frozen at 60).
#[no_mangle]
pub extern "C" fn wb_state_sizeof() -> i32 {
    std::mem::size_of::<WbState>() as i32
}

/// Set the `wb_set_flags(u32)` bitmask (see state::FLAG_*). 0 = ok.
#[no_mangle]
pub extern "C" fn wb_set_flags(flags: u32) -> i32 {
    if let Ok(mut g) = state::bridge().0.lock() {
        g.flags = flags;
    }
    // R11: the swallow gate follows the flags immediately (event-driven), no
    // 50 ms poll-tick latency.
    relay::update_swallow();
    ui::notify_refresh();
    0
}

/// Set the `wb_set_menu_flags(u32)` bitmask (see state::MENU_FLAG_*). 0 = ok.
#[no_mangle]
pub extern "C" fn wb_set_menu_flags(flags: u32) -> i32 {
    if let Ok(mut g) = state::bridge().0.lock() {
        g.menu_flags = flags;
    }
    ui::notify_refresh();
    0
}

/// Store the available update version string (<= 256 bytes). 0 = ok, -1 = too long.
#[no_mangle]
pub extern "C" fn wb_set_update_ver(ptr: *const u8, len: usize) -> i32 {
    if len > 256 {
        return -1;
    }
    let s = if ptr.is_null() || len == 0 {
        String::new()
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf8_lossy(bytes).into_owned()
    };
    if let Ok(mut g) = state::bridge().0.lock() {
        g.update_ver = s;
    }
    ui::notify_refresh();
    0
}

/// Release the single-instance mutex before spawning a replacement process
/// (G-17 restart self). 0 = ok.
#[no_mangle]
pub extern "C" fn wb_release_mutex() -> i32 {
    let h = MUTEX.swap(0, Ordering::SeqCst);
    if h != 0 {
        unsafe { ffi::CloseHandle(h) };
    }
    log::log_line("wb_release_mutex: released");
    0
}

/// Decode a Rattle (ptr, len) UTF-8 argument into an owned String.
fn reg_arg_str(ptr: *const u8, len: usize) -> String {
    if ptr.is_null() || len == 0 {
        return String::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Registry DWORD read under HKCU. Returns `default_val` when the key or value
/// is missing (WP-A).
#[no_mangle]
pub extern "C" fn wb_reg_get_dword(
    key_ptr: *const u8,
    key_len: usize,
    name_ptr: *const u8,
    name_len: usize,
    default_val: u32,
) -> i32 {
    let key = reg_arg_str(key_ptr, key_len);
    let name = reg_arg_str(name_ptr, name_len);
    if key.is_empty() || name.is_empty() {
        return default_val as i32;
    }
    match ffi::reg_get_dword(&key, &name) {
        Some(v) => v as i32,
        None => default_val as i32,
    }
}

/// Registry DWORD write under HKCU, creating the key when needed (WP-A).
/// 0 = ok, -1 = failure.
#[no_mangle]
pub extern "C" fn wb_reg_set_dword(
    key_ptr: *const u8,
    key_len: usize,
    name_ptr: *const u8,
    name_len: usize,
    value: u32,
) -> i32 {
    let key = reg_arg_str(key_ptr, key_len);
    let name = reg_arg_str(name_ptr, name_len);
    if key.is_empty() || name.is_empty() {
        return -1;
    }
    let ok = unsafe {
        let sk = ffi::wide(&key);
        let nm = ffi::wide(&name);
        let mut hk: ffi::HKEY = 0;
        let mut disp: u32 = 0;
        let rc = ffi::RegCreateKeyExW(
            ffi::HKEY_CURRENT_USER, sk.as_ptr(), 0, std::ptr::null(), ffi::REG_OPTION_NON_VOLATILE,
            ffi::KEY_SET_VALUE, std::ptr::null(), &mut hk, &mut disp,
        );
        if rc != 0 {
            false
        } else {
            let rc2 = ffi::RegSetValueExW(
                hk, nm.as_ptr(), 0, ffi::REG_DWORD, &value as *const u32 as *const u8, 4,
            );
            ffi::RegCloseKey(hk);
            rc2 == 0
        }
    };
    if ok {
        0
    } else {
        log::log_line(&format!("wb_reg_set_dword: write failed key={} name={}", key, name));
        -1
    }
}

/// Registry string read into caller buffer (UTF-8, no NUL). Returns the number
/// of bytes written (0 = empty value), -1 = missing/invalid/too small (WP-A).
#[no_mangle]
pub extern "C" fn wb_reg_get_str(
    key_ptr: *const u8,
    key_len: usize,
    name_ptr: *const u8,
    name_len: usize,
    buf: *mut u8,
    cap: usize,
) -> i32 {
    if buf.is_null() {
        return -1;
    }
    let key = reg_arg_str(key_ptr, key_len);
    let name = reg_arg_str(name_ptr, name_len);
    if key.is_empty() || name.is_empty() {
        return -1;
    }
    let s = match ffi::reg_get_string(&key, &name) {
        Some(v) => v,
        None => return -1,
    };
    let bytes = s.as_bytes();
    if bytes.len() > cap {
        log::log_line(&format!(
            "wb_reg_get_str: buffer too small key={} name={} need={} cap={}", key, name, bytes.len(), cap
        ));
        return -1;
    }
    if !bytes.is_empty() {
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len()) };
    }
    bytes.len() as i32
}

/// Registry string write under HKCU, creating the key when needed (WP-A).
/// 0 = ok, -1 = failure.
#[no_mangle]
pub extern "C" fn wb_reg_set_str(
    key_ptr: *const u8,
    key_len: usize,
    name_ptr: *const u8,
    name_len: usize,
    val_ptr: *const u8,
    val_len: usize,
) -> i32 {
    if val_ptr.is_null() && val_len > 0 {
        return -1;
    }
    let key = reg_arg_str(key_ptr, key_len);
    let name = reg_arg_str(name_ptr, name_len);
    if key.is_empty() || name.is_empty() {
        return -1;
    }
    let val = reg_arg_str(val_ptr, val_len);
    if ffi::reg_set_string(&key, &name, &val) {
        0
    } else {
        log::log_line(&format!("wb_reg_set_str: write failed key={} name={}", key, name));
        -1
    }
}

/// Windows build number (RtlGetVersion), 0 = failed.
#[no_mangle]
pub extern "C" fn wb_os_build() -> i32 {
    clip::os_build()
}

/// Restart the current exe (wb_release_mutex first, then CreateProcessW with --restarted).
/// New pid on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_restart_self() -> i32 {
    clip::restart_self()
}

/// Open the current log file in the default editor. 0 = ok, -1 = failed.
#[no_mangle]
pub extern "C" fn wb_open_log_file() -> i32 {
    clip::open_log_file()
}

/// Copy the last 64KB of the log to the clipboard (UTF-16 CF_UNICODETEXT);
/// 0 = ok, 1 = empty, 2 = no file.
#[no_mangle]
pub extern "C" fn wb_copy_logs_tail() -> i32 {
    clip::copy_logs_tail()
}

/// R13b (U-1): copy one UTF-8 string to the clipboard (no toast — the caller
/// shows its own localized toast). 0 = ok, -1 = bad args or clipboard failure.
#[no_mangle]
pub extern "C" fn wb_set_clipboard_text(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() || len == 0 || len > 4096 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    match std::str::from_utf8(bytes) {
        Ok(s) => clip::set_clipboard_text(s),
        Err(_) => -1,
    }
}

/// Write the VHID probe result (UTF-8 JSON) into `out`; returns byte count or
/// -1.
#[no_mangle]
pub extern "C" fn wb_driver_probe(out: *mut u8, cap: usize) -> i32 {
    let n = driver::probe_into(out, cap);
    // R11: the fresh probe may have switched the backend / refreshed the cached
    // readiness; apply it to the swallow gate immediately.
    relay::update_swallow();
    n
}

/// Run a driver operation in the background (result arrives as
/// EV_DRIVER_RESULT). Returns 0 when queued, -1 on invalid input.
#[no_mangle]
pub extern "C" fn wb_driver_run(
    kind: i32,
    args_ptr: *const u8,
    args_len: usize,
) -> i32 {
    if args_ptr.is_null() || args_len == 0 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(args_ptr, args_len) };
    driver::run(kind, bytes)
}

/// Install input hooks. Returns 0 on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_hooks_install() -> i32 {
    if hooks::install() { 0 } else { -1 }
}

/// Reinstall input hooks. Returns 0 on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_hooks_reinstall() -> i32 {
    if hooks::reinstall() { 0 } else { -1 }
}

/// 1 when both hooks are live, else 0.
#[no_mangle]
pub extern "C" fn wb_hooks_ready() -> i32 {
    if hooks::is_ready() { 1 } else { 0 }
}

/// Start the relay worker. Returns 0 on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_relay_start() -> i32 {
    if relay::start() { 0 } else { -1 }
}

/// Stop the relay worker. Returns 0 on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_relay_stop() -> i32 {
    if relay::stop() { 0 } else { -1 }
}

/// Reset every virtual HID device. Returns 0 on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_vhid_reset_all() -> i32 {
    if vhid::reset_all() { 0 } else { -1 }
}

/// Fill the counter snapshot (`WbCounters`, all i32). Returns 0, or -1 on null.
#[no_mangle]
pub extern "C" fn wb_get_counters(out: *mut WbCounters) -> i32 {
    if out.is_null() {
        return -1;
    }
    unsafe { *out = relay::counters() };
    0
}

/// Start the control named pipe (UTF-8 names). Returns 0 on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_pipe_start(
    ctrl_ptr: *const u8,
    ctrl_len: usize,
    bridge_ptr: *const u8,
    bridge_len: usize,
) -> i32 {
    let ctrl = reg_arg_str(ctrl_ptr, ctrl_len);
    let bridge = reg_arg_str(bridge_ptr, bridge_len);
    pipe::start(&ctrl, &bridge)
}

/// Stop the named pipe server. Idempotent. Returns 0.
#[no_mangle]
pub extern "C" fn wb_pipe_stop() -> i32 {
    pipe::stop()
}

/// Take one buffered command line for `client_id` into `buf`. Returns length or -1.
#[no_mangle]
pub extern "C" fn wb_cmd_take(client_id: i32, buf: *mut u8, cap: usize) -> i32 {
    pipe::take(client_id, buf, cap)
}

/// Reply to `client_id` with a UTF-8 response. Returns 0 ok / -1.
#[no_mangle]
pub extern "C" fn wb_cmd_reply(client_id: i32, ptr: *const u8, len: usize) -> i32 {
    pipe::reply(client_id, ptr, len)
}

/// Set the mirror exclusion list (UTF-8 payload from Rattle: one
/// `proc:<image.exe>` / `class:<ClassName>` entry per line, G-19). Stores the
/// list and starts the mirror worker once. Returns 0 ok / -1 bad args or non-UTF-8.
#[no_mangle]
pub extern "C" fn wb_mirror_set_excludes(ptr: *const u8, len: usize) -> i32 {
    if len == 0 {
        return mirror::set_excludes(&[]);
    }
    if ptr.is_null() || len > 65536 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    mirror::set_excludes(bytes)
}

/// Clear all mirror windows (G-21 / A32). The mirror worker destroys every
/// mirror window and resets the counts on its next poll tick (≤250 ms).
/// Returns 0.
#[no_mangle]
pub extern "C" fn wb_mirror_clear() -> i32 {
    mirror::clear()
}

// ---------------------------------------------------------------------------
// WP-F: SkyUltraTester.exe lifecycle (wb_tester_start / wb_tester_stop)
// ---------------------------------------------------------------------------

/// Tracked tester process: the watcher thread owns `handle` until it closes it.
struct TesterProc {
    handle: ffi::HANDLE,
    pid: u32,
}

/// Invariant: the watcher thread clears the slot (under `TESTER`) BEFORE it
/// calls CloseHandle, so `wb_tester_stop` may DuplicateHandle under the lock.
static TESTER: Mutex<Option<TesterProc>> = Mutex::new(None);

/// Extract the upper-cased variable name from a `K=V` environment entry.
fn env_entry_key(entry: &str) -> String {
    if entry.starts_with('=') {
        // Drive pseudo-variables such as `=C:=C:\`.
        match entry[1..].find('=') {
            Some(i) => entry[..i + 1].to_ascii_uppercase(),
            None => entry.to_ascii_uppercase(),
        }
    } else {
        match entry.find('=') {
            Some(i) => entry[..i].to_ascii_uppercase(),
            None => entry.to_ascii_uppercase(),
        }
    }
}

/// Build a UTF-16 environment block from the current process environment plus
/// `SKYULTRA_CONTROL_PIPE` / `SKYULTRA_PARENT_PID`. Sorted by name (Windows rule).
/// Returns None when the current block cannot be read (caller passes NULL).
fn tester_env_block(pipe: Option<&str>, parent_pid: i32) -> Option<Vec<u16>> {
    let (mut entries, raw) = unsafe {
        let cur = ffi::GetEnvironmentStringsW();
        if cur.is_null() {
            return None;
        }
        let mut p = cur;
        let mut list: Vec<String> = Vec::new();
        while *p != 0 {
            let mut q = p;
            while *q != 0 {
                q = q.add(1);
            }
            let len = q.offset_from(p) as usize;
            list.push(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)));
            p = q.add(1);
        }
        (list, cur)
    };
    let keep = |s: &str| {
        let k = env_entry_key(s);
        k != "SKYULTRA_CONTROL_PIPE" && k != "SKYULTRA_PARENT_PID"
    };
    entries.retain(|s| keep(s));
    if let Some(p) = pipe {
        entries.push(format!("SKYULTRA_CONTROL_PIPE={}", p));
    }
    if parent_pid > 0 {
        entries.push(format!("SKYULTRA_PARENT_PID={}", parent_pid));
    }
    entries.sort_by_key(|s| env_entry_key(s));
    unsafe { ffi::FreeEnvironmentStringsW(raw) };
    let mut out: Vec<u16> = Vec::new();
    for s in entries {
        out.extend(s.encode_utf16());
        out.push(0);
    }
    out.push(0);
    Some(out)
}

/// A control-pipe name must be a valid `\\.\pipe\<name>` path (same rule as
/// the tester's own `pipe_client::valid_pipe_name`).
fn valid_tester_pipe(pipe: &str) -> bool {
    const PREFIX: &str = r"\\.\pipe\";
    pipe.len() > PREFIX.len()
        && pipe.len() < 256
        && pipe.starts_with(PREFIX)
        && !pipe[PREFIX.len()..].chars().any(|c| c == '"' || (c as u32) < 0x20)
}

/// Launch `SkyUltraTester.exe` (next to the host exe) with `--parent-pid` and
/// `--control-pipe` (and the matching env vars). Emits `EV_TESTER_STARTED`
/// (a = tester pid) once spawned; a watcher thread emits `EV_TESTER_EXITED`
/// (a = exit code) when the process ends and maintains `FLAG_TESTER_ALIVE`.
/// Returns 0 on success, -1 on invalid input / spawn failure / already running.
#[no_mangle]
pub extern "C" fn wb_tester_start(pid: i32, pipe_ptr: *const u8, pipe_len: usize) -> i32 {
    if pid < 0 {
        log::log_line(&format!("wb_tester_start: invalid parent pid={}", pid));
        return -1;
    }
    let pipe: Option<String> = if pipe_len == 0 && pipe_ptr.is_null() {
        None
    } else {
        if pipe_ptr.is_null() || pipe_len == 0 {
            log::log_line("wb_tester_start: invalid (ptr, len) for pipe name");
            return -1;
        }
        let bytes = unsafe { std::slice::from_raw_parts(pipe_ptr, pipe_len) };
        match std::str::from_utf8(bytes) {
            Ok(s) if valid_tester_pipe(s) => Some(s.to_string()),
            _ => {
                log::log_line("wb_tester_start: invalid control pipe name");
                return -1;
            }
        }
    };
    {
        let g = match TESTER.lock() {
            Ok(g) => g,
            Err(_) => return -1,
        };
        if g.is_some() {
            log::log_line("wb_tester_start: tester already running");
            return -1;
        }
    }
    let mut buf = vec![0u16; 1024];
    let n = unsafe { ffi::GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as ffi::DWORD) } as usize;
    if n == 0 || n >= buf.len() {
        log::log_line("wb_tester_start: GetModuleFileNameW failed");
        return -1;
    }
    let host = String::from_utf16_lossy(&buf[..n]);
    let tester_exe = match host.rfind('\\') {
        Some(i) => format!("{}\\SkyUltraTester.exe", &host[..i]),
        None => "SkyUltraTester.exe".to_string(),
    };
    if !Path::new(&tester_exe).exists() {
        log::log_line(&format!("wb_tester_start: missing {}", tester_exe));
        return -1;
    }
    let mut cmd_s = format!("\"{}\"", tester_exe);
    if pid > 0 {
        cmd_s.push_str(&format!(" --parent-pid {}", pid));
    }
    if let Some(p) = &pipe {
        cmd_s.push_str(&format!(" --control-pipe {}", p));
    }
    let app = ffi::wide(&tester_exe);
    let mut cmd = ffi::wide(&cmd_s);
    let mut env_block = tester_env_block(pipe.as_deref(), pid);
    let env_ptr = match env_block.as_mut() {
        Some(v) => v.as_mut_ptr() as *mut std::ffi::c_void,
        None => std::ptr::null_mut(),
    };
    unsafe {
        let mut si: ffi::STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<ffi::STARTUPINFOW>() as ffi::DWORD;
        si.dwFlags = ffi::STARTF_USESHOWWINDOW;
        si.wShowWindow = ffi::SW_SHOWNOACTIVATE as u16;
        let mut pi: ffi::PROCESS_INFORMATION = std::mem::zeroed();
        let ok = ffi::CreateProcessW(
            app.as_ptr(),
            cmd.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            ffi::CREATE_NO_WINDOW | ffi::CREATE_UNICODE_ENVIRONMENT,
            env_ptr,
            std::ptr::null(),
            &si,
            &mut pi,
        );
        if ok == 0 {
            let err = ffi::GetLastError();
            log::log_line(&format!(
                "wb_tester_start: CreateProcessW failed err={} exe={}",
                err, tester_exe
            ));
            return -1;
        }
        ffi::CloseHandle(pi.hThread);
        let handle = pi.hProcess;
        let child_pid = pi.dwProcessId;
        match TESTER.lock() {
            Ok(mut g) => *g = Some(TesterProc { handle, pid: child_pid }),
            Err(_) => {
                ffi::TerminateProcess(handle, 1);
                ffi::CloseHandle(handle);
                return -1;
            }
        }
        if let Ok(mut g) = state::bridge().0.lock() {
            g.flags |= state::FLAG_TESTER_ALIVE;
        }
        ui::notify_refresh();
        log::log_line(&format!(
            "wb_tester_start: launched pid={} parent_pid={} pipe={} cmd={}",
            child_pid,
            pid,
            pipe.as_deref().unwrap_or("-"),
            cmd_s
        ));
        state::push_event(state::EV_TESTER_STARTED, child_pid as i32, 0);
        thread::spawn(move || {
            ffi::WaitForSingleObject(handle, ffi::INFINITE);
            let mut code: ffi::DWORD = 0;
            ffi::GetExitCodeProcess(handle, &mut code);
            if let Ok(mut g) = state::bridge().0.lock() {
                g.flags &= !state::FLAG_TESTER_ALIVE;
            }
            ui::notify_refresh();
            state::push_event(state::EV_TESTER_EXITED, code as i32, 0);
            log::log_line(&format!(
                "wb_tester: exited pid={} exit_code={}",
                child_pid, code
            ));
            // Clear the slot BEFORE closing the handle (see TESTER invariant).
            if let Ok(mut g) = TESTER.lock() {
                if g.as_ref().map(|t| t.handle == handle).unwrap_or(false) {
                    *g = None;
                }
            }
            ffi::CloseHandle(handle);
        });
        0
    }
}

/// Stop the tester: WM_CLOSE to its main window, wait up to 1 s, then
/// TerminateProcess (mirrors PR17 `CloseMainWindow -> wait 1s -> Kill`).
/// Also handles a tester that was launched standalone (not tracked here) by
/// closing its window. Returns 0 once the process/window is gone, -1 otherwise.
#[no_mangle]
pub extern "C" fn wb_tester_stop() -> i32 {
    let dup = {
        let g = match TESTER.lock() {
            Ok(g) => g,
            Err(_) => return -1,
        };
        match g.as_ref() {
            Some(t) => {
                let mut d: ffi::HANDLE = 0;
                let cur = unsafe { ffi::GetCurrentProcess() };
                let ok = unsafe {
                    ffi::DuplicateHandle(
                        cur,
                        t.handle,
                        cur,
                        &mut d,
                        0,
                        0,
                        ffi::DUPLICATE_SAME_ACCESS,
                    )
                };
                if ok == 0 || d == 0 {
                    log::log_line(&format!(
                        "wb_tester_stop: DuplicateHandle failed err={} pid={}",
                        unsafe { ffi::GetLastError() },
                        t.pid
                    ));
                    return -1;
                }
                Some((d, t.pid))
            }
            None => None,
        }
    };
    let cls = ffi::wide("SkyUltraTesterWindow");
    let Some((handle, pid)) = dup else {
        // Not tracked: fall back to closing a standalone tester's window.
        let hwnd = unsafe { ffi::FindWindowW(cls.as_ptr(), std::ptr::null()) };
        if hwnd == 0 {
            log::log_line("wb_tester_stop: no tester running");
            return -1;
        }
        unsafe { ffi::PostMessageW(hwnd, ffi::WM_CLOSE, 0, 0) };
        for _ in 0..100 {
            unsafe { ffi::Sleep(10) };
            if unsafe { ffi::FindWindowW(cls.as_ptr(), std::ptr::null()) } == 0 {
                log::log_line("wb_tester_stop: closed standalone tester window");
                return 0;
            }
        }
        log::log_line("wb_tester_stop: standalone tester window did not close");
        return -1;
    };
    unsafe {
        let hwnd = ffi::FindWindowW(cls.as_ptr(), std::ptr::null());
        if hwnd != 0 {
            ffi::PostMessageW(hwnd, ffi::WM_CLOSE, 0, 0);
        }
        let mut status = ffi::WaitForSingleObject(handle, 1000);
        if status == ffi::WAIT_TIMEOUT {
            log::log_line(&format!(
                "wb_tester_stop: pid={} did not exit after WM_CLOSE; terminating",
                pid
            ));
            ffi::TerminateProcess(handle, 1);
            status = ffi::WaitForSingleObject(handle, 1000);
        }
        ffi::CloseHandle(handle);
        if status != ffi::WAIT_OBJECT_0 {
            log::log_line(&format!("wb_tester_stop: pid={} wait failed status={}", pid, status));
            return -1;
        }
    }
    // Give the watcher a moment to push EV_TESTER_EXITED and clear the slot.
    for _ in 0..200 {
        if TESTER.lock().map(|g| g.is_none()).unwrap_or(true) {
            break;
        }
        unsafe { ffi::Sleep(5) };
    }
    log::log_line(&format!("wb_tester_stop: stopped pid={}", pid));
    0
}

/// Tell the OS whether user input is active (SetThreadExecutionState).
/// Returns 0 on success, -1 on failure.
#[no_mangle]
pub extern "C" fn wb_set_input_active(on: i32) -> i32 {
    if relay::set_input_active(on != 0) { 0 } else { -1 }
}

/// Path helper for other modules (not exported): the exe folder.
#[allow(dead_code)]
fn exe_dir() -> Option<String> {
    let _ = Path::new(".");
    None
}

// ---------------------------------------------------------------------------
// WP-C helper exports for cmd.rt (append-only)
// ---------------------------------------------------------------------------

fn write_out(out: *mut u8, cap: usize, text: &str) -> i32 {
    if out.is_null() {
        return -1;
    }
    let bytes = text.as_bytes();
    if bytes.len() > cap {
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    }
    bytes.len() as i32
}

/// Current process id (Rattle main process).
#[no_mangle]
pub extern "C" fn wb_current_pid() -> i32 {
    pipe::current_pid()
}

/// `inspect_windows` JSON into `out`; returns bytes written or -1.
#[no_mangle]
pub extern "C" fn wb_cmd_inspect(out: *mut u8, cap: usize) -> i32 {
    let text = pipe::inspect_windows_json();
    write_out(out, cap, &text)
}

/// Status `compat` string into `out`; returns bytes written or -1.
#[no_mangle]
pub extern "C" fn wb_cmd_compat(out: *mut u8, cap: usize) -> i32 {
    let text = pipe::compat_string();
    write_out(out, cap, &text)
}

/// `screenshot` command: path/rect are UTF-8 slices (flags bit0=path present
/// and non-empty, bit1=rect present, bit2=wid present). Writes the reply JSON
/// into `out`; returns bytes written or -1.
#[no_mangle]
pub extern "C" fn wb_pipe_cmd_screenshot(
    path_ptr: *const u8,
    path_len: usize,
    rect_ptr: *const u8,
    rect_len: usize,
    flags: u32,
    mirror: i32,
    mirror_windows: i32,
    out: *mut u8,
    cap: usize,
) -> i32 {
    let path = if flags & 1 != 0 {
        Some(reg_arg_str(path_ptr, path_len))
    } else {
        None
    };
    let rect = if flags & 2 != 0 {
        Some(reg_arg_str(rect_ptr, rect_len))
    } else {
        None
    };
    let text = pipe::screenshot_reply(path.as_deref(), rect.as_deref(), mirror, mirror_windows);
    write_out(out, cap, &text)
}

/// Delete a value under HKCU (used to clear ControlPipePath on exit). 0 ok / -1.
#[no_mangle]
pub extern "C" fn wb_reg_delete_value(
    key_ptr: *const u8,
    key_len: usize,
    name_ptr: *const u8,
    name_len: usize,
) -> i32 {
    let key = reg_arg_str(key_ptr, key_len);
    let name = reg_arg_str(name_ptr, name_len);
    pipe::reg_delete_value(&key, &name)
}

/// WP-I (append-only): the *cached* VHID probe (UTF-8 JSON) used by the Rattle timer
/// tick. Unlike `wb_driver_probe` it never disposes / re-opens the backend, so polling it
/// every tick cannot disturb a live relay; the relay poll thread refreshes this cache
/// (`vhid::tick`, select retry 2 s / re-probe 0.5 s). Returns bytes written or -1.
#[no_mangle]
pub extern "C" fn wb_driver_probe_cached(out: *mut u8, cap: usize) -> i32 {
    let json = vhid::cached_probe().to_json();
    write_out(out, cap, &json)
}
