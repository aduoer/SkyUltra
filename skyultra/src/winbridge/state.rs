//! Shared state between the Rattle caller thread and the Win32 UI thread,
//! plus the DLL -> Rattle event queue.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

pub const NUM_SLOTS: usize = 96;

// ---- Event kinds (must match skyultra/src/events.rt) ----
pub const EV_NONE: i32 = 0;
pub const EV_TRAY_LEFT: i32 = 1;
pub const EV_MENU_OPEN_PANEL: i32 = 2;
pub const EV_MENU_TOGGLE_ALL: i32 = 3;
pub const EV_QUIT: i32 = 4;
pub const EV_TIMER_TICK: i32 = 5;
pub const EV_PANEL_SHOWN: i32 = 6;
pub const EV_PANEL_HIDDEN: i32 = 7;
pub const EV_PANEL_BTN_TEST: i32 = 8;
pub const EV_PANEL_BTN_MORE: i32 = 9;
pub const EV_OVERFLOW_LANG_AUTO: i32 = 10;
pub const EV_OVERFLOW_LANG_ZH: i32 = 11;
pub const EV_OVERFLOW_LANG_EN: i32 = 12;
pub const EV_OVERFLOW_LOG_FOLDER: i32 = 13;
pub const EV_OVERFLOW_COPY_PIPE: i32 = 14;
pub const EV_OVERFLOW_UNINSTALL: i32 = 15;
// WP-0 contract freeze: new event ids start at 16 (see wp0-contracts.md).
pub const EV_MENU_CHECK_UPDATE: i32 = 16;
pub const EV_MENU_REFRESH: i32 = 17;
pub const EV_MENU_COPY_LOGS: i32 = 18;
pub const EV_MENU_OPEN_LOG_FILE: i32 = 19;
pub const EV_MENU_RESTART: i32 = 20;
pub const EV_MENU_DISCLAIMER: i32 = 21;
pub const EV_GATE_ROW2_ACTION: i32 = 22;
pub const EV_GATE_ROW3_ACTION: i32 = 23;
pub const EV_SYS_LANG_CHANGED: i32 = 24;
pub const EV_DLG_CONFIRM: i32 = 25;
pub const EV_DLG_CANCEL: i32 = 26;
pub const EV_DRIVER_RESULT: i32 = 27;
pub const EV_CMD_REQUEST: i32 = 28;
pub const EV_TESTER_STARTED: i32 = 29;
pub const EV_TESTER_EXITED: i32 = 30;
pub const EV_APP_QUIT: i32 = 31;
// WP-E (round 3): mirror worker stats pushed to Rattle when they change.
pub const EV_MIRROR_STATS: i32 = 32; // a = protected_windows, b = mirror_windows
pub const EV_MIRROR_FRAMES: i32 = 33; // a = captured_frames (capture attempts), b = wda_blocked (KernelBlockedBlank)
// WP-I (round 4): per-switch panel buttons + auto-update preference (must match events.rt).
pub const EV_PANEL_BTN_MIRROR: i32 = 34; // a = x, b = y (dashboard row 1 toggle)
pub const EV_PANEL_BTN_VHID: i32 = 35; // a = x, b = y (dashboard row 2 toggle)
pub const EV_MENU_AUTO_UPDATE: i32 = 36; // toggle AutoCheckUpdates

