//! Win32 UI thread: hidden bridge window, tray icon, popup menus, panel window.
//!
//! All window handles and menus are created, used and destroyed on this single thread.
//! Other threads only post/send the `WM_APP_*` requests below and push events to Rattle.
//! Rule: never call the `request_*` helpers while holding the bridge mutex (they block on
//! this thread, which locks the mutex to read state/texts). The same applies to
//! `push_event` / `wait_event`: never call them inside a `with_ctx` closure, and never
//! lock the bridge mutex from a low-level hook callback.

use crate::state::*;
use crate::{dlg, ffi, icon, log, panel};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;

const WM_APP_TRAY: ffi::UINT = ffi::WM_APP + 1;
const WM_APP_REFRESH: ffi::UINT = ffi::WM_APP + 2;
const WM_APP_SHOW: ffi::UINT = ffi::WM_APP + 3;
const WM_APP_HIDE: ffi::UINT = ffi::WM_APP + 4;
const WM_APP_TOGGLE: ffi::UINT = ffi::WM_APP + 5;
const WM_APP_QUIT: ffi::UINT = ffi::WM_APP + 6;
const WM_APP_TOAST: ffi::UINT = ffi::WM_APP + 7;

const WM_NULL: ffi::UINT = 0;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 1200;
const TRAY_UID: u32 = 1;

/// Hide reason carried in `wp` of `WM_APP_HIDE`.
const HIDE_REQUEST: usize = 0;
const HIDE_CLICK_OUTSIDE: usize = 1;
const HIDE_ESC: usize = 2;

// Menu command ids (tray menu). 1..3 are the legacy ids (probe scripts send 3 = quit).
const CMD_MENU_OPEN: usize = 1;
const CMD_MENU_TOGGLE: usize = 2;
const CMD_MENU_QUIT: usize = 3;
const CMD_TRAY_UPDATE: usize = 4;
const CMD_TRAY_CHECK_UPDATE: usize = 5;
const CMD_TRAY_REFRESH: usize = 6;
const CMD_TRAY_COPY_LOGS: usize = 7;
const CMD_TRAY_OPEN_LOG: usize = 8;
const CMD_TRAY_DISCLAIMER: usize = 9;
const CMD_TRAY_UNINSTALL: usize = 10;
const CMD_TRAY_RESTART: usize = 11;
const CMD_TRAY_AUTO_UPDATE: usize = 12;

// Menu command ids (shared language entries + panel overflow menu). 101..107 keep their
// legacy ids; 108.. are the G-16 additions.
const CMD_LANG_AUTO: usize = 101;
const CMD_LANG_ZH: usize = 102;
const CMD_LANG_EN: usize = 103;
const CMD_LOG_FOLDER: usize = 104;
const CMD_COPY_PIPE: usize = 105;
const CMD_UNINSTALL: usize = 106;
const CMD_OVERFLOW_QUIT: usize = 107;
const CMD_OV_TEST_PANEL: usize = 108;
const CMD_OV_COPY_LOGS: usize = 109;
const CMD_OV_REFRESH: usize = 110;
const CMD_OV_DISCLAIMER: usize = 111;
const CMD_OV_CHECK_UPDATE: usize = 112;
const CMD_OV_AUTO_UPDATE: usize = 113;
const CMD_OV_RESTART: usize = 114;

static HWND_BRIDGE: AtomicIsize = AtomicIsize::new(0);
static HWND_PANEL: AtomicIsize = AtomicIsize::new(0);
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);
/// Last rendered active-switch count (0..=2); 255 = none rendered yet.
static TRAY_ACTIVE: AtomicU32 = AtomicU32::new(255);
static TRAY_ADDED: AtomicBool = AtomicBool::new(false);
static PANEL_SHOWN: AtomicBool = AtomicBool::new(false);
static IN_MENU: AtomicBool = AtomicBool::new(false);
/// Click-outside dismissal allowed (FLAG_PANEL_DISMISS_CLICK; true for the legacy ABI).
static DISMISS_CLICK: AtomicBool = AtomicBool::new(true);
/// Last shown panel screen rectangle (for the low-level click-outside hook).
static PANEL_L: AtomicIsize = AtomicIsize::new(0);
static PANEL_T: AtomicIsize = AtomicIsize::new(0);
static PANEL_R: AtomicIsize = AtomicIsize::new(0);
static PANEL_B: AtomicIsize = AtomicIsize::new(0);
/// Physical-pixel point of the last outside click the hook posted (for the log line on
/// the UI thread; the hook itself stays free of file I/O).
static CLICK_PX: AtomicIsize = AtomicIsize::new(0);
static CLICK_PY: AtomicIsize = AtomicIsize::new(0);
static HOOK_KB: AtomicIsize = AtomicIsize::new(0);
static HOOK_MOUSE: AtomicIsize = AtomicIsize::new(0);

/// Lock the bridge mutex once and build a panel/menu context. The closure must not call
/// `push_event`, `wait_event`, `show_*`, or any other function that locks the bridge.
fn with_ctx<R>(f: impl FnOnce(&panel::Ctx) -> R) -> Option<R> {
    let (m, _) = bridge();
    let g = m.lock().ok()?;
    let ctx = panel::Ctx {
        texts: &g.texts,
        st: &g.state,
        flags: g.flags,
        menu_flags: g.menu_flags,
        update_ver: &g.update_ver,
    };
    Some(f(&ctx))
}

fn set_shared_visible(v: bool) {
    let (m, _) = bridge();
    if let Ok(mut g) = m.lock() {
        g.panel_visible = v;
    }
}

/// PR17 TrayIconRenderer chooses its stroke colour from the taskbar theme.
fn system_taskbar_dark() -> bool {
    match ffi::reg_get_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "SystemUsesLightTheme",
    ) {
        Some(light) => light != 1,
        None => true,
    }
}

// ---------------------------------------------------------------------------
// Tray icon
// ---------------------------------------------------------------------------

fn refresh_tray() {
    let hwnd = HWND_BRIDGE.load(Ordering::SeqCst);
    if hwnd == 0 {
        return;
    }
    let (active, tip) = match with_ctx(|ctx| {
        let legacy = ctx.legacy();
        let active: u8 = if legacy {
            if ctx.st.ready != 0 {
                (ctx.st.mirror_on != 0) as u8 + (ctx.st.vhid_on != 0) as u8
            } else {
                0
            }
        } else {
            // WP-I fix: the FLAG tray bits carry the wp0-contracts encoding
            // 0=full, 1=partial, 2=idle, while the icon / tooltip want the active
            // switch count (0=hollow, 1=half, 2=full) — invert the mapping.
            let tray_state = ((ctx.flags & FLAG_TRAY_MASK) >> FLAG_TRAY_SHIFT) as u8;
            2u8.saturating_sub(tray_state.min(2))
        };
        let active = active.min(2);
        let state_slot = match active {
            2 => SLOT_TRAY_TIP_FULL,
            1 => SLOT_TRAY_TIP_PARTIAL,
            _ => SLOT_TRAY_TIP_IDLE,
        };
        let tip = ctx.slot_any(&[state_slot, SLOT_TRAY_TIP]);
        let tip = if tip.is_empty() {
            String::from("SkyUltra")
        } else {
            tip.to_string()
        };
        let dismiss = if legacy {
            true
        } else {
            (ctx.flags & FLAG_PANEL_DISMISS_CLICK) != 0
        };
        DISMISS_CLICK.store(dismiss, Ordering::SeqCst);
        (active, tip)
    }) {
        Some(v) => v,
        None => (0u8, String::from("SkyUltra")),
    };
    let dark = system_taskbar_dark();
    let old_icon = TRAY_ICON.load(Ordering::SeqCst);
    let need_icon = old_icon == 0 || TRAY_ACTIVE.load(Ordering::SeqCst) != active as u32;
    let hicon = if need_icon {
        let h = icon::make_hicon(active, dark);
        if h == 0 {
            log::log_line("tray: make_hicon failed");
            return;
        }
        h
    } else {
        old_icon
    };
    unsafe {
        let mut nid: ffi::NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<ffi::NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = ffi::NIF_MESSAGE | ffi::NIF_ICON | ffi::NIF_TIP;
        nid.uCallbackMessage = WM_APP_TRAY;
        nid.hIcon = hicon;
        ffi::fill_tip(&mut nid.szTip, &tip);
        if !TRAY_ADDED.load(Ordering::SeqCst) {
            if ffi::Shell_NotifyIconW(ffi::NIM_ADD, &nid) != 0 {
                TRAY_ADDED.store(true, Ordering::SeqCst);
                log::log_line(&format!(
                    "tray: icon added active={} dark_taskbar={} tip={}",
                    active, dark, tip
                ));
            } else {
                log::log_line("tray: NIM_ADD failed");
            }
        } else if ffi::Shell_NotifyIconW(ffi::NIM_MODIFY, &nid) == 0 {
            log::log_line("tray: NIM_MODIFY failed");
        }
    }
    if need_icon {
        TRAY_ICON.store(hicon, Ordering::SeqCst);
        TRAY_ACTIVE.store(active as u32, Ordering::SeqCst);
        if old_icon != 0 {
            log::log_line(&format!("tray: icon state active={} tip={}", active, tip));
            unsafe {
                ffi::DestroyIcon(old_icon);
            }
        }
    }
}

