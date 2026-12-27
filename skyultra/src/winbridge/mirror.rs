//! WP-E: behind-window mirror — **degraded Windows implementation** (G-18..G-21).
//!
//! Ported from PR17 `Skypro.Core.Mirror.BehindWindowMirrorManager.cs` +
//! `ICaptureSource.cs` (PrintWindowCaptureSource):
//!   1. `EnumWindows` + `GetWindowDisplayAffinity` discovers visible top-level
//!      windows; `affinity == WDA_EXCLUDEFROMCAPTURE (0x11) || WDA_MONITOR (1)`
//!      marks a protected window (self process, cloaked, iconic, <40x40 skipped).
//!   2. The exclusion list is pushed by Rattle (`wb_mirror_set_excludes`, G-19) —
//!      `proc:<image.exe>` / `class:<ClassName>` lines, matched case-insensitively —
//!      and is never hard-coded here.
//!   3. Worker thread (250 ms poll, 66 ms while a mirror is visible) gates on
//!      `WbState.ready && mirror_on` (PR17 `Enabled && PrerequisitesReady`).
//!      When the gate drops (or `wb_mirror_clear` is called) all mirror windows
//!      are destroyed within one poll cycle and the counts go to 0 (G-21).
//!   4. Each protected window gets a layered, click-through, non-activating,
//!      toolwindow mirror (`WS_EX_LAYERED|TRANSPARENT|NOACTIVATE|TOOLWINDOW`,
//!      `SetWindowDisplayAffinity(mirror, WDA_NONE)`); it is positioned directly
//!      beneath its target and hidden while the target moves (120 ms settle).
//!   5. Capture = `PrintWindow(hwnd, dc, 0)` → retry `PW_RENDERFULLCONTENT (2)`.
//!      If the target affinity is non-zero and 3x3 sample points are all black →
//!      `KernelBlockedBlank`: counted, mirror stays hidden (Windows zeroes
//!      cross-process WDA frames in win32k/DWM; 06 §2.3). Otherwise the captured
//!      DIB is painted into the mirror (skeleton — never reached for WDA targets).
//!   6. Stats are pushed to Rattle as events when they change:
//!        EV_MIRROR_STATS  a = protected_windows, b = mirror_windows (visible mirrors)
//!        EV_MIRROR_FRAMES a = captured_frames (capture attempts), b = wda_blocked (KernelBlockedBlank count)
//!
//! Also exposes `inspect_windows()` for the control-pipe `inspect_windows`
//! command (WP-C can call it directly; no ABI change).
#![allow(dead_code)]

use crate::ffi;
use crate::log;
use crate::state;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

// ---- Win32 constants -------------------------------------------------------

pub const WDA_NONE: u32 = 0;
pub const WDA_MONITOR: u32 = 1;
pub const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;

/// macOS F11 / G-19 caps: max tracked protected windows + max mirror windows.
pub const MAX_TRACKED_WINDOWS: usize = 32;
pub const MAX_MIRROR_WINDOWS: usize = 64;
const MIN_WINDOW_DIM: i32 = 40;

const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const DWMWA_CLOAKED: u32 = 14;
const PW_RENDERFULLCONTENT: u32 = 2;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const LWA_ALPHA: u32 = 0x0000_0002;
const SWP_NOZORDER: u32 = 0x0000_0004;
const SWP_NOOWNERZORDER: u32 = 0x0000_0200;
const SWP_NOREDRAW: u32 = 0x0000_0008;
const PM_REMOVE: u32 = 0x0001;

const POLL_MS: u64 = 250;
const POLL_ACTIVE_MS: u64 = 66;
const MOVE_SETTLE_MS: u64 = 120;
const MIRROR_CLASS: &str = "SkyUltraMirror";

// ---- Excludes + worker lifecycle globals -----------------------------------

#[derive(Clone, Copy, PartialEq)]
enum ExclKind {
    Proc,
    Class,
}

#[derive(Clone)]
struct Excl {
    kind: ExclKind,
    value: String,
}

static EXCLUDES: OnceLock<Mutex<Vec<Excl>>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);
static CLEAR_PENDING: AtomicBool = AtomicBool::new(false);