// ---- Text slots (must match skyultra/src/texts.rt) ----
pub const SLOT_TITLE: usize = 0;
pub const SLOT_VERSION: usize = 1;
pub const SLOT_SUBTITLE: usize = 2;
pub const SLOT_PILL: usize = 3;
pub const SLOT_ROW1_TITLE: usize = 4;
pub const SLOT_ROW1_SUB: usize = 5;
pub const SLOT_ROW2_TITLE: usize = 6;
pub const SLOT_ROW2_SUB: usize = 7;
pub const SLOT_ROW2_ACTION: usize = 8;
pub const SLOT_ROW3_TITLE: usize = 9;
pub const SLOT_ROW3_SUB: usize = 10;
pub const SLOT_ROW3_ACTION: usize = 11;
pub const SLOT_NOTE: usize = 12;
pub const SLOT_TEST_BTN: usize = 13;
pub const SLOT_MORE_BTN: usize = 14;
pub const SLOT_MENU_OPEN: usize = 15;
pub const SLOT_MENU_TOGGLE: usize = 16;
pub const SLOT_MENU_QUIT: usize = 17;
pub const SLOT_TRAY_TIP: usize = 18;
pub const SLOT_LANG_AUTO: usize = 19;
pub const SLOT_LANG_ZH: usize = 20;
pub const SLOT_LANG_EN: usize = 21;
pub const SLOT_LOG_FOLDER: usize = 22;
pub const SLOT_COPY_PIPE: usize = 23;
pub const SLOT_UNINSTALL: usize = 24;
pub const SLOT_OVERFLOW_QUIT: usize = 25;
pub const SLOT_DASH_MIRROR_TITLE: usize = 26;
pub const SLOT_DASH_MIRROR_SUB: usize = 27;
pub const SLOT_TOGGLE_ON: usize = 28;
pub const SLOT_TOGGLE_OFF: usize = 29;
pub const SLOT_DASH_VHID_TITLE: usize = 30;
pub const SLOT_DASH_VHID_SUB: usize = 31;
pub const SLOT_STATS: usize = 32;
// WP-0 contract freeze: new slots 33..=95 (see wp0-contracts.md).
pub const SLOT_DISCLAIMER_TITLE: usize = 33;
pub const SLOT_DISCLAIMER_SUB: usize = 34;
pub const SLOT_DISCLAIMER_PILL: usize = 35;
pub const SLOT_DISCLAIMER_BODY: usize = 36;
pub const SLOT_DISCLAIMER_POINT1_TITLE: usize = 37;
pub const SLOT_DISCLAIMER_POINT1_DETAIL: usize = 38;
pub const SLOT_DISCLAIMER_POINT2_TITLE: usize = 39;
pub const SLOT_DISCLAIMER_POINT2_DETAIL: usize = 40;
pub const SLOT_DISCLAIMER_POINT3_TITLE: usize = 41;
pub const SLOT_DISCLAIMER_POINT3_DETAIL: usize = 42;
pub const SLOT_DISCLAIMER_AGREE: usize = 43;
pub const SLOT_DISCLAIMER_QUIT: usize = 44;
pub const SLOT_DISCLAIMER_REVIEW_TITLE: usize = 45;
pub const SLOT_DISCLAIMER_REVIEW_CLOSE: usize = 46;
pub const SLOT_ROW1_ACTION: usize = 47;
pub const SLOT_ROW1_STATUS: usize = 48;
pub const SLOT_ROW2_STATUS: usize = 49;
pub const SLOT_ROW3_STATUS: usize = 50;
pub const SLOT_ROW3_SUB_READY: usize = 51;
pub const SLOT_ROW3_SUB_NOT_ACTIVE: usize = 52;
pub const SLOT_ROW3_ACTION_RESTART: usize = 53;
pub const SLOT_ROW3_SUB_VERSION_MISMATCH: usize = 54;
pub const SLOT_ROW3_ACTION_REINSTALL: usize = 55;
pub const SLOT_ROW3_SUB_MISSING: usize = 56;
pub const SLOT_ROW3_ACTION_INSTALL: usize = 57;
pub const SLOT_ROW3_SUB_BUSY: usize = 58;
pub const SLOT_TRAY_TIP_FULL: usize = 59;
pub const SLOT_TRAY_TIP_PARTIAL: usize = 60;
pub const SLOT_TRAY_TIP_IDLE: usize = 61;
pub const SLOT_FOOTER_STATUS: usize = 62;
pub const SLOT_FOOTER_AGREE: usize = 63;
pub const SLOT_FOOTER_SETUP: usize = 64;
pub const SLOT_FOOTER_RUNNING: usize = 65;
pub const SLOT_FOOTER_MIRROR_ONLY: usize = 66;
pub const SLOT_FOOTER_HID_ONLY: usize = 67;
pub const SLOT_FOOTER_PAUSED: usize = 68;
pub const SLOT_FOOTER_DISCLAIMER: usize = 69;
pub const SLOT_COPY_LOGS: usize = 70;
pub const SLOT_TOAST_COPIED: usize = 71;
pub const SLOT_TOAST_LOGS_EMPTY: usize = 72;
pub const SLOT_TOAST_NO_LOGS: usize = 73;
pub const SLOT_TOAST_TEXT: usize = 74;
pub const SLOT_MENU_UPDATE_VER: usize = 75;
pub const SLOT_MENU_TOGGLE_DISABLED: usize = 76;
pub const SLOT_MENU_TOGGLE_PAUSE: usize = 77;
pub const SLOT_MENU_TOGGLE_ENABLE: usize = 78;
pub const SLOT_MENU_CHECK_UPDATE: usize = 79;
pub const SLOT_MENU_REFRESH: usize = 80;
pub const SLOT_MENU_DISCLAIMER: usize = 81;
pub const SLOT_MENU_AUTO_UPDATE: usize = 82;
pub const SLOT_MENU_TEST_PANEL_OPEN: usize = 83;
pub const SLOT_MENU_TEST_PANEL_CLOSE: usize = 84;
pub const SLOT_MENU_COPY_LOGS: usize = 85;
pub const SLOT_MENU_OPEN_LOG_FILE: usize = 86;
pub const SLOT_MENU_UNINSTALL: usize = 87;
pub const SLOT_MENU_RESTART: usize = 88;
// Slot 89 is `SLOT_MENU_EXIT` (not SLOT_MENU_QUIT): that name is already slot 17.
pub const SLOT_MENU_EXIT: usize = 89;
pub const SLOT_MENU_LANG: usize = 90;
pub const SLOT_DLG_UNINSTALL_TITLE: usize = 91;
pub const SLOT_DLG_UNINSTALL_BODY: usize = 92;
pub const SLOT_DLG_CONFIRM: usize = 93;
pub const SLOT_DLG_CANCEL: usize = 94;
pub const SLOT_ROW2_ACTION_GRANT: usize = 95;