fn remove_tray() {
    if !TRAY_ADDED.swap(false, Ordering::SeqCst) {
        return;
    }
    let hwnd = HWND_BRIDGE.load(Ordering::SeqCst);
    unsafe {
        let mut nid: ffi::NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<ffi::NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        ffi::Shell_NotifyIconW(ffi::NIM_DELETE, &nid);
    }
    let h = TRAY_ICON.swap(0, Ordering::SeqCst);
    if h != 0 {
        unsafe {
            ffi::DestroyIcon(h);
        }
    }
    TRAY_ACTIVE.store(255, Ordering::SeqCst);
    log::log_line("tray: icon removed");
}

// ---------------------------------------------------------------------------
// Low-level hooks (Esc closes the panel; a click outside dismisses it)
// ---------------------------------------------------------------------------

extern "system" fn kb_hook(code: i32, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    if code >= 0
        && (wp as u32 == ffi::WM_KEYDOWN || wp as u32 == ffi::WM_SYSKEYDOWN)
        && lp != 0
        && PANEL_SHOWN.load(Ordering::SeqCst)
        && !IN_MENU.load(Ordering::SeqCst)
        // With the confirm dialog open, Esc belongs to the dialog (panel WM_KEYDOWN
        // cancels it) and must not also hide the panel.
        && !dlg::dialog_open()
    {
        let kb = unsafe { &*(lp as *const ffi::KBDLLHOOKSTRUCT) };
        if kb.vkCode == ffi::VK_ESCAPE as u32 {
            let h = HWND_BRIDGE.load(Ordering::SeqCst);
            if h != 0 {
                unsafe {
                    ffi::PostMessageW(h, WM_APP_HIDE, HIDE_ESC, 0);
                }
            }
        }
    }
    unsafe { ffi::CallNextHookEx(0, code, wp, lp) }
}

extern "system" fn mouse_hook(code: i32, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    let m = wp as u32;
    if code >= 0
        && (m == ffi::WM_LBUTTONDOWN || m == ffi::WM_RBUTTONDOWN)
        && lp != 0
        && PANEL_SHOWN.load(Ordering::SeqCst)
        && DISMISS_CLICK.load(Ordering::SeqCst)
        && !IN_MENU.load(Ordering::SeqCst)
    {
        let ms = unsafe { &*(lp as *const ffi::MSLLHOOKSTRUCT) };
        // `MSLLHOOKSTRUCT.pt` is always in physical pixels, while PANEL_L/R/T/B are in
        // this DPI-unaware process's virtualized (logical) space at every point passed to
        // the window APIs. Comparing raw pt against PANEL_* marks every click inside the
        // panel as "outside" at >100% scaling (user-reported: a click closes the panel).
        let (lw, lh, pw, ph) = desktop_logical_physical();
        let inside = physical_point_inside_panel(
            ms.pt.x,
            ms.pt.y,
            PANEL_L.load(Ordering::SeqCst) as i32,
            PANEL_T.load(Ordering::SeqCst) as i32,
            PANEL_R.load(Ordering::SeqCst) as i32,
            PANEL_B.load(Ordering::SeqCst) as i32,
            lw,
            lh,
            pw,
            ph,
        );
        if !inside {
            let h = HWND_BRIDGE.load(Ordering::SeqCst);
            if h != 0 {
                CLICK_PX.store(ms.pt.x as isize, Ordering::SeqCst);
                CLICK_PY.store(ms.pt.y as isize, Ordering::SeqCst);
                unsafe {
                    ffi::PostMessageW(h, WM_APP_HIDE, HIDE_CLICK_OUTSIDE, 0);
                }
            }
        }
    }
    unsafe { ffi::CallNextHookEx(0, code, wp, lp) }
}

fn install_hooks() {
    unsafe {
        let hmod = ffi::GetModuleHandleW(null());
        if HOOK_KB.load(Ordering::SeqCst) == 0 {
            let h = ffi::SetWindowsHookExW(ffi::WH_KEYBOARD_LL, kb_hook, hmod, 0);
            if h == 0 {
                log::log_line("ui: SetWindowsHookExW(kb) failed");
            } else {
                HOOK_KB.store(h, Ordering::SeqCst);
            }
        }
        if HOOK_MOUSE.load(Ordering::SeqCst) == 0 {
            let h = ffi::SetWindowsHookExW(ffi::WH_MOUSE_LL, mouse_hook, hmod, 0);
            if h == 0 {
                log::log_line("ui: SetWindowsHookExW(mouse) failed");
            } else {
                HOOK_MOUSE.store(h, Ordering::SeqCst);
            }
        }
    }
}

fn remove_hooks() {
    unsafe {
        let hk = HOOK_KB.swap(0, Ordering::SeqCst);
        if hk != 0 {
            ffi::UnhookWindowsHookEx(hk);
        }
        let hm = HOOK_MOUSE.swap(0, Ordering::SeqCst);
        if hm != 0 {
            ffi::UnhookWindowsHookEx(hm);
        }
    }
}

// ---------------------------------------------------------------------------
// Panel window
// ---------------------------------------------------------------------------

fn panel_noactivate() -> bool {
    match std::env::var("SKYULTRA_PANEL_NOACTIVATE") {
        Ok(v) => v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes"),
        Err(_) => false,
    }
}

/// O-10: `Shell_NotifyIconGetRect` reports the tray icon in **physical** pixels even when
/// the caller is DPI-unaware, while every coordinate this process passes to the window
/// APIs (`SetWindowPos`, `MonitorFromPoint`, `GetMonitorInfoW`) is virtualized (logical).
/// Scale a physical point into the caller's logical space by the desktop's
/// logical/physical ratio (identity on 100% scaling / single-DPI setups).
fn scale_physical_point(x: i32, y: i32, lw: i32, lh: i32, pw: i32, ph: i32) -> (i32, i32) {
    if pw <= 0 || ph <= 0 || lw <= 0 || lh <= 0 {
        return (x, y);
    }
    let lx = ((x as i64 * lw as i64 + (pw as i64) / 2) / pw as i64) as i32;
    let ly = ((y as i64 * lh as i64 + (ph as i64) / 2) / ph as i64) as i32;
    (lx, ly)
}

