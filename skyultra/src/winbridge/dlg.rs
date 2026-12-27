//! Toast notifications and modal-dialog bookkeeping for the panel.
//!
//! A toast is a small topmost, non-activating popup window that shows one of the
//! `SLOT_TOAST_*` strings for a few seconds. It is posted from any thread with
//! `wb_toast(code)` → `ui::notify_toast` → `WM_APP_TOAST` on the bridge window →
//! `on_toast` on the UI thread.
//!
//! `dialog_open`/`set_dialog_open` tracks whether the confirm dialog overlay is
//! showing on the panel (painted by `panel::paint`, hit-tested by `panel::hit_test`).

use crate::ffi;
use crate::gfx::{rgb, Canvas};
use crate::panel::{blit_and_draw, Layer};
use crate::state::*;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;

const TOAST_CLASS: &str = "SkyUltraToast";
const TOAST_WINDOW_NAME: &str = "SkyUltraToast";
const TOAST_H: i32 = 36;
const TOAST_RADIUS: i32 = 10;
const TOAST_TIMER_ID: usize = 7;
const TOAST_TIMER_MS: u32 = 2600;
const TOAST_MIN_W: i32 = 88;
const TOAST_MAX_W: i32 = 340;
const TOAST_BG: u32 = rgb(0x14, 0x1C, 0x2E);
const TOAST_FG: u32 = rgb(0xFF, 0xFF, 0xFF);
const SCREEN_MARGIN: i32 = 8;

const C_TEXT: u32 = ffi::DT_CENTER | ffi::DT_SINGLELINE | ffi::DT_VCENTER | ffi::DT_NOPREFIX;

static DIALOG_OPEN: AtomicBool = AtomicBool::new(false);
static TOAST_HINST: AtomicIsize = AtomicIsize::new(0);
static TOAST_HWND: AtomicIsize = AtomicIsize::new(0);
static TOAST_TEXT: Mutex<String> = Mutex::new(String::new());

/// True while the panel shows the confirm-dialog overlay (blocks panel hit testing).
pub fn dialog_open() -> bool {
    DIALOG_OPEN.load(Ordering::SeqCst)
}

pub fn set_dialog_open(open: bool) {
    DIALOG_OPEN.store(open, Ordering::SeqCst);
}

/// Result hook from `clip::*` (called on whatever thread invoked the bridge fn):
/// hands the toast code to the UI thread.
pub fn post_toast_result(code: i32) {
    crate::ui::notify_toast(code);
}

/// Register the toast window class (UI thread, once).
pub fn register(hinst: ffi::HINSTANCE) {
    TOAST_HINST.store(hinst, Ordering::SeqCst);
    let cls = ffi::wide(TOAST_CLASS);
    unsafe {
        let wc = ffi::WNDCLASSEXW {
            cbSize: std::mem::size_of::<ffi::WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: toast_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: 0,
            hCursor: ffi::LoadCursorW(0, ffi::IDC_ARROW),
            hbrBackground: 0,
            lpszMenuName: ptr::null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: 0,
        };
        ffi::RegisterClassExW(&wc);
    }
}

fn toast_text(code: i32) -> String {
    let slot = match code {
        0 => SLOT_TOAST_COPIED,
        1 => SLOT_TOAST_LOGS_EMPTY,
        2 => SLOT_TOAST_NO_LOGS,
        _ => SLOT_TOAST_TEXT,
    };
    let sh = bridge().0.lock().unwrap();
    let s = sh.text(slot).to_string();
    if s.is_empty() && slot != SLOT_TOAST_TEXT {
        sh.text(SLOT_TOAST_TEXT).to_string()
    } else {
        s
    }
}

fn text_width(s: &str) -> i32 {
    let mut w = 24i32;
    for ch in s.chars() {
        w += if (ch as u32) >= 0x2E80 { 13 } else { 7 };
    }
    w.clamp(TOAST_MIN_W, TOAST_MAX_W)
}

fn ensure_window(w: i32) -> ffi::HWND {
    let existing = TOAST_HWND.load(Ordering::SeqCst);
    if existing != 0 && unsafe { ffi::IsWindow(existing) } != 0 {
        return existing;
    }
    let hinst = TOAST_HINST.load(Ordering::SeqCst);
    let cls = ffi::wide(TOAST_CLASS);
    let title = ffi::wide(TOAST_WINDOW_NAME);
    let hwnd = unsafe {
        ffi::CreateWindowExW(
            ffi::WS_EX_NOACTIVATE | ffi::WS_EX_TOOLWINDOW | ffi::WS_EX_TOPMOST,
            cls.as_ptr(),
            title.as_ptr(),
            ffi::WS_POPUP,
            0,
            0,
            w,
            TOAST_H,
            0,
            0,
            hinst,
            ptr::null_mut(),
        )
    };
    if hwnd != 0 {
        TOAST_HWND.store(hwnd, Ordering::SeqCst);
    }
    hwnd
}