// ---- wb_set_flags(u32) bit layout (WP-0 contract, see wp0-contracts.md) ----
// Non-ABI struct fields (view/tray_state/driver_busy/...) travel through this
// bitmask so `WbState` stays 15 x i32 (sizeof = 60).
pub const FLAG_VHID_SWALLOW: u32 = 1 << 0; // ready && vhid_on (hooks hot path reads atomic)
pub const FLAG_MIRROR_ON: u32 = 1 << 1;
pub const FLAG_DISCLAIMER_VISIBLE: u32 = 1 << 2;
pub const FLAG_PANEL_DISMISS_CLICK: u32 = 1 << 3; // panelDismissByClickAllowed
pub const FLAG_DRIVER_BUSY: u32 = 1 << 4;
pub const FLAG_TESTER_ALIVE: u32 = 1 << 5;
pub const FLAG_TRAY_SHIFT: u32 = 6; // bits 6..7: tray_state 0/1/2
pub const FLAG_TRAY_MASK: u32 = 0x3 << 6;
pub const FLAG_VIEW_SHIFT: u32 = 8; // bits 8..9: view 0/1/2
pub const FLAG_VIEW_MASK: u32 = 0x3 << 8;
pub const VIEW_DISCLAIMER: u32 = 0;
pub const VIEW_GATE: u32 = 1;
pub const VIEW_DASHBOARD: u32 = 2;

// ---- wb_set_menu_flags(u32) bit layout (WP-0 contract) ----
pub const MENU_FLAG_TOGGLE_ALL_ENABLED: u32 = 1 << 0;
pub const MENU_FLAG_TOGGLE_ALL_CHECKED: u32 = 1 << 1;
pub const MENU_FLAG_CHECK_UPDATE_ENABLED: u32 = 1 << 2;
pub const MENU_FLAG_HAS_UPDATE: u32 = 1 << 3;
pub const MENU_FLAG_DISCLAIMER_DISABLED: u32 = 1 << 4;
pub const MENU_FLAG_UNINSTALL_ENABLED: u32 = 1 << 5;
pub const MENU_FLAG_AUTO_UPDATE_CHECKED: u32 = 1 << 6;
pub const MENU_FLAG_TOOLS_BUSY: u32 = 1 << 7;