/// Desktop logical size (`GetSystemMetrics`, virtualized for this DPI-unaware process)
/// and physical size (`DESKTOPHORZRES / DESKTOPVERTRES`): `(lw, lh, pw, ph)`. Zeros when
/// the caps are unavailable (callers then treat the coordinates as identity).
fn desktop_logical_physical() -> (i32, i32, i32, i32) {
    unsafe {
        let hdc = ffi::GetDC(0);
        if hdc == 0 {
            return (0, 0, 0, 0);
        }
        let pw = ffi::GetDeviceCaps(hdc, ffi::DESKTOPHORZRES);
        let ph = ffi::GetDeviceCaps(hdc, ffi::DESKTOPVERTRES);
        ffi::ReleaseDC(0, hdc);
        let lw = ffi::GetSystemMetrics(ffi::SM_CXSCREEN);
        let lh = ffi::GetSystemMetrics(ffi::SM_CYSCREEN);
        (lw, lh, pw, ph)
    }
}

fn physical_to_logical(x: i32, y: i32) -> (i32, i32) {
    let (lw, lh, pw, ph) = desktop_logical_physical();
    scale_physical_point(x, y, lw, lh, pw, ph)
}

/// Click-outside predicate: a low-level hook point (physical pixels) is inside the panel
/// when, mapped into logical space with the desktop's logical/physical ratio, it falls in
/// the half-open logical panel rectangle `[l, r) × [t, b)`. Identity when the ratio is
/// unknown (100% scaling or caps unavailable).
#[allow(clippy::too_many_arguments)]
fn physical_point_inside_panel(
    px: i32,
    py: i32,
    l: i32,
    t: i32,
    r: i32,
    b: i32,
    lw: i32,
    lh: i32,
    pw: i32,
    ph: i32,
) -> bool {
    let (x, y) = scale_physical_point(px, py, lw, lh, pw, ph);
    x >= l && x < r && y >= t && y < b
}