fn excludes_slot() -> &'static Mutex<Vec<Excl>> {
    EXCLUDES.get_or_init(|| Mutex::new(Vec::new()))
}

fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Parse the Rattle payload: one entry per line, `proc:<image.exe>` / `class:<ClassName>`
/// (`class:` may also be spelled `cls:`). Blank lines and lines starting with `#`
/// are ignored. Bare lines are treated as process names. Everything is lowercased.
fn parse_excludes(text: &str) -> Vec<Excl> {
    let mut out: Vec<Excl> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("proc:") {
            let v = v.trim();
            if !v.is_empty() {
                out.push(Excl { kind: ExclKind::Proc, value: v.to_string() });
            }
        } else if let Some(v) = lower.strip_prefix("class:") {
            let v = v.trim();
            if !v.is_empty() {
                out.push(Excl { kind: ExclKind::Class, value: v.to_string() });
            }
        } else if let Some(v) = lower.strip_prefix("cls:") {
            let v = v.trim();
            if !v.is_empty() {
                out.push(Excl { kind: ExclKind::Class, value: v.to_string() });
            }
        } else if !lower.is_empty() {
            out.push(Excl { kind: ExclKind::Proc, value: lower });
        }
    }
    out
}

fn is_excluded(exe_name: &str, class_name: &str) -> bool {
    let list = match excludes_slot().lock() {
        Ok(g) => g,
        Err(_) => return false,
    };
    for e in list.iter() {
        match e.kind {
            ExclKind::Proc => {
                if !exe_name.is_empty() && eq_ignore_case(exe_name, e.value.as_str()) {
                    return true;
                }
            }
            ExclKind::Class => {
                if !class_name.is_empty() && eq_ignore_case(class_name, e.value.as_str()) {
                    return true;
                }
            }
        }
    }
    false
}

fn is_protected_affinity(affinity: u32) -> bool {
    affinity == WDA_EXCLUDEFROMCAPTURE || affinity == WDA_MONITOR
}

/// `wb_mirror_set_excludes(ptr, len)`: store the list, start the worker once.
pub fn set_excludes(bytes: &[u8]) -> i32 {
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => {
            log::log_line("mirror: set_excludes rejected non-UTF-8 payload");
            return -1;
        }
    };
    let parsed = parse_excludes(text);
    let n = parsed.len();
    match excludes_slot().lock() {
        Ok(mut g) => *g = parsed,
        Err(_) => return -1,
    }
    ensure_worker();
    log::log_line(&format!(
        "mirror: excludes set entries={} bytes={} worker_started={}",
        n,
        bytes.len(),
        STARTED.load(Ordering::SeqCst) as i32
    ));
    0
}

/// `wb_mirror_clear()`: force the worker to destroy every mirror and reset the
/// mirror/protected counts on its next tick (G-21, one poll cycle).
pub fn clear() -> i32 {
    CLEAR_PENDING.store(true, Ordering::SeqCst);
    log::log_line("mirror: clear requested");
    0
}

fn ensure_worker() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    match thread::Builder::new()
        .name("skyultra-mirror".to_string())
        .spawn(worker_loop)
    {
        Ok(_) => {}
        Err(e) => {
            STARTED.store(false, Ordering::SeqCst);
            log::log_line(&format!("mirror: spawn worker failed: {}", e));
        }
    }
}

// ---- Discovery (PR17 InspectVisibleWindows) -------------------------------

#[derive(Clone)]
pub struct WindowInfo {
    pub hwnd: ffi::HWND,
    pub pid: u32,
    pub title: String,
    pub class_name: String,
    /// Process image base name with extension (e.g. `explorer.exe`), or "".
    pub exe_name: String,
    /// PR17 `GetWindowOwnerLabel`: title, else exe base name w/o extension, else `pid:N`.
    pub owner: String,
    pub affinity: u32,
    /// G-19: affinity-protected AND not on the exclusion list (excluded → false).
    pub protected: bool,
    pub bounds: ffi::RECT,
}

impl WindowInfo {
    pub fn width(&self) -> i32 {
        self.bounds.right - self.bounds.left
    }
    pub fn height(&self) -> i32 {
        self.bounds.bottom - self.bounds.top
    }
}