/// State snapshot pushed from Rattle (C ABI, `#[repr(C)]`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WbState {
    pub ready: i32,
    pub capture_ok: i32,
    pub hooks_ok: i32,
    pub vhid_ok: i32,
    pub mirror_on: i32,
    pub vhid_on: i32,
    pub protected_windows: i32,
    pub mirror_windows: i32,
    pub vhid_relay_count: i32,
    pub captured_frames: i32,
    pub wda_blocked: i32,
    pub unicode_passthrough: i32,
    pub running_test: i32,
    pub lang: i32,         // 0 = zh, 1 = en
    pub lang_setting: i32, // 0 = auto, 1 = zh, 2 = en
}

impl Default for WbState {
    fn default() -> Self {
        WbState {
            ready: 0,
            capture_ok: 0,
            hooks_ok: 0,
            vhid_ok: 0,
            mirror_on: 1,
            vhid_on: 1,
            protected_windows: 0,
            mirror_windows: 0,
            vhid_relay_count: 0,
            captured_frames: 0,
            wda_blocked: 0,
            unicode_passthrough: 0,
            running_test: 0,
            lang: 0,
            lang_setting: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct WbEvent {
    pub kind: i32,
    pub a: i32,
    pub b: i32,
}

/// Counters snapshot for `wb_get_counters(out: *mut WbCounters)` (WP-0 contract).
/// All i32 to match the existing `repr(C)` all-i32 ABI precedent.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct WbCounters {
    pub vhid_relay: i32,
    pub vhid_mouse_move: i32,
    pub unicode_passthrough: i32,
    pub physical_fast_path: i32,
    pub cross_proc_wda_blocked: i32,
}

pub struct Shared {
    pub state: WbState,
    pub texts: Vec<String>,
    pub events: VecDeque<WbEvent>,
    pub panel_visible: bool,
    pub exiting: bool,
    pub flags: u32,
    pub menu_flags: u32,
    pub update_ver: String,
}

impl Shared {
    fn new() -> Self {
        Shared {
            state: WbState::default(),
            texts: vec![String::new(); NUM_SLOTS],
            events: VecDeque::new(),
            panel_visible: false,
            exiting: false,
            flags: 0,
            menu_flags: 0,
            update_ver: String::new(),
        }
    }

    pub fn text(&self, slot: usize) -> &str {
        self.texts.get(slot).map(|s| s.as_str()).unwrap_or("")
    }
}

type BridgePair = (Mutex<Shared>, Condvar);

pub fn bridge() -> &'static BridgePair {
    static BRIDGE: OnceLock<BridgePair> = OnceLock::new();
    BRIDGE.get_or_init(|| (Mutex::new(Shared::new()), Condvar::new()))
}

pub fn push_event(kind: i32, a: i32, b: i32) {
    let (m, cv) = bridge();
    if let Ok(mut g) = m.lock() {
        g.events.push_back(WbEvent { kind, a, b });
        cv.notify_all();
    }
}

/// Blocking wait. `timeout_ms < 0` waits forever, `0` polls.
pub fn wait_event(timeout_ms: i32) -> Option<WbEvent> {
    let (m, cv) = bridge();
    let mut g = m.lock().ok()?;
    loop {
        if let Some(e) = g.events.pop_front() {
            return Some(e);
        }
        if g.exiting || timeout_ms == 0 {
            return None;
        }
        if timeout_ms < 0 {
            g = cv.wait(g).ok()?;
        } else {
            let (ng, _) = cv
                .wait_timeout(g, Duration::from_millis(timeout_ms as u64))
                .ok()?;
            g = ng;
        }
    }
}

pub fn set_exiting() {
    let (m, cv) = bridge();
    if let Ok(mut g) = m.lock() {
        g.exiting = true;
        cv.notify_all();
    }
}