/// Anchor point for the panel: the tray icon centre when Windows reports its rect (the
/// taskbar may be on any edge), else the cursor position.
fn panel_anchor() -> ffi::POINT {
    let bridge_hwnd = HWND_BRIDGE.load(Ordering::SeqCst);
    if bridge_hwnd != 0 {
        unsafe {
            let id = ffi::NOTIFYICONIDENTIFIER {
                cbSize: std::mem::size_of::<ffi::NOTIFYICONIDENTIFIER>() as u32,
                hWnd: bridge_hwnd,
                uID: TRAY_UID,
                guidItem: [0u8; 16],
            };
            let mut r = ffi::RECT::default();
            if ffi::Shell_NotifyIconGetRect(&id, &mut r) == 0 {
                let (cx, cy) = physical_to_logical((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                return ffi::POINT { x: cx, y: cy };
            }
        }
    }
    let mut pt = ffi::POINT { x: 0, y: 0 };
    unsafe {
        ffi::GetCursorPos(&mut pt);
    }
    pt
}

#[cfg(test)]
mod anchor_tests {
    use super::scale_physical_point;

    #[test]
    fn tray_anchor_physical_to_logical_at_150_percent() {
        // 3840x2160 physical at 150% -> 2560x1440 logical; tray icon at physical (2172,2100).
        assert_eq!(scale_physical_point(2172, 2100, 2560, 1440, 3840, 2160), (1448, 1400));
        // 100% scaling / unknown caps: identity.
        assert_eq!(scale_physical_point(2172, 2100, 3840, 2160, 3840, 2160), (2172, 2100));
        assert_eq!(scale_physical_point(10, 20, 0, 0, 0, 0), (10, 20));
    }
}

#[cfg(test)]
mod click_outside_tests {
    use super::physical_point_inside_panel;

    // 150%: 2560x1440 logical desktop / 3840x2160 physical desktop.
    const LW: i32 = 2560;
    const LH: i32 = 1440;
    const PW: i32 = 3840;
    const PH: i32 = 2160;

    #[test]
    fn dashboard_in_panel_click_at_150_percent_is_inside() {
        // Dashboard (372x277) at logical (1305,1153); Test button centre logical
        // (1305+178, 1153+248) = (1483, 1401) -> physical (2225, 2102).
        let (l, t, r, b) = (1305, 1153, 1677, 1430);
        assert!(physical_point_inside_panel(2225, 2102, l, t, r, b, LW, LH, PW, PH));
        // Left edge: physical 1957 -> logical 1305 (inside); 1956 -> 1304 (outside).
        assert!(physical_point_inside_panel(1957, 1730, l, t, r, b, LW, LH, PW, PH));
        assert!(!physical_point_inside_panel(1956, 1730, l, t, r, b, LW, LH, PW, PH));
        // A panel-relative click at logical (50, 50) -> physical (2025, 1785): inside.
        assert!(physical_point_inside_panel(2025, 1785, l, t, r, b, LW, LH, PW, PH));
        // Far away click (logical 300,300 -> physical 450,450): outside.
        assert!(!physical_point_inside_panel(450, 450, l, t, r, b, LW, LH, PW, PH));
        // Physical coordinates of a far-away click that would look "inside" if compared
        // against the logical rect without conversion: logical rect x 1305..1677,
        // y 1153..1430; physical (1400, 1200) = logical (933, 800) must be outside.
        assert!(!physical_point_inside_panel(1400, 1200, l, t, r, b, LW, LH, PW, PH));
    }

    #[test]
    fn disclaimer_and_gate_heights_at_150_percent() {
        // Disclaimer (372x430) at logical (1262,1000): Agree button centre logical
        // (1262+105, 1000+372) = (1367, 1372) -> physical (2051, 2058).
        let (l, t, r, b) = (1262, 1000, 1634, 1430);
        assert!(physical_point_inside_panel(2051, 2058, l, t, r, b, LW, LH, PW, PH));
        // Same panel slot in the dashboard height (372x277) is also inside its own rect.
        let (l, t, r, b) = (1305, 1153, 1677, 1430);
        assert!(physical_point_inside_panel(2051, 2058, l, t, r, b, LW, LH, PW, PH));
        // Gate (372x359) at logical (1305,1071): Test button centre logical
        // (1305+178, 1071+330) = (1483, 1401) -> physical (2225, 2102).
        let (l, t, r, b) = (1305, 1071, 1677, 1430);
        assert!(physical_point_inside_panel(2225, 2102, l, t, r, b, LW, LH, PW, PH));
        // Confirm dialog confirm button centre, dashboard (logical rect 340x226 at
        // panel +16,+25; confirm at +178,+180 -> logical 1305+16+178+73=1572,
        // 1153+25+180+16=1374) -> physical (2358, 2061): inside, never click_outside.
        assert!(physical_point_inside_panel(2358, 2061, 1305, 1153, 1677, 1430, LW, LH, PW, PH));
    }

    #[test]
    fn identity_at_100_percent_and_unknown_caps() {
        let (l, t, r, b) = (2180, 1153, 2552, 1430);
        // 100%: panel rect == physical rect, hook pt compared directly.
        assert!(physical_point_inside_panel(2400, 1300, l, t, r, b, 2560, 1440, 2560, 1440));
        assert!(physical_point_inside_panel(2400, 1300, l, t, r, b, 3840, 2160, 3840, 2160));
        assert!(!physical_point_inside_panel(200, 200, l, t, r, b, 3840, 2160, 3840, 2160));
        // Caps unavailable: identity fallback, same answer.
        assert!(physical_point_inside_panel(2400, 1300, l, t, r, b, 0, 0, 0, 0));
        assert!(!physical_point_inside_panel(1300, 1200, l, t, r, b, 0, 0, 0, 0));
    }
}

fn show_panel(bring: bool) -> bool {
    let hwnd = HWND_PANEL.load(Ordering::SeqCst);
    if hwnd == 0 {
        return false;
    }
    let (ready, h) = match with_ctx(|ctx| (ctx.st.ready != 0, ctx.height())) {
        Some(v) => v,
        None => (false, panel::PANEL_H_GATE),
    };
    let w = panel::PANEL_W;
    unsafe {
        let pt = panel_anchor();
        let hmon = ffi::MonitorFromPoint(pt, ffi::MONITOR_DEFAULTTONEAREST);
        let mut mi = ffi::MONITORINFO {
            cbSize: std::mem::size_of::<ffi::MONITORINFO>() as u32,
            rcMonitor: ffi::RECT::default(),
            rcWork: ffi::RECT::default(),
            dwFlags: 0,
        };
        if hmon == 0 || ffi::GetMonitorInfoW(hmon, &mut mi) == 0 {
            mi.rcMonitor = ffi::RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
            mi.rcWork = mi.rcMonitor;
        }
        let (x, y) = panel::anchored_frame(w, h, pt, &mi.rcMonitor, &mi.rcWork);
        PANEL_L.store(x as isize, Ordering::SeqCst);
        PANEL_T.store(y as isize, Ordering::SeqCst);
        PANEL_R.store((x + w) as isize, Ordering::SeqCst);
        PANEL_B.store((y + h) as isize, Ordering::SeqCst);
        // SKYULTRA_PANEL_NOACTIVATE=1: show without activation (never take foreground/focus),
        // for verification runs while another app owns the foreground. Default keeps the
        // spec behaviour: activate on show so Esc / click-outside work.
        let noact = panel_noactivate();
        PANEL_SHOWN.store(true, Ordering::SeqCst);
        ffi::SetWindowPos(hwnd, ffi::HWND_TOPMOST, x, y, w, h, ffi::SWP_SHOWWINDOW | ffi::SWP_NOACTIVATE);
        if noact {
            ffi::ShowWindow(hwnd, ffi::SW_SHOWNOACTIVATE);
        } else {
            ffi::ShowWindow(hwnd, ffi::SW_SHOWNORMAL);
            if bring {
                ffi::SetForegroundWindow(hwnd);
                ffi::SetFocus(hwnd);
            }
        }
        ffi::InvalidateRect(hwnd, null(), 0);
        ffi::UpdateWindow(hwnd);
        install_hooks();
        log::log_line(&format!(
            "panel: shown frame=({},{},{},{}) ready={} bring={} noactivate={}",
            x, y, w, h, ready, bring, noact
        ));
    }
    set_shared_visible(true);
    push_event(EV_PANEL_SHOWN, if ready { 1 } else { 0 }, 0);
    true
}

/// SWP_NOZORDER (not in ffi.rs; the panel is already topmost).
const SWP_NOZORDER: ffi::UINT = 0x0004;

/// WP-I: keep the shown panel's height in sync with the current view (Disclaimer 430 /
/// Gate 359 / Dashboard 277). When a timer tick or a control command flips readiness
/// while the panel is open, resize and re-anchor it without activating or re-showing it.
fn relayout_panel_if_shown() {
    let hwnd = HWND_PANEL.load(Ordering::SeqCst);
    if hwnd == 0 || !PANEL_SHOWN.load(Ordering::SeqCst) {
        return;
    }
    let h = match with_ctx(|ctx| ctx.height()) {
        Some(v) => v,
        None => return,
    };
    unsafe {
        let mut r = ffi::RECT::default();
        if ffi::GetWindowRect(hwnd, &mut r) == 0 {
            return;
        }
        let w = panel::PANEL_W;
        if r.right - r.left == w && r.bottom - r.top == h {
            return;
        }
        let pt = panel_anchor();
        let hmon = ffi::MonitorFromPoint(pt, ffi::MONITOR_DEFAULTTONEAREST);
        let mut mi = ffi::MONITORINFO {
            cbSize: std::mem::size_of::<ffi::MONITORINFO>() as u32,
            rcMonitor: ffi::RECT::default(),
            rcWork: ffi::RECT::default(),
            dwFlags: 0,
        };
        if hmon == 0 || ffi::GetMonitorInfoW(hmon, &mut mi) == 0 {
            return;
        }
        let (x, y) = panel::anchored_frame(w, h, pt, &mi.rcMonitor, &mi.rcWork);
        PANEL_L.store(x as isize, Ordering::SeqCst);
        PANEL_T.store(y as isize, Ordering::SeqCst);
        PANEL_R.store((x + w) as isize, Ordering::SeqCst);
        PANEL_B.store((y + h) as isize, Ordering::SeqCst);
        ffi::SetWindowPos(
            hwnd,
            ffi::HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOZORDER | ffi::SWP_NOACTIVATE,
        );
        log::log_line(&format!(
            "panel: relayout size={}x{} frame=({},{})",
            w, h, x, y
        ));
    }
}

fn hide_panel_logged(reason: &str) -> bool {
    let hwnd = HWND_PANEL.load(Ordering::SeqCst);
    if hwnd == 0 || !PANEL_SHOWN.swap(false, Ordering::SeqCst) {
        return false;
    }
    // A hidden panel takes the confirm-dialog overlay with it: report it as cancelled.
    if dlg::dialog_open() {
        dlg::set_dialog_open(false);
        if reason != "quit" {
            push_event(EV_DLG_CANCEL, 0, 0);
        }
    }
    unsafe {
        ffi::ShowWindow(hwnd, ffi::SW_HIDE);
    }
    remove_hooks();
    set_shared_visible(false);
    log::log_line(&format!("panel: hidden reason={}", reason));
    push_event(EV_PANEL_HIDDEN, 0, 0);
    true
}

// ---------------------------------------------------------------------------
// Popup menus
// ---------------------------------------------------------------------------

/// G-11: the tray / overflow "uninstall" item opens the confirm dialog overlay inside
/// the panel; the panel's confirm / cancel hits push EV_DLG_CONFIRM / EV_DLG_CANCEL.
fn open_uninstall_dialog() {
    if !PANEL_SHOWN.load(Ordering::SeqCst) {
        show_panel(true);
    }
    dlg::set_dialog_open(true);
    let p = HWND_PANEL.load(Ordering::SeqCst);
    if p != 0 {
        unsafe {
            ffi::InvalidateRect(p, null(), 0);
        }
    }
    log::log_line("panel: uninstall confirm dialog opened");
}

// Verification hook (only active when SKYULTRA_MENU_PROBE_FILE is set): popup menus are not
// shown, since TrackPopupMenu activates the owner and grabs input from the foreground app.
// The first integer in that file is used as the chosen command id instead (0 = dismissed).
fn menu_probe_cmd() -> Option<i32> {
    let path = std::env::var("SKYULTRA_MENU_PROBE_FILE").ok()?;
    let s = std::fs::read_to_string(path).ok()?;
    Some(s.trim().parse::<i32>().unwrap_or(0))
}

/// Text + flag snapshot for both popup menus (all strings owned, taken under one lock).
struct MenuInfo {
    mf: u32,
    lang_setting: i32,
    update: String,
    toggle_disabled: String,
    toggle_pause: String,
    toggle_enable: String,
    check_update: String,
    refresh: String,
    disclaimer: String,
    auto_update: String,
    test_panel: String,
    copy_logs: String,
    open_log: String,
    uninstall: String,
    restart: String,
    exit: String,
    lang: String,
    lang_auto: String,
    lang_zh: String,
    lang_en: String,
    copy_pipe: String,
    log_folder: String,
    open_panel: String,
    quit_overflow: String,
}

/// Slot 75 already carries the version in the current texts ("发现新版本 vX"); older or
/// placeholder texts may not. Never duplicate the version when both contain it.
fn update_label(slot75: &str, ver: &str) -> String {
    let slot75 = slot75.trim();
    let ver = ver.trim();
    if slot75.is_empty() {
        ver.to_string()
    } else if !ver.is_empty() && !slot75.contains(ver) {
        format!("{} {}", slot75, ver)
    } else {
        slot75.to_string()
    }
}

fn menu_info() -> MenuInfo {
    let d = with_ctx(|ctx| {
        let mf = ctx.menu_flags_eff();
        let running_test = ctx.st.running_test != 0 || (ctx.flags & FLAG_TESTER_ALIVE) != 0;
        let exit_slot = ctx.slot_any(&[SLOT_MENU_EXIT, SLOT_MENU_QUIT]);
        MenuInfo {
            mf,
            lang_setting: ctx.st.lang_setting,
            update: update_label(ctx.slot(SLOT_MENU_UPDATE_VER), ctx.update_ver),
            toggle_disabled: ctx.slot_any(&[SLOT_MENU_TOGGLE_DISABLED, SLOT_MENU_TOGGLE]).to_string(),
            toggle_pause: ctx.slot_any(&[SLOT_MENU_TOGGLE_PAUSE, SLOT_MENU_TOGGLE]).to_string(),
            toggle_enable: ctx.slot_any(&[SLOT_MENU_TOGGLE_ENABLE, SLOT_MENU_TOGGLE]).to_string(),
            check_update: ctx.slot(SLOT_MENU_CHECK_UPDATE).to_string(),
            refresh: ctx.slot(SLOT_MENU_REFRESH).to_string(),
            disclaimer: ctx.slot(SLOT_MENU_DISCLAIMER).to_string(),
            auto_update: ctx.slot(SLOT_MENU_AUTO_UPDATE).to_string(),
            test_panel: if running_test {
                ctx.slot_any(&[SLOT_MENU_TEST_PANEL_CLOSE, SLOT_MENU_TEST_PANEL_OPEN])
            } else {
                ctx.slot(SLOT_MENU_TEST_PANEL_OPEN)
            }
            .to_string(),
            copy_logs: ctx.slot_any(&[SLOT_MENU_COPY_LOGS, SLOT_COPY_LOGS]).to_string(),
            open_log: ctx.slot(SLOT_MENU_OPEN_LOG_FILE).to_string(),
            uninstall: ctx.slot_any(&[SLOT_MENU_UNINSTALL, SLOT_UNINSTALL]).to_string(),
            restart: ctx.slot(SLOT_MENU_RESTART).to_string(),
            exit: if exit_slot.is_empty() { String::from("SkyUltra") } else { exit_slot.to_string() },
            lang: ctx.slot(SLOT_MENU_LANG).to_string(),
            lang_auto: ctx.slot(SLOT_LANG_AUTO).to_string(),
            lang_zh: ctx.slot(SLOT_LANG_ZH).to_string(),
            lang_en: ctx.slot(SLOT_LANG_EN).to_string(),
            copy_pipe: ctx.slot(SLOT_COPY_PIPE).to_string(),
            log_folder: ctx.slot(SLOT_LOG_FOLDER).to_string(),
            open_panel: ctx.slot(SLOT_MENU_OPEN).to_string(),
            quit_overflow: ctx.slot_any(&[SLOT_OVERFLOW_QUIT, SLOT_MENU_QUIT]).to_string(),
        }
    });
    d.unwrap_or(MenuInfo {
        mf: 0,
        lang_setting: 0,
        update: String::new(),
        toggle_disabled: String::new(),
        toggle_pause: String::new(),
        toggle_enable: String::new(),
        check_update: String::new(),
        refresh: String::new(),
        disclaimer: String::new(),
        auto_update: String::new(),
        test_panel: String::new(),
        copy_logs: String::new(),
        open_log: String::new(),
        uninstall: String::new(),
        restart: String::new(),
        exit: String::from("SkyUltra"),
        lang: String::new(),
        lang_auto: String::new(),
        lang_zh: String::new(),
        lang_en: String::new(),
        copy_pipe: String::new(),
        log_folder: String::new(),
        open_panel: String::new(),
        quit_overflow: String::new(),
    })
}

fn en(ok: bool) -> ffi::UINT {
    if ok {
        ffi::MF_STRING
    } else {
        ffi::MF_STRING | ffi::MF_GRAYED
    }
}

fn check_style(checked: bool) -> ffi::UINT {
    if checked {
        ffi::MF_STRING | ffi::MF_CHECKED
    } else {
        ffi::MF_STRING
    }
}

fn append_item(hm: ffi::HMENU, flags: ffi::UINT, id: usize, label: &str) {
    let w = ffi::wide(label);
    unsafe {
        ffi::AppendMenuW(hm, flags, id, w.as_ptr());
    }
}

fn append_sep(hm: ffi::HMENU) {
    unsafe {
        ffi::AppendMenuW(hm, ffi::MF_SEPARATOR, 0, null());
    }
}

/// Language submenu (auto / 中文 / English) checked from `st.lang_setting`.
fn append_lang_menu(hm: ffi::HMENU, info: &MenuInfo, names: &mut Vec<(usize, &'static str)>) {
    unsafe {
        let sub = ffi::CreatePopupMenu();
        if sub == 0 {
            return;
        }
        let entries: [(usize, &str, &'static str, i32); 3] = [
            (CMD_LANG_AUTO, &info.lang_auto, "lang_auto", 0),
            (CMD_LANG_ZH, &info.lang_zh, "lang_zh", 1),
            (CMD_LANG_EN, &info.lang_en, "lang_en", 2),
        ];
        for (id, label, name, value) in entries {
            append_item(sub, check_style(info.lang_setting == value), id, label);
            names.push((id, name));
        }
        let title = ffi::wide(&info.lang);
        ffi::AppendMenuW(hm, ffi::MF_POPUP, sub as usize, title.as_ptr());
    }
}

fn probe_log(prefix: &str, names: &[(usize, &'static str)], cmd: i32) {
    let mut s = String::new();
    for (n, (id, name)) in names.iter().enumerate() {
        if n > 0 {
            s.push(',');
        }
        s.push_str(&format!("{}={}", id, name));
    }
    log::log_line(&format!("{} items={} [{}] cmd={}", prefix, names.len(), s, cmd));
}

fn show_tray_menu(owner: ffi::HWND) {
    let info = menu_info();
    let mf = info.mf;
    let busy = mf & MENU_FLAG_TOOLS_BUSY != 0;
    unsafe {
        let hm = ffi::CreatePopupMenu();
        if hm == 0 {
            log::log_line("tray: CreatePopupMenu failed");
            return;
        }
        let mut names: Vec<(usize, &'static str)> = Vec::new();
        if mf & MENU_FLAG_HAS_UPDATE != 0 {
            append_item(hm, ffi::MF_STRING, CMD_TRAY_UPDATE, &info.update);
            names.push((CMD_TRAY_UPDATE, "update"));
        }
        if mf & MENU_FLAG_TOGGLE_ALL_ENABLED == 0 {
            append_item(hm, en(false), CMD_MENU_TOGGLE, &info.toggle_disabled);
        } else if mf & MENU_FLAG_TOGGLE_ALL_CHECKED != 0 {
            append_item(hm, check_style(true), CMD_MENU_TOGGLE, &info.toggle_pause);
        } else {
            append_item(hm, ffi::MF_STRING, CMD_MENU_TOGGLE, &info.toggle_enable);
        }
        names.push((CMD_MENU_TOGGLE, "toggle"));
        append_item(hm, en(mf & MENU_FLAG_CHECK_UPDATE_ENABLED != 0 && !busy), CMD_TRAY_CHECK_UPDATE, &info.check_update);
        names.push((CMD_TRAY_CHECK_UPDATE, "check_update"));
        append_sep(hm);
        append_item(hm, ffi::MF_STRING, CMD_MENU_OPEN, &info.open_panel);
        names.push((CMD_MENU_OPEN, "open"));
        append_item(hm, en(!busy), CMD_TRAY_REFRESH, &info.refresh);
        names.push((CMD_TRAY_REFRESH, "refresh"));
        append_item(hm, en(!busy), CMD_TRAY_COPY_LOGS, &info.copy_logs);
        names.push((CMD_TRAY_COPY_LOGS, "copy_logs"));
        append_item(hm, en(!busy), CMD_TRAY_OPEN_LOG, &info.open_log);
        names.push((CMD_TRAY_OPEN_LOG, "open_log_file"));
        append_item(hm, en(mf & MENU_FLAG_DISCLAIMER_DISABLED == 0), CMD_TRAY_DISCLAIMER, &info.disclaimer);
        names.push((CMD_TRAY_DISCLAIMER, "disclaimer"));
        append_item(hm, en(mf & MENU_FLAG_UNINSTALL_ENABLED != 0 && !busy), CMD_TRAY_UNINSTALL, &info.uninstall);
        names.push((CMD_TRAY_UNINSTALL, "uninstall"));
        append_item(hm, en(!busy), CMD_TRAY_RESTART, &info.restart);
        names.push((CMD_TRAY_RESTART, "restart"));
        append_sep(hm);
        append_item(hm, check_style(mf & MENU_FLAG_AUTO_UPDATE_CHECKED != 0), CMD_TRAY_AUTO_UPDATE, &info.auto_update);
        names.push((CMD_TRAY_AUTO_UPDATE, "auto_update"));
        append_lang_menu(hm, &info, &mut names);
        append_sep(hm);
        append_item(hm, ffi::MF_STRING, CMD_MENU_QUIT, &info.exit);
        names.push((CMD_MENU_QUIT, "quit"));

        let mut pt = ffi::POINT { x: 0, y: 0 };
        ffi::GetCursorPos(&mut pt);
        let cmd = if let Some(c) = menu_probe_cmd() {
            ffi::DestroyMenu(hm);
            log::log_line(&format!("tray: menu flags=0x{:X} (probe)", mf));
            probe_log("tray: menu probe (not shown)", &names, c);
            c
        } else {
            ffi::SetForegroundWindow(owner);
            let c = ffi::TrackPopupMenu(hm, ffi::TPM_RIGHTBUTTON | ffi::TPM_RETURNCMD, pt.x, pt.y, 0, owner, null());
            ffi::PostMessageW(owner, WM_NULL, 0, 0);
            ffi::DestroyMenu(hm);
            log::log_line(&format!("tray: menu closed cmd={}", c));
            c
        };
        match cmd as usize {
            CMD_MENU_OPEN => push_event(EV_MENU_OPEN_PANEL, 0, 0),
            CMD_MENU_TOGGLE => push_event(EV_MENU_TOGGLE_ALL, 0, 0),
            CMD_TRAY_UPDATE | CMD_TRAY_CHECK_UPDATE => push_event(EV_MENU_CHECK_UPDATE, 0, 0),
            CMD_TRAY_REFRESH => push_event(EV_MENU_REFRESH, 0, 0),
            CMD_TRAY_COPY_LOGS => push_event(EV_MENU_COPY_LOGS, 0, 0),
            CMD_TRAY_OPEN_LOG => push_event(EV_MENU_OPEN_LOG_FILE, 0, 0),
            CMD_TRAY_DISCLAIMER => push_event(EV_MENU_DISCLAIMER, 0, 0),
            CMD_TRAY_UNINSTALL => open_uninstall_dialog(),
            CMD_TRAY_RESTART => push_event(EV_MENU_RESTART, 0, 0),
            CMD_TRAY_AUTO_UPDATE => push_event(EV_MENU_AUTO_UPDATE, 0, 0),
            CMD_LANG_AUTO => push_event(EV_OVERFLOW_LANG_AUTO, 0, 0),
            CMD_LANG_ZH => push_event(EV_OVERFLOW_LANG_ZH, 0, 0),
            CMD_LANG_EN => push_event(EV_OVERFLOW_LANG_EN, 0, 0),
            CMD_MENU_QUIT => push_event(EV_QUIT, 0, 0),
            _ => {}
        }
    }
}

fn show_overflow_menu(owner: ffi::HWND) {
    let info = menu_info();
    let mf = info.mf;
    let busy = mf & MENU_FLAG_TOOLS_BUSY != 0;
    unsafe {
        let hm = ffi::CreatePopupMenu();
        if hm == 0 {
            log::log_line("panel: CreatePopupMenu failed");
            return;
        }
        let mut names: Vec<(usize, &'static str)> = Vec::new();
        append_lang_menu(hm, &info, &mut names);
        append_sep(hm);
        append_item(hm, ffi::MF_STRING, CMD_OV_TEST_PANEL, &info.test_panel);
        names.push((CMD_OV_TEST_PANEL, "test_panel"));
        append_item(hm, en(!busy), CMD_OV_COPY_LOGS, &info.copy_logs);
        names.push((CMD_OV_COPY_LOGS, "copy_logs"));
        append_item(hm, en(!busy), CMD_OV_REFRESH, &info.refresh);
        names.push((CMD_OV_REFRESH, "refresh"));
        append_item(hm, en(mf & MENU_FLAG_DISCLAIMER_DISABLED == 0), CMD_OV_DISCLAIMER, &info.disclaimer);
        names.push((CMD_OV_DISCLAIMER, "disclaimer"));
        append_sep(hm);
        append_item(hm, en(!busy), CMD_COPY_PIPE, &info.copy_pipe);
        names.push((CMD_COPY_PIPE, "copy_pipe"));
        append_item(hm, en(!busy), CMD_LOG_FOLDER, &info.log_folder);
        names.push((CMD_LOG_FOLDER, "log_folder"));
        append_item(hm, en(mf & MENU_FLAG_CHECK_UPDATE_ENABLED != 0 && !busy), CMD_OV_CHECK_UPDATE, &info.check_update);
        names.push((CMD_OV_CHECK_UPDATE, "check_update"));
        append_item(hm, check_style(mf & MENU_FLAG_AUTO_UPDATE_CHECKED != 0), CMD_OV_AUTO_UPDATE, &info.auto_update);
        names.push((CMD_OV_AUTO_UPDATE, "auto_update"));
        append_item(hm, en(!busy), CMD_OV_RESTART, &info.restart);
        names.push((CMD_OV_RESTART, "restart"));
        append_sep(hm);
        append_item(hm, en(mf & MENU_FLAG_UNINSTALL_ENABLED != 0 && !busy), CMD_UNINSTALL, &info.uninstall);
        names.push((CMD_UNINSTALL, "uninstall"));
        append_sep(hm);
        append_item(hm, ffi::MF_STRING, CMD_OVERFLOW_QUIT, &info.quit_overflow);
        names.push((CMD_OVERFLOW_QUIT, "quit"));

        let mut pt = ffi::POINT { x: 0, y: 0 };
        ffi::GetCursorPos(&mut pt);
        let cmd = if let Some(c) = menu_probe_cmd() {
            ffi::DestroyMenu(hm);
            log::log_line(&format!("panel: overflow menu flags=0x{:X} (probe)", mf));
            probe_log("panel: overflow menu probe (not shown)", &names, c);
            c
        } else {
            ffi::SetForegroundWindow(owner);
            IN_MENU.store(true, Ordering::SeqCst);
            let c = ffi::TrackPopupMenu(hm, ffi::TPM_RIGHTBUTTON | ffi::TPM_RETURNCMD, pt.x, pt.y, 0, owner, null());
            IN_MENU.store(false, Ordering::SeqCst);
            ffi::PostMessageW(owner, WM_NULL, 0, 0);
            ffi::DestroyMenu(hm);
            log::log_line(&format!("panel: overflow menu closed cmd={}", c));
            c
        };
        match cmd as usize {
            CMD_LANG_AUTO => push_event(EV_OVERFLOW_LANG_AUTO, 0, 0),
            CMD_LANG_ZH => push_event(EV_OVERFLOW_LANG_ZH, 0, 0),
            CMD_LANG_EN => push_event(EV_OVERFLOW_LANG_EN, 0, 0),
            CMD_LOG_FOLDER => push_event(EV_OVERFLOW_LOG_FOLDER, 0, 0),
            CMD_COPY_PIPE => push_event(EV_OVERFLOW_COPY_PIPE, 0, 0),
            CMD_UNINSTALL => open_uninstall_dialog(),
            CMD_OVERFLOW_QUIT => push_event(EV_QUIT, 0, 0),
            CMD_OV_TEST_PANEL => push_event(EV_PANEL_BTN_TEST, 8, 0),
            CMD_OV_COPY_LOGS => push_event(EV_MENU_COPY_LOGS, 0, 0),
            CMD_OV_REFRESH => push_event(EV_MENU_REFRESH, 0, 0),
            CMD_OV_DISCLAIMER => push_event(EV_MENU_DISCLAIMER, 0, 0),
            CMD_OV_CHECK_UPDATE => push_event(EV_MENU_CHECK_UPDATE, 0, 0),
            CMD_OV_AUTO_UPDATE => push_event(EV_MENU_AUTO_UPDATE, 0, 0),
            CMD_OV_RESTART => push_event(EV_MENU_RESTART, 0, 0),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Window procedures
// ---------------------------------------------------------------------------

fn shutdown_ui(bridge_hwnd: ffi::HWND) {
    remove_hooks();
    // wp0-contracts §9: tell Rattle the bridge is quitting and wake any waiter so no
    // zombie process stays behind with its message loop gone.
    push_event(EV_QUIT, 0, 0);
    set_exiting();
    unsafe {
        ffi::KillTimer(bridge_hwnd, TIMER_ID);
        hide_panel_logged("quit");
        remove_tray();
        let p = HWND_PANEL.swap(0, Ordering::SeqCst);
        if p != 0 {
            ffi::DestroyWindow(p);
        }
        HWND_BRIDGE.store(0, Ordering::SeqCst);
        ffi::DestroyWindow(bridge_hwnd);
        ffi::PostQuitMessage(0);
        log::log_line("ui: shutdown requested");
    }
}

/// Language id (0 zh, 1 en) from the user default locale name.
fn system_locale_lang() -> i32 {
    unsafe {
        let mut buf = [0u16; 85];
        let n = ffi::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return 0;
        }
        let mut s = String::new();
        for &c in buf.iter().take((n as usize).saturating_sub(1).min(buf.len())) {
            if c == 0 {
                break;
            }
            s.push(c as u8 as char);
        }
        if s.to_ascii_lowercase().starts_with("zh") { 0 } else { 1 }
    }
}

extern "system" fn bridge_wndproc(hwnd: ffi::HWND, msg: ffi::UINT, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    match msg {
        WM_APP_TRAY => {
            let mouse = (lp & 0xFFFF) as u32;
            if mouse == ffi::WM_LBUTTONUP {
                log::log_line("tray: left click");
                push_event(EV_TRAY_LEFT, 0, 0);
            } else if mouse == ffi::WM_RBUTTONUP {
                log::log_line("tray: right click");
                // G-04: right click hides the panel before the menu pops up.
                hide_panel_logged("tray_menu");
                show_tray_menu(hwnd);
            }
            0
        }
        ffi::WM_TIMER => {
            if wp == TIMER_ID {
                push_event(EV_TIMER_TICK, 0, 0);
            }
            0
        }
        WM_APP_REFRESH => {
            REFRESH_PENDING.store(false, Ordering::Release);
            refresh_tray();
            relayout_panel_if_shown();
            let p = HWND_PANEL.load(Ordering::SeqCst);
            if p != 0 && PANEL_SHOWN.load(Ordering::SeqCst) {
                unsafe {
                    ffi::InvalidateRect(p, null(), 0);
                }
            }
            0
        }
        WM_APP_SHOW => {
            if show_panel(wp != 0) { 1 } else { 0 }
        }
        WM_APP_HIDE => {
            let reason = match wp {
                HIDE_CLICK_OUTSIDE => "click_outside",
                HIDE_ESC => "esc",
                _ => "request",
            };
            if wp == HIDE_CLICK_OUTSIDE {
                let px = CLICK_PX.load(Ordering::SeqCst) as i32;
                let py = CLICK_PY.load(Ordering::SeqCst) as i32;
                let (lx, ly) = physical_to_logical(px, py);
                log::log_line(&format!(
                    "panel: click_outside pt_physical=({},{}) pt_logical=({},{}) rect=({},{},{},{})",
                    px,
                    py,
                    lx,
                    ly,
                    PANEL_L.load(Ordering::SeqCst),
                    PANEL_T.load(Ordering::SeqCst),
                    PANEL_R.load(Ordering::SeqCst),
                    PANEL_B.load(Ordering::SeqCst)
                ));
            }
            hide_panel_logged(reason);
            0
        }
        WM_APP_TOGGLE => {
            if PANEL_SHOWN.load(Ordering::SeqCst) {
                hide_panel_logged("toggle");
                0
            } else if show_panel(true) {
                1
            } else {
                0
            }
        }
        WM_APP_QUIT => {
            shutdown_ui(hwnd);
            0
        }
        WM_APP_TOAST => {
            dlg::on_toast(wp as i32);
            0
        }
        ffi::WM_SETTINGCHANGE => {
            // Lets Rattle re-resolve "auto" language and refresh the tray/menu texts.
            let lang = system_locale_lang();
            log::log_line(&format!("ui: WM_SETTINGCHANGE sys_lang={}", lang));
            push_event(EV_SYS_LANG_CHANGED, lang, 0);
            0
        }
        _ => unsafe { ffi::DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Dispatch a panel click after the bridge lock is released.
fn on_panel_hit(hit: panel::Hit, x: i32, y: i32, hwnd: ffi::HWND) {
    match hit {
        panel::Hit::None => {}
        panel::Hit::Test => {
            log::log_line(&format!("panel: click test ({},{})", x, y));
            push_event(EV_PANEL_BTN_TEST, x, y);
        }
        panel::Hit::ToggleMirror => {
            log::log_line(&format!("panel: click toggle mirror ({},{})", x, y));
            push_event(EV_PANEL_BTN_MIRROR, x, y);
        }
        panel::Hit::ToggleVhid => {
            log::log_line(&format!("panel: click toggle vhid ({},{})", x, y));
            push_event(EV_PANEL_BTN_VHID, x, y);
        }
        panel::Hit::CopyLogs => {
            log::log_line("panel: click copy logs");
            push_event(EV_MENU_COPY_LOGS, 0, 0);
        }
        panel::Hit::More => {
            log::log_line(&format!("panel: click more ({},{})", x, y));
            push_event(EV_PANEL_BTN_MORE, x, y);
            show_overflow_menu(hwnd);
        }
        panel::Hit::Row1Action => {
            log::log_line("panel: row1 action (refresh)");
            push_event(EV_MENU_REFRESH, 0, 0);
        }
        panel::Hit::Row2Action => {
            log::log_line("panel: row2 action");
            push_event(EV_GATE_ROW2_ACTION, 0, 0);
        }
        panel::Hit::Row3Action => {
            log::log_line("panel: row3 action");
            push_event(EV_GATE_ROW3_ACTION, 0, 0);
        }
        panel::Hit::DisclaimerAgree => {
            log::log_line("panel: disclaimer agree");
            // a=1: the disclaimer confirm (a=0 is uninstall, never use it here).
            push_event(EV_DLG_CONFIRM, 1, 0);
        }
        panel::Hit::DisclaimerQuit => {
            log::log_line("panel: disclaimer quit");
            push_event(EV_QUIT, 0, 0);
        }
        panel::Hit::ReviewClose => {
            // Re-opened disclaimer: client-side close only, no event / no state change.
            hide_panel_logged("review_close");
        }
        panel::Hit::DlgConfirm => {
            dlg::set_dialog_open(false);
            log::log_line("panel: dlg confirm");
            push_event(EV_DLG_CONFIRM, 0, 0);
        }
        panel::Hit::DlgCancel => {
            dlg::set_dialog_open(false);
            log::log_line("panel: dlg cancel");
            push_event(EV_DLG_CANCEL, 0, 0);
        }
    }
}

extern "system" fn panel_wndproc(hwnd: ffi::HWND, msg: ffi::UINT, wp: ffi::WPARAM, lp: ffi::LPARAM) -> ffi::LRESULT {
    match msg {
        ffi::WM_PAINT => {
            let dlg_open = dlg::dialog_open();
            with_ctx(|ctx| panel::paint(hwnd, ctx, dlg_open));
            0
        }
        ffi::WM_ERASEBKGND => 1,
        ffi::WM_KEYDOWN => {
            if wp == ffi::VK_ESCAPE {
                if dlg::dialog_open() {
                    dlg::set_dialog_open(false);
                    push_event(EV_DLG_CANCEL, 0, 0);
                } else {
                    hide_panel_logged("esc");
                }
            }
            0
        }
        ffi::WM_ACTIVATE => {
            if (wp & 0xFFFF) as usize == ffi::WA_INACTIVE && !IN_MENU.load(Ordering::SeqCst) {
                hide_panel_logged("deactivate");
            }
            unsafe { ffi::DefWindowProcW(hwnd, msg, wp, lp) }
        }
        ffi::WM_LBUTTONUP => {
            let x = ((lp & 0xFFFF) as i16) as i32;
            let y = (((lp >> 16) & 0xFFFF) as i16) as i32;
            let dlg_open = dlg::dialog_open();
            let hit = with_ctx(|ctx| panel::hit_test(ctx, dlg_open, x, y)).unwrap_or(panel::Hit::None);
            on_panel_hit(hit, x, y, hwnd);
            0
        }
        _ => unsafe { ffi::DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

// ---------------------------------------------------------------------------
// UI thread
// ---------------------------------------------------------------------------

pub fn ui_thread(rx: mpsc::Sender<()>) {
    unsafe {
        let hinst = ffi::GetModuleHandleW(null());
        let hcursor = ffi::LoadCursorW(0, ffi::IDC_ARROW);
        let bridge_cls = ffi::wide("SkyUltraBridge");
        let panel_cls = ffi::wide("SkyUltraPanel");
        let bridge_wc = ffi::WNDCLASSEXW {
            cbSize: std::mem::size_of::<ffi::WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: bridge_wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: 0,
            hCursor: hcursor,
            hbrBackground: 0,
            lpszMenuName: null(),
            lpszClassName: bridge_cls.as_ptr(),
            hIconSm: 0,
        };
        if ffi::RegisterClassExW(&bridge_wc) == 0 {
            log::log_line("ui: RegisterClassExW(SkyUltraBridge) failed");
            let _ = rx.send(());
            return;
        }
        let panel_wc = ffi::WNDCLASSEXW {
            lpfnWndProc: panel_wndproc,
            lpszClassName: panel_cls.as_ptr(),
            ..bridge_wc
        };
        if ffi::RegisterClassExW(&panel_wc) == 0 {
            log::log_line("ui: RegisterClassExW(SkyUltraPanel) failed");
            let _ = rx.send(());
            return;
        }
        dlg::register(hinst);
        let bname = ffi::wide("SkyUltraBridge");
        let pname = ffi::wide("SkyUltra");
        let bridge_hwnd = ffi::CreateWindowExW(
            0, bridge_cls.as_ptr(), bname.as_ptr(), 0, 0, 0, 0, 0, 0, 0, hinst, null_mut(),
        );
        if bridge_hwnd == 0 {
            log::log_line("ui: CreateWindowExW(bridge) failed");
            let _ = rx.send(());
            return;
        }
        let panel_ex = ffi::WS_EX_TOOLWINDOW
            | ffi::WS_EX_TOPMOST
            | if panel_noactivate() { ffi::WS_EX_NOACTIVATE } else { 0 };
        let panel_hwnd = ffi::CreateWindowExW(
            panel_ex,
            panel_cls.as_ptr(),
            pname.as_ptr(),
            ffi::WS_POPUP,
            0,
            0,
            panel::PANEL_W,
            panel::PANEL_H_GATE,
            0,
            0,
            hinst,
            null_mut(),
        );
        if panel_hwnd == 0 {
            log::log_line("ui: CreateWindowExW(panel) failed");
            ffi::DestroyWindow(bridge_hwnd);
            let _ = rx.send(());
            return;
        }
        HWND_BRIDGE.store(bridge_hwnd, Ordering::SeqCst);
        HWND_PANEL.store(panel_hwnd, Ordering::SeqCst);
        ffi::SetTimer(bridge_hwnd, TIMER_ID, TIMER_MS, null());
        refresh_tray();
        log::log_line("ui: thread started");
        let _ = rx.send(());
        let mut msg: ffi::MSG = std::mem::zeroed();
        while ffi::GetMessageW(&mut msg, 0, 0, 0) > 0 {
            ffi::TranslateMessage(&msg);
            ffi::DispatchMessageW(&msg);
        }
        log::log_line("ui: message loop ended");
    }
}

// ---------------------------------------------------------------------------
// Cross-thread requests (called from Rattle's thread via lib.rs exports)
// ---------------------------------------------------------------------------

pub fn is_ready() -> bool {
    HWND_BRIDGE.load(Ordering::SeqCst) != 0 && HWND_PANEL.load(Ordering::SeqCst) != 0
}

/// R11: coalesced, asynchronous UI refresh. `publish()` on the Rattle thread
/// writes ~96 text slots + flags + state, and each `wb_set_*` used to call
/// `SendMessageW(WM_APP_REFRESH)` synchronously — ~100 cross-thread round
/// trips (measured 20-40 ms per publish). Now the first call posts ONE
/// `WM_APP_REFRESH` and the rest collapse into it; the UI thread refreshes
/// once with the latest state when it drains its queue.
static REFRESH_PENDING: AtomicBool = AtomicBool::new(false);

pub fn notify_refresh() {
    let h = HWND_BRIDGE.load(Ordering::SeqCst);
    if h == 0 {
        return;
    }
    if REFRESH_PENDING.swap(true, Ordering::AcqRel) {
        return; // a refresh message is already queued; it will see the newest state
    }
    let ok = unsafe { ffi::PostMessageW(h, WM_APP_REFRESH, 0, 0) };
    if ok == 0 {
        REFRESH_PENDING.store(false, Ordering::Release);
    }
}

/// Post a toast request (`dlg::on_toast` codes) to the UI thread. Non-blocking: safe to
/// call from any thread, including the Rattle event loop.
pub fn notify_toast(code: i32) -> bool {
    let h = HWND_BRIDGE.load(Ordering::SeqCst);
    if h == 0 {
        return false;
    }
    unsafe { ffi::PostMessageW(h, WM_APP_TOAST, code as usize, 0) != 0 }
}

pub fn request_show(bring: bool) -> i32 {
    let h = HWND_BRIDGE.load(Ordering::SeqCst);
    if h == 0 {
        return 0;
    }
    unsafe { ffi::SendMessageW(h, WM_APP_SHOW, if bring { 1 } else { 0 }, 0) as i32 }
}

pub fn request_hide() -> i32 {
    let h = HWND_BRIDGE.load(Ordering::SeqCst);
    if h == 0 {
        return 0;
    }
    unsafe { ffi::SendMessageW(h, WM_APP_HIDE, HIDE_REQUEST, 0) as i32 }
}

pub fn request_toggle() -> i32 {
    let h = HWND_BRIDGE.load(Ordering::SeqCst);
    if h == 0 {
        return 0;
    }
    unsafe { ffi::SendMessageW(h, WM_APP_TOGGLE, 0, 0) as i32 }
}

pub fn request_quit() {
    let h = HWND_BRIDGE.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            ffi::SendMessageW(h, WM_APP_QUIT, 0, 0);
        }
    }
}

pub fn panel_visible() -> bool {
    PANEL_SHOWN.load(Ordering::SeqCst)
}

pub fn panel_hwnd() -> ffi::HWND {
    HWND_PANEL.load(Ordering::SeqCst)
}

pub fn tray_active() -> i32 {
    let v = TRAY_ACTIVE.load(Ordering::SeqCst);
    if v == 255 { -1 } else { v as i32 }
}

pub fn panel_rect() -> Option<(i32, i32, i32, i32)> {
    if !PANEL_SHOWN.load(Ordering::SeqCst) {
        return None;
    }
    let hwnd = HWND_PANEL.load(Ordering::SeqCst);
    if hwnd == 0 {
        return None;
    }
    let mut r = ffi::RECT::default();
    let ok = unsafe { ffi::GetWindowRect(hwnd, &mut r) };
    if ok == 0 {
        return None;
    }
    Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
}