struct EnumCtx {
    items: Vec<WindowInfo>,
    max: usize,
    self_pid: u32,
}

extern "system" fn enum_proc(hwnd: ffi::HWND, lparam: ffi::LPARAM) -> ffi::BOOL {
    if lparam == 0 {
        return 0;
    }
    let ctx = unsafe { &mut *(lparam as *mut EnumCtx) };
    if ctx.items.len() >= ctx.max {
        return 0;
    }
    if let Some(info) = inspect_one(hwnd, ctx.self_pid) {
        ctx.items.push(info);
    }
    1
}

fn inspect_one(hwnd: ffi::HWND, self_pid: u32) -> Option<WindowInfo> {
    unsafe {
        if ffi::IsWindowVisible(hwnd) == 0 || ffi::IsIconic(hwnd) != 0 {
            return None;
        }
        let mut pid: ffi::DWORD = 0;
        ffi::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == self_pid {
            return None;
        }
        // Cloaked UWP / virtual-desktop windows are not on screen.
        let mut cloaked: i32 = 0;
        let hr = ffi::DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut i32 as *mut c_void,
            4,
        );
        if hr == 0 && cloaked != 0 {
            return None;
        }
        let class_name = class_of(hwnd);
        if class_name == MIRROR_CLASS {
            return None;
        }
        let bounds = frame_bounds(hwnd)?;
        let w = bounds.right - bounds.left;
        let h = bounds.bottom - bounds.top;
        if w < MIN_WINDOW_DIM || h < MIN_WINDOW_DIM {
            return None;
        }
        let mut affinity: ffi::DWORD = 0;
        let ok = ffi::GetWindowDisplayAffinity(hwnd, &mut affinity);
        let aff = if ok != 0 { affinity } else { 0 };
        let title = title_of(hwnd);
        let exe_name = process_exe(pid);
        let excluded = is_excluded(exe_name.as_str(), class_name.as_str());
        let protected = is_protected_affinity(aff) && !excluded;
        let owner = if !title.is_empty() {
            title.clone()
        } else if !exe_name.is_empty() {
            let stem = match exe_name.rfind('.') {
                Some(i) if i > 0 => exe_name[..i].to_string(),
                _ => exe_name.clone(),
            };
            stem
        } else {
            format!("pid:{}", pid)
        };
        Some(WindowInfo {
            hwnd,
            pid,
            title,
            class_name,
            exe_name,
            owner,
            affinity: aff,
            protected,
            bounds,
        })
    }
}

/// Enumerate visible top-level windows (PR17 `InspectVisibleWindows`), applying
/// the current exclude list. Used by the mirror worker and by the control-pipe
/// `inspect_windows` command (A33: excluded owners have `protected == false`).
pub fn inspect_windows(max: usize) -> Vec<WindowInfo> {
    let mut ctx = EnumCtx {
        items: Vec::new(),
        max: if max == 0 { 1 } else { max },
        self_pid: std::process::id(),
    };
    unsafe {
        ffi::EnumWindows(enum_proc, &mut ctx as *mut EnumCtx as ffi::LPARAM);
    }
    ctx.items
}

fn frame_bounds(hwnd: ffi::HWND) -> Option<ffi::RECT> {
    let mut r = ffi::RECT::default();
    let cb = std::mem::size_of::<ffi::RECT>() as u32;
    let hr = unsafe {
        ffi::DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut ffi::RECT as *mut c_void,
            cb,
        )
    };
    if hr == 0 && r.right > r.left && r.bottom > r.top {
        return Some(r);
    }
    let mut r2 = ffi::RECT::default();
    if unsafe { ffi::GetWindowRect(hwnd, &mut r2) } != 0 && r2.right > r2.left && r2.bottom > r2.top {
        return Some(r2);
    }
    None
}