fn apply_region(hwnd: ffi::HWND, w: i32) {
    unsafe {
        let rgn = ffi::CreateRoundRectRgn(0, 0, w + 1, TOAST_H + 1, TOAST_RADIUS, TOAST_RADIUS);
        if rgn != 0 {
            ffi::SetWindowRgn(hwnd, rgn, 1);
        }
    }
}

/// Compute the toast origin: centred above the panel when it is visible, else
/// just below the cursor, clamped to the nearest monitor's work area.
fn toast_pos(w: i32) -> (i32, i32) {
    let phwnd = crate::ui::panel_hwnd();
    let panel_visible = phwnd != 0 && unsafe { ffi::IsWindowVisible(phwnd) } != 0;
    let cursor = unsafe {
        let mut pt = ffi::POINT { x: 0, y: 0 };
        ffi::GetCursorPos(&mut pt);
        pt
    };
    let mut anchor = cursor;
    let mut x;
    let mut y;
    if panel_visible {
        unsafe {
            let mut rc: ffi::RECT = std::mem::zeroed();
            if ffi::GetWindowRect(phwnd, &mut rc) != 0 {
                x = rc.left + (rc.right - rc.left - w) / 2;
                y = rc.top - TOAST_H - 6;
                anchor = ffi::POINT { x: rc.left + (rc.right - rc.left) / 2, y: rc.top };
            } else {
                x = cursor.x - w / 2;
                y = cursor.y + 18;
            }
        }
    } else {
        x = cursor.x - w / 2;
        y = cursor.y + 18;
    }
    unsafe {
        let hmon = ffi::MonitorFromPoint(anchor, ffi::MONITOR_DEFAULTTONEAREST);
        let mut mi: ffi::MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<ffi::MONITORINFO>() as u32;
        if hmon != 0 && ffi::GetMonitorInfoW(hmon, &mut mi) != 0 {
            let work = mi.rcWork;
            x = x.clamp(work.left + SCREEN_MARGIN, (work.right - w - SCREEN_MARGIN).max(work.left + SCREEN_MARGIN));
            y = y.clamp(work.top + SCREEN_MARGIN, (work.bottom - TOAST_H - SCREEN_MARGIN).max(work.top + SCREEN_MARGIN));
        }
    }
    (x, y)
}

/// Show the toast for `code` (0 copied, 1 empty, 2 no file, else custom text slot).
pub fn on_toast(code: i32) {
    let text = toast_text(code);
    let w = text_width(&text);
    let hwnd = ensure_window(w);
    if hwnd == 0 {
        return;
    }
    if let Ok(mut g) = TOAST_TEXT.lock() {
        *g = text;
    }
    let (x, y) = toast_pos(w);
    apply_region(hwnd, w);
    unsafe {
        ffi::SetWindowPos(hwnd, ffi::HWND_TOPMOST, x, y, w, TOAST_H, ffi::SWP_NOACTIVATE | ffi::SWP_SHOWWINDOW);
        ffi::ShowWindow(hwnd, ffi::SW_SHOWNOACTIVATE);
        ffi::KillTimer(hwnd, TOAST_TIMER_ID);
        ffi::SetTimer(hwnd, TOAST_TIMER_ID, TOAST_TIMER_MS, ptr::null());
        ffi::InvalidateRect(hwnd, ptr::null(), 0);
        ffi::UpdateWindow(hwnd);
    }
}

extern "system" fn toast_proc(hwnd: ffi::HWND, msg: ffi::UINT, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    unsafe {
        match msg {
            ffi::WM_PAINT => {
                let mut rc: ffi::RECT = std::mem::zeroed();
                ffi::GetClientRect(hwnd, &mut rc);
                let w = (rc.right - rc.left).max(1);
                let h = (rc.bottom - rc.top).max(1);
                let mut c = Canvas::new(w, h);
                c.round_rect(0, 0, w, h, TOAST_RADIUS, TOAST_BG);
                let text = TOAST_TEXT.lock().map(|g| g.clone()).unwrap_or_default();
                blit_and_draw(hwnd, &c, |lay: &mut Layer| {
                    let f = lay.font(13, ffi::FW_SEMIBOLD, "Segoe UI");
                    lay.text(f, &text, TOAST_FG, 8, 0, w - 16, h, C_TEXT);
                });
                0
            }
            ffi::WM_ERASEBKGND => 1,
            ffi::WM_TIMER => {
                if wp == TOAST_TIMER_ID {
                    ffi::KillTimer(hwnd, TOAST_TIMER_ID);
                    ffi::ShowWindow(hwnd, ffi::SW_HIDE);
                }
                0
            }
            ffi::WM_DESTROY => {
                if TOAST_HWND.load(Ordering::SeqCst) == hwnd {
                    TOAST_HWND.store(0, Ordering::SeqCst);
                }
                0
            }
            _ => ffi::DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Extra export (Round 2): show a toast from any thread. 0 = posted, -1 = failed.
#[no_mangle]
pub extern "C" fn wb_toast(code: i32) -> i32 {
    if crate::ui::notify_toast(code) { 0 } else { -1 }
}

#[allow(dead_code)]
fn _unused(_: *mut c_void) {}