fn class_of(hwnd: ffi::HWND) -> String {
    let mut buf = vec![0u16; 256];
    let n = unsafe { ffi::GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

fn title_of(hwnd: ffi::HWND) -> String {
    let mut buf = vec![0u16; 256];
    let n = unsafe { ffi::GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

fn process_exe(pid: u32) -> String {
    unsafe {
        let h = ffi::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; 512];
        let mut len: ffi::DWORD = buf.len() as u32;
        let ok = ffi::QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        ffi::CloseHandle(h);
        if ok == 0 || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        match full.rfind('\\') {
            Some(i) => full[i + 1..].to_string(),
            None => full,
        }
    }
}

// ---- PrintWindow capture source (PR17 ICaptureSource.cs) -------------------

struct Frame {
    memdc: ffi::HDC,
    hbmp: ffi::HBITMAP,
    old: isize,
    w: i32,
    h: i32,
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            if self.old != 0 {
                ffi::SelectObject(self.memdc, self.old);
            }
            if self.hbmp != 0 {
                ffi::DeleteObject(self.hbmp);
            }
            if self.memdc != 0 {
                ffi::DeleteDC(self.memdc);
            }
        }
    }
}

enum CaptureOutcome {
    /// PrintWindow returned pixels, but affinity != WDA_NONE and all 3x3 samples are black.
    KernelBlockedBlank,
    /// PrintWindow produced a frame (never expected for cross-process WDA windows).
    Captured(Frame),
    /// PrintWindow failed both flags (or GDI setup failed).
    Failed,
}

/// PR17 `LooksUniformlyBlank`: 3x3 sample grid at 1/4, 1/2, 3/4 on both axes.
fn looks_uniformly_blank(bits: *const u8, w: i32, h: i32) -> bool {
    if bits.is_null() || w <= 0 || h <= 0 {
        return true;
    }
    let xs = [w / 4, w / 2, (w * 3) / 4];
    let ys = [h / 4, h / 2, (h * 3) / 4];
    for yy in ys.iter() {
        for xx in xs.iter() {
            let x = (*xx).clamp(0, w - 1) as usize;
            let y = (*yy).clamp(0, h - 1) as usize;
            let idx = (y * (w as usize) + x) * 4;
            let p = unsafe { std::slice::from_raw_parts(bits.add(idx), 4) };
            // BGRA: PR17 checks R, G, B only (alpha ignored).
            if p[0] != 0 || p[1] != 0 || p[2] != 0 {
                return false;
            }
        }
    }
    true
}

fn capture_window(hwnd: ffi::HWND, w: i32, h: i32, affinity: u32) -> CaptureOutcome {
    if hwnd == 0 || w <= 0 || h <= 0 {
        return CaptureOutcome::Failed;
    }
    unsafe {
        let memdc = ffi::CreateCompatibleDC(0);
        if memdc == 0 {
            return CaptureOutcome::Failed;
        }
        let bih = ffi::BITMAPINFOHEADER {
            biSize: std::mem::size_of::<ffi::BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down so row index matches screen coordinates
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0, // BI_RGB
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = ffi::CreateDIBSection(memdc, &bih, ffi::DIB_RGB_COLORS, &mut bits, 0, 0);
        if hbmp == 0 || bits.is_null() {
            ffi::DeleteDC(memdc);
            return CaptureOutcome::Failed;
        }
        let old = ffi::SelectObject(memdc, hbmp);
        let mut ok = ffi::PrintWindow(hwnd, memdc, 0);
        if ok == 0 {
            ok = ffi::PrintWindow(hwnd, memdc, PW_RENDERFULLCONTENT);
        }
        if ok == 0 {
            if old != 0 {
                ffi::SelectObject(memdc, old);
            }
            ffi::DeleteObject(hbmp);
            ffi::DeleteDC(memdc);
            return CaptureOutcome::Failed;
        }
        // Windows DWM/win32kfull zeroes cross-process WDA_EXCLUDEFROMCAPTURE frames.
        if affinity != WDA_NONE && looks_uniformly_blank(bits as *const u8, w, h) {
            if old != 0 {
                ffi::SelectObject(memdc, old);
            }
            ffi::DeleteObject(hbmp);
            ffi::DeleteDC(memdc);
            return CaptureOutcome::KernelBlockedBlank;
        }
        CaptureOutcome::Captured(Frame { memdc, hbmp, old, w, h })
    }
}

// ---- Mirror window skeleton (PR17 MirrorOverlayForm) -----------------------

/// Paint registry: hwnd -> memory DC holding the latest captured frame.
struct PaintEntry {
    hwnd: ffi::HWND,
    memdc: ffi::HDC,
    w: i32,
    h: i32,
}

static PAINT: OnceLock<Mutex<Vec<PaintEntry>>> = OnceLock::new();

fn paint_slot() -> &'static Mutex<Vec<PaintEntry>> {
    PAINT.get_or_init(|| Mutex::new(Vec::new()))
}

fn paint_register(hwnd: ffi::HWND, memdc: ffi::HDC, w: i32, h: i32) {
    if let Ok(mut g) = paint_slot().lock() {
        g.retain(|p| p.hwnd != hwnd);
        g.push(PaintEntry { hwnd, memdc, w, h });
    }
}

fn paint_unregister(hwnd: ffi::HWND) {
    if let Ok(mut g) = paint_slot().lock() {
        g.retain(|p| p.hwnd != hwnd);
    }
}

extern "system" fn mirror_wndproc(
    hwnd: ffi::HWND,
    msg: ffi::UINT,
    wp: ffi::WPARAM,
    lp: ffi::LPARAM,
) -> ffi::LRESULT {
    if msg == ffi::WM_PAINT {
        unsafe {
            let mut ps: ffi::PAINTSTRUCT = std::mem::zeroed();
            let hdc = ffi::BeginPaint(hwnd, &mut ps);
            if hdc != 0 {
                if let Ok(g) = paint_slot().lock() {
                    for p in g.iter() {
                        if p.hwnd == hwnd {
                            ffi::BitBlt(hdc, 0, 0, p.w, p.h, p.memdc, 0, 0, ffi::SRCCOPY);
                            break;
                        }
                    }
                }
                ffi::EndPaint(hwnd, &ps);
            }
        }
        0
    } else if msg == ffi::WM_ERASEBKGND {
        1
    } else {
        unsafe { ffi::DefWindowProcW(hwnd, msg, wp, lp) }
    }
}

fn register_mirror_class(hinst: ffi::HINSTANCE) -> bool {
    let cls = ffi::wide(MIRROR_CLASS);
    let brush = unsafe { ffi::CreateSolidBrush(0) }; // black (PR17 BackColor = Black)
    let wc = ffi::WNDCLASSEXW {
        cbSize: std::mem::size_of::<ffi::WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: mirror_wndproc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: 0,
        hCursor: 0,
        hbrBackground: brush,
        lpszMenuName: std::ptr::null(),
        lpszClassName: cls.as_ptr(),
        hIconSm: 0,
    };
    unsafe { ffi::RegisterClassExW(&wc) != 0 }
}

fn create_mirror_window(hinst: ffi::HINSTANCE) -> ffi::HWND {
    let cls = ffi::wide(MIRROR_CLASS);
    let name = ffi::wide(MIRROR_CLASS);
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | ffi::WS_EX_NOACTIVATE | ffi::WS_EX_TOOLWINDOW;
    let hwnd = unsafe {
        ffi::CreateWindowExW(
            ex,
            cls.as_ptr(),
            name.as_ptr(),
            ffi::WS_POPUP,
            0,
            0,
            1,
            1,
            0,
            0,
            hinst,
            std::ptr::null_mut(),
        )
    };
    if hwnd != 0 {
        unsafe {
            ffi::SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            // PR17: SetWindowDisplayAffinity(form.Handle, WDA_NONE) — the mirror itself
            // is capturable.
            ffi::SetWindowDisplayAffinity(hwnd, WDA_NONE);
        }
    }
    hwnd
}

fn pump_messages() {
    unsafe {
        let mut msg: ffi::MSG = std::mem::zeroed();
        while ffi::PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
            ffi::TranslateMessage(&msg);
            ffi::DispatchMessageW(&msg);
        }
    }
}

// ---- Worker ---------------------------------------------------------------

struct Entry {
    target: ffi::HWND,
    mirror: ffi::HWND,
    owner: String,
    last_bounds: ffi::RECT,
    last_move: Option<Instant>,
    frame: Option<Frame>,
    blocked_logged: bool,
    failed_logged: bool,
}

impl Entry {
    fn hide(&mut self) {
        paint_unregister(self.mirror);
        self.frame = None;
        if self.mirror != 0 {
            unsafe { ffi::ShowWindow(self.mirror, ffi::SW_HIDE) };
        }
    }
}

fn bounds_differ(a: &ffi::RECT, b: &ffi::RECT) -> bool {
    a.left != b.left || a.top != b.top || a.right != b.right || a.bottom != b.bottom
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Stats {
    protected: i32,
    mirrored: i32,
    frames: i32,
    blocked: i32,
}

fn gate_open() -> bool {
    match state::bridge().0.lock() {
        Ok(g) => g.state.ready != 0 && g.state.mirror_on != 0,
        Err(_) => false,
    }
}

fn exiting() -> bool {
    match state::bridge().0.lock() {
        Ok(g) => g.exiting,
        Err(_) => true,
    }
}

fn publish_stats(last: &mut Stats, new: Stats, force: bool) {
    // Frames first so that when Rattle handles EV_MIRROR_STATS its snapshot
    // already holds the matching attempt/blocked counters for the log line.
    if force || last.frames != new.frames || last.blocked != new.blocked {
        state::push_event(state::EV_MIRROR_FRAMES, new.frames, new.blocked);
    }
    if force || last.protected != new.protected || last.mirrored != new.mirrored {
        state::push_event(state::EV_MIRROR_STATS, new.protected, new.mirrored);
    }
    // Only log discovery/visibility changes (or the forced first tick); frame and
    // blocked counters tick every capture attempt (250 ms/protected window) and
    // would spam the log.
    if force || last.protected != new.protected || last.mirrored != new.mirrored {
        log::log_line(&format!(
            "mirror: stats protected={} mirrored={} frames={} blocked={}",
            new.protected, new.mirrored, new.frames, new.blocked
        ));
    }
    *last = new;
}

fn destroy_all(entries: &mut Vec<Entry>) {
    for mut e in entries.drain(..) {
        paint_unregister(e.mirror);
        e.frame = None;
        if e.mirror != 0 {
            unsafe { ffi::DestroyWindow(e.mirror) };
        }
        log::log_line(&format!(
            "mirror: removed mirror for target=0x{:x} owner={}",
            e.target as usize, e.owner
        ));
    }
}

fn worker_loop() {
    let hinst = unsafe { ffi::GetModuleHandleW(std::ptr::null()) };
    if !register_mirror_class(hinst) {
        log::log_line(&format!(
            "mirror: RegisterClassExW({}) failed err={}",
            MIRROR_CLASS,
            unsafe { ffi::GetLastError() }
        ));
        STARTED.store(false, Ordering::SeqCst);
        return;
    }
    log::log_line("mirror: worker started capture_source=PrintWindow mode=degraded (discover+count, KernelBlockedBlank recorded)");

    let mut entries: Vec<Entry> = Vec::new();
    // First tick always pushes the real (possibly zero) stats so `--mock-ready`
    // placeholder counts in Rattle's snapshot are replaced by real discovery numbers.
    let mut last = Stats::default();
    let mut force_push = true;
    let mut cls_failed_logged = false;

    loop {
        pump_messages();
        if exiting() {
            destroy_all(&mut entries);
            log::log_line("mirror: worker stopped");
            return;
        }
        let clear_now = CLEAR_PENDING.swap(false, Ordering::SeqCst);
        if !gate_open() || clear_now {
            if !entries.is_empty() {
                destroy_all(&mut entries);
            }
            let mut new_stats = last;
            new_stats.protected = 0;
            new_stats.mirrored = 0;
            publish_stats(&mut last, new_stats, force_push);
            force_push = false;
            sleep_ms(POLL_MS);
            continue;
        }

        let windows = inspect_windows(512);
        let mut protected: Vec<WindowInfo> = Vec::new();
        for w in windows.into_iter() {
            if w.protected && protected.len() < MAX_TRACKED_WINDOWS {
                protected.push(w);
            }
        }

        // Create / update mirror entries for each protected window (PR17 WorkerLoop).
        let mut visible_mirrors: i32 = 0;
        let mut frames: i32 = last.frames;
        let mut blocked: i32 = last.blocked;

        for w in protected.iter() {
            // Find or create the entry (owned by this worker thread).
            let idx = match entries.iter().position(|e| e.target == w.hwnd) {
                Some(i) => i,
                None => {
                    let mirror = create_mirror_window(hinst);
                    if mirror == 0 {
                        if !cls_failed_logged {
                            cls_failed_logged = true;
                            log::log_line(&format!(
                                "mirror: CreateWindowExW failed err={}",
                                unsafe { ffi::GetLastError() }
                            ));
                        }
                    } else {
                        log::log_line(&format!(
                            "mirror: tracking hwnd=0x{:x} owner={} affinity=0x{:x} bounds={},{} {}x{}",
                            w.hwnd as usize,
                            w.owner,
                            w.affinity,
                            w.bounds.left,
                            w.bounds.top,
                            w.width(),
                            w.height()
                        ));
                    }
                    entries.push(Entry {
                        target: w.hwnd,
                        mirror,
                        owner: w.owner.clone(),
                        last_bounds: w.bounds,
                        last_move: None,
                        frame: None,
                        blocked_logged: false,
                        failed_logged: false,
                    });
                    entries.len() - 1
                }
            };
            let e = &mut entries[idx];
            if e.mirror == 0 {
                continue;
            }

            if bounds_differ(&w.bounds, &e.last_bounds) {
                // Target is moving/resizing: hide the mirror to avoid edge bleed.
                e.hide();
                e.last_bounds = w.bounds;
                e.last_move = Some(Instant::now());
                continue;
            }
            if let Some(t) = e.last_move {
                if t.elapsed() < Duration::from_millis(MOVE_SETTLE_MS) {
                    continue;
                }
            }

            frames = frames.saturating_add(1);
            match capture_window(w.hwnd, w.width(), w.height(), w.affinity) {
                CaptureOutcome::KernelBlockedBlank => {
                    blocked = blocked.saturating_add(1);
                    e.hide();
                    if !e.blocked_logged {
                        e.blocked_logged = true;
                        log::log_line(&format!(
                            "mirror: KernelBlockedBlank hwnd=0x{:x} owner={} affinity=0x{:x} (cross-process WDA frame zeroed by DWM/win32k; no pixels to show)",
                            w.hwnd as usize, e.owner, w.affinity
                        ));
                    }
                }
                CaptureOutcome::Captured(frame) => {
                    paint_unregister(e.mirror);
                    let hdc = frame.memdc;
                    let fw = frame.w;
                    let fh = frame.h;
                    e.frame = Some(frame);
                    paint_register(e.mirror, hdc, fw, fh);
                    // PR17: place the mirror directly beneath its target (hWndInsertAfter = target).
                    let flags = ffi::SWP_NOACTIVATE | SWP_NOOWNERZORDER | ffi::SWP_SHOWWINDOW;
                    unsafe {
                        ffi::SetWindowPos(
                            e.mirror,
                            w.hwnd,
                            w.bounds.left,
                            w.bounds.top,
                            w.width(),
                            w.height(),
                            flags,
                        );
                        ffi::InvalidateRect(e.mirror, std::ptr::null(), 0);
                    }
                    visible_mirrors = visible_mirrors.saturating_add(1);
                    e.failed_logged = false;
                }
                CaptureOutcome::Failed => {
                    e.hide();
                    if !e.failed_logged {
                        e.failed_logged = true;
                        log::log_line(&format!(
                            "mirror: PrintWindow failed hwnd=0x{:x} owner={} (0 and PW_RENDERFULLCONTENT)",
                            w.hwnd as usize, e.owner
                        ));
                    }
                }
            }
        }

        // Prune mirrors whose target disappeared or dropped protection (PR17).
        let mut prune: Vec<ffi::HWND> = Vec::new();
        for e in entries.iter() {
            if !protected.iter().any(|w| w.hwnd == e.target) {
                prune.push(e.target);
            }
        }
        if !prune.is_empty() {
            let mut i = 0;
            while i < entries.len() {
                if prune.iter().any(|t| *t == entries[i].target) {
                    let mut e = entries.remove(i);
                    paint_unregister(e.mirror);
                    e.frame = None;
                    if e.mirror != 0 {
                        unsafe { ffi::DestroyWindow(e.mirror) };
                    }
                    log::log_line(&format!(
                        "mirror: untracked hwnd=0x{:x} owner={}",
                        e.target as usize, e.owner
                    ));
                } else {
                    i += 1;
                }
            }
        }

        let new_stats = Stats {
            protected: protected.len() as i32,
            mirrored: if visible_mirrors > MAX_MIRROR_WINDOWS as i32 {
                MAX_MIRROR_WINDOWS as i32
            } else {
                visible_mirrors
            },
            frames,
            blocked,
        };
        publish_stats(&mut last, new_stats, force_push);
        force_push = false;

        if visible_mirrors > 0 {
            sleep_ms(POLL_ACTIVE_MS);
        } else {
            sleep_ms(POLL_MS);
        }
    }
}

fn sleep_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

// ---- Tests -----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exclude_payload() {
        let list = parse_excludes(
            "# comment\nproc:Explorer.EXE\nclass:Shell_TrayWnd\ncls:WorkerW\nbare.exe\n\n  proc:  \n",
        );
        assert_eq!(list.len(), 4);
        assert!(list[0].kind == ExclKind::Proc && list[0].value == "explorer.exe");
        assert!(list[1].kind == ExclKind::Class && list[1].value == "shell_traywnd");
        assert!(list[2].kind == ExclKind::Class && list[2].value == "workerw");
        assert!(list[3].kind == ExclKind::Proc && list[3].value == "bare.exe");
        assert!(parse_excludes("").is_empty());
    }

    #[test]
    fn exclude_matching_is_case_insensitive_and_kind_scoped() {
        let mut g = excludes_slot().lock().unwrap();
        *g = parse_excludes("proc:Explorer.EXE\nclass:Shell_TrayWnd");
        drop(g);
        assert!(is_excluded("explorer.exe", ""));
        assert!(is_excluded("EXPLORER.EXE", "AnyClass"));
        assert!(is_excluded("chrome.exe", "Shell_TrayWnd"));
        assert!(!is_excluded("chrome.exe", "Chrome_WidgetWin_1"));
        assert!(!is_excluded("", ""));
        assert!(!is_excluded("explorer", ""));
        assert!(!is_excluded("Shell_TrayWnd", "explorer.exe"));
    }

    #[test]
    fn protected_affinity_matches_pr17() {
        assert!(is_protected_affinity(0x11));
        assert!(is_protected_affinity(1));
        assert!(!is_protected_affinity(0));
        assert!(!is_protected_affinity(2));
        assert!(!is_protected_affinity(0x10));
        assert_eq!(WDA_EXCLUDEFROMCAPTURE, 0x11);
    }

    #[test]
    fn blank_detection_samples_3x3_like_pr17() {
        let (w, h) = (80i32, 60i32);
        let zeros = vec![0u8; (w * h * 4) as usize];
        assert!(looks_uniformly_blank(zeros.as_ptr(), w, h));

        // A single non-black pixel outside the sample grid still counts as blank.
        let mut off_grid = zeros.clone();
        off_grid[0] = 0x40;
        assert!(looks_uniformly_blank(off_grid.as_ptr(), w, h));

        // A non-black pixel at a sample point (centre) is NOT blank.
        let mut centred = zeros.clone();
        let idx = ((h / 2) as usize * w as usize + (w / 2) as usize) * 4;
        centred[idx + 1] = 0x20; // G channel
        assert!(!looks_uniformly_blank(centred.as_ptr(), w, h));

        // 1/4 point on R channel.
        let mut quarter = zeros.clone();
        let idx2 = ((h / 4) as usize * w as usize + ((w * 3) / 4) as usize) * 4;
        quarter[idx2 + 2] = 0x10;
        assert!(!looks_uniformly_blank(quarter.as_ptr(), w, h));

        // Small windows clamp sample points into range.
        let small = vec![0u8; (10 * 10 * 4) as usize];
        assert!(looks_uniformly_blank(small.as_ptr(), 10, 10));
    }

    #[test]
    fn set_excludes_rejects_non_utf8() {
        assert_eq!(set_excludes(&[0xff, 0xfe, 0x80]), -1);
    }
}
