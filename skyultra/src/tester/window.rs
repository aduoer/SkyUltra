//! Main tester window: Win32 message loop, app state machine and all UI
//! interactions (toggle anti-capture, screenshot, mock controls, simulated
//! click, input field, log view, parent-process guard).

use std::time::{Duration, Instant};

use crate::capture::{self, Hooks};
use crate::classifier::{self, Rgb, Verdict};
use crate::ffi::{self, Hdc, Handle, Hwnd};
use crate::i18n::{TargetKey, S};
use crate::layout::{self, Hit};
use crate::logger::{self, FileLog, LogBuffer, Stats};
use crate::models::{
    self, ControlCounters, EventRecord, HookEvent, Marker, SynthOwner, SYNTH_OWNER_TTL_MS,
};
use crate::paint::{self, PaintState};
use crate::screenshot;
use crate::synth;

pub const MAIN_CLASS: &str = "SkyUltraTesterWindow";
const ZOOM_CLASS: &str = "SkyUltraTesterZoomWindow";
const EDIT_ID: usize = 1001;
const TIMER_PARENT: usize = 1;
const TIMER_PUMP: usize = 2;
const TIMER_SYNTH: usize = 3;
const WM_APP_SMOKE: u32 = ffi::WM_APP + 5;
const WM_SETFONT: u32 = 0x0030;
const GWLP_WNDPROC: i32 = -4;
const TEXT_COLOR: Rgb = (0.91, 0.925, 0.96);
const ERROR_RED: Rgb = (0.88, 0.33, 0.34);
const EDIT_BG: Rgb = (0.185, 0.205, 0.260);

#[repr(C)]
struct MinMaxInfo {
    pt_reserved: ffi::POINT,
    pt_max_size: ffi::POINT,
    pt_max_position: ffi::POINT,
    pt_min_track_size: ffi::POINT,
    pt_max_track_size: ffi::POINT,
}

pub struct AppState {
    pub hwnd: Hwnd,
    pub edit_hwnd: Hwnd,
    pub edit_old_proc: isize,
    pub edit_font: Handle,
    pub edit_brush: Handle,
    pub lang: S,
    pub capture_on: bool,
    pub logs: LogBuffer,
    pub stats: Stats,
    pub counters: ControlCounters,
    pub banner_title: String,
    pub banner_detail: String,
    pub banner_verdict: Option<Verdict>,
    pub status: String,
    pub markers: Vec<Marker>,
    pub pad_summary: String,
    pub recent_text: String,
    pub last_pointer: Option<EventRecord>,
    pub last_key: Option<EventRecord>,
    pub last_move_log: Option<Instant>,
    pub synth_owner: Option<SynthOwner>,
    pub synth_pending_xy: Option<(i32, i32)>,
    pub shot_in_progress: bool,
    pub shot: Option<(Handle, i32, i32)>,
    pub ignore_moves: bool,
    pub hide_up: bool,
    pub log_scroll: usize,
    pub unread: usize,
    pub sent_count: u64,
    pub last_input_text: String,
    pub edit_focused: bool,
    pub suppress_edit_change: bool,
    pub pipe_name: Option<String>,
    pub file_log: FileLog,
    pub parent_pid: u32,
    pub hooks: Option<Hooks>,
    pub preview_hwnd: Hwnd,
    pub smoke_mode: bool,
    pub smoke_started: bool,
    pub smoke_auto_close: bool,
    pub smoke_lines: Vec<String>,
    pub exit_code: i32,
}

pub struct WindowConfig {
    pub lang: S,
    pub parent_pid: u32,
    pub pipe_name: Option<String>,
    pub file_log: FileLog,
    /// `--smoke-test`: run the automated in-window checks then close.
    pub smoke_mode: bool,
}

pub struct RunOutcome {
    pub exit_code: i32,
    pub smoke_lines: Vec<String>,
}

static mut APP: *mut AppState = std::ptr::null_mut();

unsafe fn app() -> &'static mut AppState {
    &mut *APP
}

fn zeroed_system_time() -> ffi::SYSTEMTIME {
    unsafe { std::mem::zeroed() }
}

fn now_text() -> String {
    let mut st = zeroed_system_time();
    unsafe { ffi::GetLocalTime(&mut st) };
    models::format_time(
        st.wHour as u32,
        st.wMinute as u32,
        st.wSecond as u32,
        st.wMilliseconds as u32,
    )
}

impl AppState {
    fn new(cfg: &WindowConfig) -> AppState {
        let lang = S::new(cfg.lang.lang);
        AppState {
            hwnd: 0,
            edit_hwnd: 0,
            edit_old_proc: 0,
            edit_font: 0,
            edit_brush: 0,
            banner_title: lang.banner_initial_title(),
            banner_detail: lang.banner_initial_detail(),
            banner_verdict: None,
            status: lang.status_initial(),
            pad_summary: lang.pad_default_summary(),
            recent_text: lang.recent_none(),
            lang,
            capture_on: true,
            logs: LogBuffer::new(),
            stats: Stats::new(),
            counters: ControlCounters::default(),
            markers: Vec::new(),
            last_pointer: None,
            last_key: None,
            last_move_log: None,
            synth_owner: None,
            synth_pending_xy: None,
            shot_in_progress: false,
            shot: None,
            ignore_moves: false,
            hide_up: false,
            log_scroll: 0,
            unread: 0,
            sent_count: 0,
            last_input_text: String::new(),
            edit_focused: false,
            suppress_edit_change: false,
            pipe_name: cfg.pipe_name.clone(),
            file_log: cfg.file_log.clone(),
            parent_pid: cfg.parent_pid,
            hooks: None,
            preview_hwnd: 0,
            smoke_mode: cfg.smoke_mode,
            smoke_started: false,
            smoke_auto_close: true,
            smoke_lines: Vec::new(),
            exit_code: 0,
        }
    }

    fn invalidate(&self) {
        unsafe { ffi::InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn invalidate_preview(&self) {
        if self.preview_hwnd != 0 {
            unsafe { ffi::InvalidateRect(self.preview_hwnd, std::ptr::null(), 0) };
        }
    }

    fn paint_state(&self) -> PaintState<'_> {
        PaintState {
            lang: &self.lang,
            capture_on: self.capture_on,
            shot_in_progress: self.shot_in_progress,
            banner_title: &self.banner_title,
            banner_detail: &self.banner_detail,
            banner_verdict: self.banner_verdict,
            status: &self.status,
            stats: &self.stats,
            counters: self.counters,
            markers: &self.markers,
            pad_summary: &self.pad_summary,
            recent_text: &self.recent_text,
            ignore_moves: self.ignore_moves,
            hide_up: self.hide_up,
            log: &self.logs,
            log_scroll: self.log_scroll,
            unread: self.unread,
            shot: self.shot,
        }
    }

    /// Push one line into the visible log and append it to the log file.
    fn push_log(&mut self, text: String, color: Rgb) {
        let line = text.clone();
        self.logs.push(text, color);
        if let Err(e) = self.file_log.append_line(&line) {
            eprintln!("[tester] log file append failed: {}", e);
        }
    }

    fn push_syslog(&mut self, msg: &str) {
        let line = logger::format_syslog(&now_text(), msg);
        self.push_log(line, classifier::SYSLOG_GRAY);
    }

    fn edit_text(&self) -> String {
        if self.edit_hwnd == 0 {
            return String::new();
        }
        let len = unsafe { ffi::GetWindowTextLengthW(self.edit_hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = unsafe { ffi::GetWindowTextW(self.edit_hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 0 {
            return String::new();
        }
        ffi::from_wide(&buf[..n as usize])
    }

    fn set_edit_text(&mut self, text: &str) {
        if self.edit_hwnd == 0 {
            return;
        }
        self.suppress_edit_change = true;
        let wide = ffi::to_wide(text);
        unsafe { ffi::SetWindowTextW(self.edit_hwnd, wide.as_ptr()) };
        self.suppress_edit_change = false;
    }

    fn fresh_pointer(&self) -> Option<(&EventRecord, f64)> {
        let rec = self.last_pointer.as_ref()?;
        let age = rec.at.elapsed().as_secs_f64();
        if age < models::RECENT_POINTER_SECS {
            Some((rec, age))
        } else {
            None
        }
    }

    fn fresh_key(&self) -> Option<(&EventRecord, f64)> {
        let rec = self.last_key.as_ref()?;
        let age = rec.at.elapsed().as_secs_f64();
        if age < models::RECENT_KEY_SECS {
            Some((rec, age))
        } else {
            None
        }
    }

    fn trigger_ctx(&self, allow_keyboard: bool) -> models::TriggerCtx {
        models::recent_trigger_context(self.fresh_pointer(), self.fresh_key(), allow_keyboard)
    }
}

// ---------------------------------------------------------------------------
// Event processing
// ---------------------------------------------------------------------------

fn is_filtered(st: &AppState, ev: &HookEvent) -> bool {
    if st.ignore_moves && ev.is_mouse() && ev.wparam == models::WM_MOUSEMOVE {
        return true;
    }
    if st.hide_up && models::is_key_up_message(ev.wparam) {
        return true;
    }
    false
}

fn process_pending_events(st: &mut AppState) {
    let events = capture::drain_events();
    let mut changed = false;
    for ev in events {
        if is_filtered(st, &ev) {
            continue;
        }
        process_event(st, ev);
        changed = true;
    }
    if changed {
        st.invalidate();
    }
}

fn process_event(st: &mut AppState, ev: HookEvent) {
    let f41 = ev.injected_flags;
    let f87 = if f41 == 0 {
        capture::last_device(ev.kind)
    } else {
        0
    };
    let f42 = ev.extra;
    let f7 = ev.mouse_data;
    let f45 = classifier::synthetic_state_id(f41, f87);
    let primary = ev.is_primary();
    let now = Instant::now();
    if st.synth_owner.as_ref().map_or(false, |o| o.expired(now)) {
        st.synth_owner = None;
    }
    let owner = st.synth_owner.as_ref().and_then(|o| o.active(now));
    let cls = classifier::classify(f41, f87, f42, primary, owner);
    let event_name = ev.event_name();
    let time_text = now_text();

    let (win_point, screen_point, target_key, key_desc) = if ev.is_mouse() {
        let mut pt = ffi::POINT { x: ev.x, y: ev.y };
        unsafe { ffi::ScreenToClient(st.hwnd, &mut pt) };
        let key = layout::identify_target(pt.x, pt.y);
        ((pt.x, pt.y), (ev.x, ev.y), key, String::new())
    } else {
        let key = if st.edit_focused {
            TargetKey::InputField
        } else {
            TargetKey::MainWindow
        };
        ((0, 0), (0, 0), key, models::key_desc(ev.vk, ev.scan))
    };
    let target_name = st.lang.target_name(target_key);

    let rec = EventRecord {
        time_text,
        verdict: cls.verdict,
        event_name: event_name.clone(),
        target_name,
        win_point,
        screen_point,
        is_mouse: ev.is_mouse(),
        key_desc,
        source_label: cls.source_label.clone(),
        source_verdict: cls.source_verdict,
        f41,
        f87,
        f45,
        f42,
        f7,
        at: now,
    };
    let line = logger::format_event_line(&rec);
    st.push_log(line, cls.verdict.log_color());
    st.stats.record_event(cls.verdict);

    st.banner_title = format!("[{}] {}", cls.verdict.tag(), event_name);
    st.banner_detail = cls.source_label.clone();
    st.banner_verdict = Some(cls.verdict);

    if ev.is_mouse() {
        let (wx, wy) = win_point;
        if primary && layout::pad_grid_rect().contains(wx, wy) {
            st.counters.hits += 1;
            let rel = layout::pad_rel(wx, wy);
            models::push_marker(
                &mut st.markers,
                Marker {
                    rel_x: rel.0,
                    rel_y: rel.1,
                    color: cls.verdict.dot_color(),
                    index: st.counters.hits as usize,
                },
            );
            let dev = classifier::format_device_id(f87);
            let src = cls.source_label.clone();
            st.pad_summary = st.lang.pad_hit_summary(
                &event_name,
                rel.0,
                rel.1,
                cls.verdict.tag(),
                &src,
                f41,
                &dev,
            );
        }
        match layout::hit_target_key(layout::hit_test(wx, wy)) {
            TargetKey::ButtonA => st.counters.test_a += 1,
            TargetKey::ButtonB => st.counters.test_b += 1,
            TargetKey::ButtonC => st.counters.test_c += 1,
            _ => {}
        }
    }

    let is_move = ev.is_mouse() && ev.wparam == models::WM_MOUSEMOVE;
    if ev.is_mouse() && !is_move {
        st.last_pointer = Some(rec.clone());
    }
    if !ev.is_mouse() && models::is_key_down_message(ev.wparam) && !models::is_modifier_vk(ev.vk) {
        st.last_key = Some(rec.clone());
    }
    let _ = is_move;
    if st.log_scroll > 0 {
        st.unread += 1;
    }
}

// ---------------------------------------------------------------------------
// UI actions
// ---------------------------------------------------------------------------

fn on_control_trigger(st: &mut AppState, kind: usize) {
    process_pending_events(st);
    let ctx = st.trigger_ctx(true);
    let name = st.lang.mock_button_name(kind);
    match kind {
        0 => st.counters.test_a += 1,
        1 => st.counters.test_b += 1,
        2 => st.counters.test_c += 1,
        _ => {}
    }
    let line = st.lang.log_control_trigger(&now_text(), &name, &ctx.summary);
    let color = if ctx.is_ax_suspected {
        classifier::SYSLOG_GRAY
    } else {
        ctx.verdict.log_color()
    };
    st.push_log(line, color);
    st.status = st.lang.status_control_trigger(&name, &ctx.summary);
    if ctx.is_ax_suspected {
        st.banner_title = st.lang.banner_ax_control_title(&name);
        st.banner_detail = st.lang.banner_ax_control_detail();
        st.banner_verdict = None;
        st.stats.record_ax_action();
    } else {
        st.banner_title = format!("[{}] {}", ctx.verdict.tag(), name);
        st.banner_detail = ctx.summary.clone();
        st.banner_verdict = Some(ctx.verdict);
    }
    st.invalidate();
}

fn reset_targets(st: &mut AppState) {
    st.counters = ControlCounters::default();
    st.markers.clear();
    st.pad_summary = st.lang.pad_default_summary();
    let msg = st.lang.syslog_reset_targets();
    st.push_syslog(&msg);
    st.invalidate();
}

fn on_input_change(st: &mut AppState) {
    if st.suppress_edit_change {
        return;
    }
    process_pending_events(st);
    let text = st.edit_text();
    if text == st.last_input_text {
        return;
    }
    let new_chars = text.chars().count();
    let old_chars = st.last_input_text.chars().count();
    let delta_sign = if new_chars >= old_chars { "+" } else { "-" };
    let time = now_text();
    let (method, ax) = if let Some((rec, _age)) = st.fresh_key() {
        (st.lang.method_keyboard(&rec.source_label), false)
    } else if let Some((rec, _age)) = st.fresh_pointer() {
        (st.lang.method_mouse_paste(&rec.source_label), false)
    } else {
        (st.lang.method_ax_write(), true)
    };
    let line = st.lang.log_input_change(&time, &text, delta_sign, &method);
    st.push_log(line, TEXT_COLOR);
    if ax {
        st.banner_title = st.lang.banner_ax_text_title(&text);
        st.banner_detail = st.lang.banner_ax_text_detail();
        st.banner_verdict = None;
        st.stats.record_ax_action();
    }
    st.last_input_text = text;
    st.invalidate();
}

fn clear_input(st: &mut AppState) {
    process_pending_events(st);
    st.set_edit_text("");
    st.last_input_text.clear();
    st.status = st.lang.status_clear_input();
    st.invalidate();
}

fn do_send_message(st: &mut AppState) {
    process_pending_events(st);
    let text = st.edit_text().trim().to_string();
    if text.is_empty() {
        return;
    }
    st.sent_count += 1;
    let count = st.sent_count;
    st.recent_text = st.lang.recent_sent(count, &text);
    let ctx = st.trigger_ctx(false);
    let time = now_text();
    let line = st
        .lang
        .log_send_message(&time, count, &text, &ctx.summary);
    let color = if ctx.is_ax_suspected {
        classifier::SYSLOG_GRAY
    } else {
        ctx.verdict.log_color()
    };
    st.push_log(line, color);
    st.status = st.lang.status_send_message(count, &text);
    let send_name = st.lang.send_button();
    if ctx.is_ax_suspected {
        st.banner_title = st.lang.banner_ax_control_title(&send_name);
        st.banner_detail = st.lang.banner_ax_control_detail();
        st.banner_verdict = None;
        st.stats.record_ax_action();
    } else {
        st.banner_title = format!("[{}] {}", ctx.verdict.tag(), send_name);
        st.banner_detail = ctx.summary.clone();
        st.banner_verdict = Some(ctx.verdict);
    }
    st.set_edit_text("");
    st.last_input_text.clear();
    st.invalidate();
}

fn clear_own_logs(st: &mut AppState) {
    st.logs.clear();
    if let Err(e) = st.file_log.reset() {
        eprintln!("[tester] log file reset failed: {}", e);
    }
    st.banner_title = st.lang.banner_cleared_title();
    st.banner_detail = st.lang.banner_cleared_detail();
    st.banner_verdict = None;
    st.pad_summary = st.lang.pad_cleared_summary();
    st.log_scroll = 0;
    st.unread = 0;
    st.status = st.lang.status_cleared();
    st.invalidate();
}

fn toggle_capture(st: &mut AppState) {
    st.capture_on = !st.capture_on;
    let affinity = if st.capture_on {
        ffi::WDA_EXCLUDEFROMCAPTURE
    } else {
        ffi::WDA_NONE
    };
    unsafe { ffi::SetWindowDisplayAffinity(st.hwnd, affinity) };
    let title = st.lang.window_title(st.capture_on);
    let wide = ffi::to_wide(&title);
    unsafe { ffi::SetWindowTextW(st.hwnd, wide.as_ptr()) };
    let msg = st.lang.toggle_syslog(st.capture_on);
    st.push_syslog(&msg);
    let status = st.lang.toggle_status(st.capture_on);
    st.status = status;
    st.invalidate();
}

fn schedule_synth(st: &mut AppState) {
    let (cx, cy) = layout::pad_grid_rect().center();
    let mut pt = ffi::POINT { x: cx, y: cy };
    unsafe { ffi::ClientToScreen(st.hwnd, &mut pt) };
    st.synth_pending_xy = Some((pt.x, pt.y));
    st.status = st.lang.status_synth_scheduled();
    let msg = st.lang.syslog_synth_prepare(pt.x, pt.y);
    st.push_syslog(&msg);
    unsafe { ffi::SetTimer(st.hwnd, TIMER_SYNTH, synth::SYNTH_DELAY_MS, 0) };
    st.invalidate();
}

fn fire_synth(st: &mut AppState) {
    unsafe { ffi::KillTimer(st.hwnd, TIMER_SYNTH) };
    if let Some((x, y)) = st.synth_pending_xy.take() {
        synth::start_synth(st.hwnd, x, y, st.pipe_name.clone());
    }
}

fn start_screenshot(st: &mut AppState) {
    if st.shot_in_progress {
        return;
    }
    st.shot_in_progress = true;
    let mut rect = ffi::RECT::default();
    unsafe { ffi::GetWindowRect(st.hwnd, &mut rect) };
    let rect_str = screenshot::format_rect(&rect);
    let status = st.lang.status_capturing(&rect_str);
    let sharing = st.lang.sharing_desc(st.capture_on);
    let msg = st.lang.syslog_capture_start(&sharing, &rect_str);
    st.status = status;
    st.push_syslog(&msg);
    screenshot::start_shot(st.hwnd, st.pipe_name.clone());
    st.invalidate();
}

fn on_shot_results(st: &mut AppState) {
    st.shot_in_progress = false;
    let results = screenshot::take_results();
    for r in results {
        if let Some(ref bmp) = r.bitmap {
            if let Some((old, _, _)) = st.shot.take() {
                unsafe { ffi::DeleteObject(old) };
            }
            st.shot = Some((bmp.hbitmap, bmp.width, bmp.height));
            let hint = if r.via_skyultra {
                st.lang.hint_mirror(r.hint_mirror())
            } else {
                st.lang.hint_unknown()
            };
            st.status = st.lang.status_capture_done(&hint);
            let msg =
                st.lang
                    .syslog_capture_done(r.width() as u32, r.height() as u32, r.via_skyultra, &hint);
            st.push_syslog(&msg);
        } else {
            st.status = st.lang.status_capture_failed();
            let msg = st.lang.syslog_capture_failed();
            st.push_syslog(&msg);
            if let Some(e) = r.error {
                st.push_log(format!("  {}", e), classifier::SYSLOG_GRAY);
            }
        }
    }
    st.invalidate();
    st.invalidate_preview();
}

fn on_synth_results(st: &mut AppState) {
    let results = synth::take_results();
    for r in results {
        if let Some(err) = r.error {
            st.push_log(format!("  {}", err), ERROR_RED);
        }
        let expires_at = Instant::now() + Duration::from_millis(SYNTH_OWNER_TTL_MS);
        if r.via_pipe {
            let mode = r.mode.clone().unwrap_or_default();
            let label = r
                .owner_name
                .clone()
                .unwrap_or_else(|| models::synth_owner_from_mode(&mode));
            st.synth_owner = Some(SynthOwner {
                label,
                pid: r.owner_pid,
                expires_at,
            });
            let msg = st.lang.syslog_synth_pipe(&mode);
            st.push_syslog(&msg);
        } else {
            st.synth_owner = Some(SynthOwner {
                label: "SkyUltraTester(本地模拟)".to_string(),
                pid: Some(unsafe { ffi::GetCurrentProcessId() } as i64),
                expires_at,
            });
            let msg = st.lang.syslog_synth_local();
            st.push_syslog(&msg);
        }
    }
    st.invalidate();
}

fn open_preview(st: &mut AppState) {
    let title = st.lang.preview_zoom_title();
    if st.preview_hwnd != 0 && unsafe { ffi::IsWindow(st.preview_hwnd) } != 0 {
        unsafe { ffi::ShowWindow(st.preview_hwnd, ffi::SW_SHOWNOACTIVATE) };
        st.invalidate_preview();
        return;
    }
    let mut rect = ffi::RECT::default();
    unsafe { ffi::GetWindowRect(st.hwnd, &mut rect) };
    let class = ffi::to_wide(ZOOM_CLASS);
    let wide_title = ffi::to_wide(&title);
    let hinst = unsafe { ffi::GetModuleHandleW(std::ptr::null()) };
    let style = ffi::WS_OVERLAPPED | ffi::WS_CAPTION | ffi::WS_SYSMENU | ffi::WS_THICKFRAME;
    let hwnd = unsafe {
        ffi::CreateWindowExW(
            0,
            class.as_ptr(),
            wide_title.as_ptr(),
            style,
            rect.left + 40,
            rect.top + 40,
            760,
            600,
            0,
            0,
            hinst,
            std::ptr::null(),
        )
    };
    if hwnd == 0 {
        return;
    }
    st.preview_hwnd = hwnd;
    unsafe {
        ffi::ShowWindow(hwnd, ffi::SW_SHOWNOACTIVATE);
        ffi::UpdateWindow(hwnd);
    }
}

fn kill_edit_focus(st: &mut AppState) {
    if st.edit_focused {
        unsafe { ffi::SetFocus(st.hwnd) };
    }
}

fn on_click(st: &mut AppState, x: i32, y: i32) {
    match layout::hit_test(x, y) {
        Hit::ToggleCapture => toggle_capture(st),
        Hit::Screenshot => start_screenshot(st),
        Hit::SimulateClick => schedule_synth(st),
        Hit::Preview => open_preview(st),
        Hit::Mock(kind) => on_control_trigger(st, kind),
        Hit::Reset => reset_targets(st),
        Hit::IgnoreMoves => {
            st.ignore_moves = !st.ignore_moves;
            st.invalidate();
        }
        Hit::HideUp => {
            st.hide_up = !st.hide_up;
            st.invalidate();
        }
        Hit::CopyLogs => {
            let text = st.logs.joined_text();
            match ffi::set_clipboard_text(&text) {
                Ok(()) => st.status = st.lang.status_copied(),
                Err(e) => st.status = e,
            }
            st.invalidate();
        }
        Hit::ClearLogs => clear_own_logs(st),
        Hit::SendInput => do_send_message(st),
        Hit::ClearInput => clear_input(st),
        Hit::Pad(_, _) | Hit::Log | Hit::None => {
            kill_edit_focus(st);
            st.invalidate();
        }
    }
}

fn on_wheel(st: &mut AppState, wparam: usize) {
    let delta = ((wparam >> 16) & 0xffff) as i16;
    let steps = -(delta as i32 / 120) * 3;
    let visible = paint::log_view_lines();
    let max = st.logs.max_scroll(visible) as i32;
    let next = (st.log_scroll as i32 + steps).clamp(0, max);
    st.log_scroll = next as usize;
    if st.log_scroll == 0 {
        st.unread = 0;
    }
    st.invalidate();
}

// ---------------------------------------------------------------------------
// Smoke test (in-window self check, auto-closes)
// ---------------------------------------------------------------------------

fn smoke_check(lines: &mut Vec<String>, name: &str, ok: bool, detail: String) -> bool {
    lines.push(format!("CHECK {}={} {}", name, if ok { "PASS" } else { "FAIL" }, detail));
    ok
}

fn read_title(hwnd: Hwnd) -> String {
    let mut buf = vec![0u16; 256];
    let n = unsafe { ffi::GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    ffi::from_wide(&buf[..n.max(0) as usize])
}

fn display_affinity(hwnd: Hwnd) -> u32 {
    let mut aff: u32 = 0;
    unsafe { ffi::GetWindowDisplayAffinity(hwnd, &mut aff) };
    aff
}

fn run_smoke_checks(st: &mut AppState) {
    let mut all_ok = true;
    let mut lines = std::mem::take(&mut st.smoke_lines);

    let aff = display_affinity(st.hwnd);
    all_ok &= smoke_check(&mut lines, "affinity_initial", aff == ffi::WDA_EXCLUDEFROMCAPTURE, format!("0x{:x}", aff));
    let title = read_title(st.hwnd);
    let expect_title = st.lang.window_title(true);
    let title_ok = title == expect_title;
    all_ok &= smoke_check(&mut lines, "title_initial", title_ok, title);
    let visible = unsafe { ffi::IsWindowVisible(st.hwnd) } != 0;
    all_ok &= smoke_check(&mut lines, "window_visible", visible, String::new());
    let edit_ok = st.edit_hwnd != 0 && unsafe { ffi::IsWindow(st.edit_hwnd) } != 0;
    all_ok &= smoke_check(&mut lines, "edit_control", edit_ok, String::new());
    let log_count = st.logs.len();
    all_ok &= smoke_check(&mut lines, "log_lines", log_count > 0, format!("{}", log_count));
    let file_path_text = st.file_log.path.display().to_string();
    let file_ok = std::fs::metadata(&st.file_log.path).map(|m| m.len() > 0).unwrap_or(false);
    all_ok &= smoke_check(&mut lines, "log_file", file_ok, file_path_text);

    toggle_capture(st);
    let aff_off = display_affinity(st.hwnd);
    all_ok &= smoke_check(&mut lines, "affinity_off", aff_off == ffi::WDA_NONE, format!("0x{:x}", aff_off));
    let title_off = read_title(st.hwnd);
    let expect_off = st.lang.window_title(false);
    let off_ok = title_off == expect_off;
    all_ok &= smoke_check(&mut lines, "title_off", off_ok, title_off);

    toggle_capture(st);
    let aff_on = display_affinity(st.hwnd);
    all_ok &= smoke_check(&mut lines, "affinity_on_again", aff_on == ffi::WDA_EXCLUDEFROMCAPTURE, format!("0x{:x}", aff_on));
    let title_on = read_title(st.hwnd);
    let expect_on = st.lang.window_title(true);
    let on_ok = title_on == expect_on;
    all_ok &= smoke_check(&mut lines, "title_on_again", on_ok, title_on);

    st.smoke_lines = lines;
    st.exit_code = if all_ok { 0 } else { 1 };
}

// ---------------------------------------------------------------------------
// Window creation helpers
// ---------------------------------------------------------------------------

fn register_class(class_name: &str, proc_: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize) -> Result<(), String> {
    let class = ffi::to_wide(class_name);
    let hinst = unsafe { ffi::GetModuleHandleW(std::ptr::null()) };
    let wc = ffi::WNDCLASSEXW {
        cbSize: std::mem::size_of::<ffi::WNDCLASSEXW>() as u32,
        style: ffi::CS_HREDRAW | ffi::CS_VREDRAW,
        lpfnWndProc: proc_ as usize,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: 0,
        hCursor: unsafe { ffi::LoadCursorW(0, ffi::IDC_ARROW as *const u16) },
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: 0,
    };
    let atom = unsafe { ffi::RegisterClassExW(&wc) };
    if atom == 0 {
        return Err(format!("RegisterClassExW({}) failed: {}", class_name, unsafe {
            ffi::GetLastError()
        }));
    }
    Ok(())
}

fn create_edit_child(hwnd: Hwnd, st: &mut AppState) {
    let er = layout::edit_rect();
    let class = ffi::to_wide("EDIT");
    let empty = ffi::to_wide("");
    let hinst = unsafe { ffi::GetModuleHandleW(std::ptr::null()) };
    let hwnd_edit = unsafe {
        ffi::CreateWindowExW(
            ffi::WS_EX_CLIENTEDGE,
            class.as_ptr(),
            empty.as_ptr(),
            ffi::WS_CHILD | ffi::WS_VISIBLE | ffi::ES_AUTOHSCROLL | ffi::ES_NOHIDESEL,
            er.left,
            er.top,
            er.width(),
            er.height(),
            hwnd,
            EDIT_ID as Handle,
            hinst,
            std::ptr::null(),
        )
    };
    if hwnd_edit == 0 {
        st.push_syslog("EDIT control creation failed");
        return;
    }
    st.edit_hwnd = hwnd_edit;
    let face = ffi::to_wide("Microsoft YaHei UI");
    let font = unsafe { ffi::CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) };
    if font != 0 {
        st.edit_font = font;
        unsafe { ffi::SendMessageW(hwnd_edit, WM_SETFONT as u32, font as usize, 1) };
    }
    let placeholder = ffi::to_wide(&st.lang.input_placeholder());
    unsafe {
        ffi::SendMessageW(hwnd_edit, ffi::EM_SETCUEBANNER, 1, placeholder.as_ptr() as isize);
    }
    st.edit_brush = unsafe { ffi::CreateSolidBrush(ffi::rgb_color(EDIT_BG)) };
    let old = unsafe { ffi::SetWindowLongPtrW(hwnd_edit, GWLP_WNDPROC, edit_subclass_proc as usize as isize) };
    st.edit_old_proc = old;
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let old = app().edit_old_proc;
    ffi::CallWindowProcW(old, hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn zoom_wndproc(
    hwnd: Hwnd,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        ffi::WM_PAINT => {
            if !APP.is_null() {
            let st = &*APP;
                let bmp = st
                    .shot
                    .map(|(hbitmap, width, height)| ffi::LoadedBitmap { hbitmap, width, height });
                paint::paint_zoom(hwnd, bmp.as_ref());
                0
            } else {
                ffi::DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        ffi::WM_CLOSE => {
            ffi::DestroyWindow(hwnd);
            0
        }
        ffi::WM_DESTROY => {
            let st = app();
            if st.preview_hwnd == hwnd {
                st.preview_hwnd = 0;
            }
            0
        }
        _ => ffi::DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wndproc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        ffi::WM_CREATE => {
            let st = app();
            st.hwnd = hwnd;
            create_edit_child(hwnd, st);
            ffi::SetWindowDisplayAffinity(hwnd, ffi::WDA_EXCLUDEFROMCAPTURE);
            let title = ffi::to_wide(&st.lang.window_title(true));
            ffi::SetWindowTextW(hwnd, title.as_ptr());
            capture::set_wake_window(hwnd);
            let pid = ffi::GetCurrentProcessId();
            let started = st.lang.syslog_started(pid);
            st.push_syslog(&started);
            let usage = st.lang.syslog_usage();
            st.push_syslog(&usage);
            match capture::start_hooks() {
                Ok(h) => st.hooks = Some(h),
                Err(e) => st.push_syslog(&e),
            }
            if let Err(e) = capture::register_raw_input(hwnd) {
                st.push_syslog(&e);
            }
            if st.parent_pid > 0 {
                ffi::SetTimer(hwnd, TIMER_PARENT, 1000, 0);
            }
            ffi::SetTimer(hwnd, TIMER_PUMP, 20, 0);
            st.invalidate();
            0
        }
        ffi::WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam as *mut MinMaxInfo);
            let style = ffi::WS_OVERLAPPED
                | ffi::WS_CAPTION
                | ffi::WS_SYSMENU
                | ffi::WS_MINIMIZEBOX
                | ffi::WS_THICKFRAME;
            let mut rc = ffi::RECT::new(0, 0, layout::MIN_CLIENT_W, layout::MIN_CLIENT_H);
            ffi::AdjustWindowRectEx(&mut rc, style, 0, 0);
            mmi.pt_min_track_size = ffi::POINT {
                x: rc.width(),
                y: rc.height(),
            };
            0
        }
        ffi::WM_SIZE => {
            let st = app();
            if st.edit_hwnd != 0 {
                let er = layout::edit_rect();
                ffi::MoveWindow(st.edit_hwnd, er.left, er.top, er.width(), er.height(), 1);
            }
            st.invalidate();
            0
        }
        ffi::WM_ERASEBKGND => 1,
        ffi::WM_PAINT => {
            if !APP.is_null() {
            let st = &*APP;
                let req = st.paint_state();
                paint::paint_main(hwnd, &req);
                if st.smoke_mode && !st.smoke_started {
                    let st = app();
                    st.smoke_started = true;
                    ffi::PostMessageW(hwnd, WM_APP_SMOKE, 0, 0);
                }
                0
            } else {
                ffi::DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        ffi::WM_CTLCOLOREDIT => {
            let hdc = wparam as Hdc;
            ffi::SetTextColor(hdc, ffi::rgb_color(TEXT_COLOR));
            ffi::SetBkColor(hdc, ffi::rgb_color(EDIT_BG));
            ffi::SetBkMode(hdc, ffi::OPAQUE);
            app().edit_brush
        }
        ffi::WM_COMMAND => {
            let id = wparam & 0xffff;
            let code = (wparam >> 16) & 0xffff;
            if id == EDIT_ID {
                let st = app();
                if code == ffi::EN_CHANGE as usize {
                    on_input_change(st);
                } else if code == ffi::EN_SETFOCUS as usize {
                    st.edit_focused = true;
                    process_pending_events(st);
                    let ctx = st.trigger_ctx(true);
                    let name = st.lang.input_label();
                    let line = st.lang.log_focus_input(&now_text(), &ctx.summary);
                    let color = if ctx.is_ax_suspected {
                        classifier::SYSLOG_GRAY
                    } else {
                        ctx.verdict.log_color()
                    };
                    st.push_log(line, color);
                    st.status = st.lang.status_control_trigger(&name, &ctx.summary);
                    st.invalidate();
                } else if code == ffi::EN_KILLFOCUS as usize {
                    st.edit_focused = false;
                }
            }
            0
        }
        ffi::WM_LBUTTONDOWN | ffi::WM_LBUTTONDBLCLK => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let st = app();
            on_click(st, x, y);
            0
        }
        ffi::WM_MOUSEWHEEL => {
            let st = app();
            on_wheel(st, wparam);
            0
        }
        ffi::WM_TIMER => {
            let st = app();
            match wparam {
                TIMER_PARENT => {
                    if st.parent_pid > 0 && !crate::guard::parent_alive(st.parent_pid) {
                        ffi::DestroyWindow(hwnd);
                    }
                }
                TIMER_PUMP => process_pending_events(st),
                TIMER_SYNTH => fire_synth(st),
                _ => {}
            }
            0
        }
        ffi::WM_INPUT => {
            capture::handle_raw_input(lparam);
            ffi::DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        ffi::WM_APP_HOOK => {
            process_pending_events(app());
            0
        }
        ffi::WM_APP_SHOT => {
            on_shot_results(app());
            0
        }
        ffi::WM_APP_SYNTH => {
            on_synth_results(app());
            0
        }
        WM_APP_SMOKE => {
            let st = app();
            run_smoke_checks(st);
            if st.smoke_auto_close {
                ffi::PostMessageW(hwnd, ffi::WM_CLOSE, 0, 0);
            }
            0
        }
        ffi::WM_CLOSE => {
            ffi::DestroyWindow(hwnd);
            0
        }
        ffi::WM_DESTROY => {
            let st = app();
            if let Some(mut h) = st.hooks.take() {
                h.stop();
            }
            ffi::KillTimer(hwnd, TIMER_PARENT);
            ffi::KillTimer(hwnd, TIMER_PUMP);
            ffi::KillTimer(hwnd, TIMER_SYNTH);
            if st.preview_hwnd != 0 {
                ffi::DestroyWindow(st.preview_hwnd);
                st.preview_hwnd = 0;
            }
            if let Some((bmp, _, _)) = st.shot.take() {
                ffi::DeleteObject(bmp);
            }
            if st.edit_brush != 0 {
                ffi::DeleteObject(st.edit_brush);
                st.edit_brush = 0;
            }
            if st.edit_font != 0 {
                ffi::DeleteObject(st.edit_font);
                st.edit_font = 0;
            }
            ffi::PostQuitMessage(st.exit_code);
            0
        }
        _ => ffi::DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run(cfg: WindowConfig) -> RunOutcome {
    let state = Box::new(AppState::new(&cfg));
    let ptr = Box::into_raw(state);
    unsafe {
        APP = ptr;
    }
    let style = ffi::WS_OVERLAPPED
        | ffi::WS_CAPTION
        | ffi::WS_SYSMENU
        | ffi::WS_MINIMIZEBOX
        | ffi::WS_THICKFRAME;

    let mut setup_err: Option<String> = None;
    if let Err(e) = register_class(MAIN_CLASS, wndproc) {
        setup_err = Some(e);
    }
    if setup_err.is_none() {
        if let Err(e) = register_class(ZOOM_CLASS, zoom_wndproc) {
            setup_err = Some(e);
        }
    }
    if let Some(e) = setup_err {
        eprintln!("[tester] {}", e);
        unsafe {
            let _ = Box::from_raw(APP);
            APP = std::ptr::null_mut();
        }
        return RunOutcome {
            exit_code: 2,
            smoke_lines: Vec::new(),
        };
    }

    let mut rc = ffi::RECT::new(0, 0, layout::CLIENT_W, layout::CLIENT_H);
    unsafe { ffi::AdjustWindowRectEx(&mut rc, style, 0, 0) };
    let sw = unsafe { ffi::GetSystemMetrics(0) };
    let sh = unsafe { ffi::GetSystemMetrics(1) };
    let x = ((sw - rc.width()) / 2).max(0);
    let y = ((sh - rc.height()) / 2).max(0);
    let class = ffi::to_wide(MAIN_CLASS);
    let title = ffi::to_wide(&cfg.lang.window_title(true));
    let hinst = unsafe { ffi::GetModuleHandleW(std::ptr::null()) };
    let hwnd = unsafe {
        ffi::CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            rc.width(),
            rc.height(),
            0,
            0,
            hinst,
            std::ptr::null(),
        )
    };
    if hwnd == 0 {
        let err = unsafe { ffi::GetLastError() };
        eprintln!("[tester] CreateWindowExW failed: {}", err);
        unsafe {
            let _ = Box::from_raw(APP);
            APP = std::ptr::null_mut();
        }
        return RunOutcome {
            exit_code: 3,
            smoke_lines: Vec::new(),
        };
    }
    unsafe {
        ffi::ShowWindow(hwnd, ffi::SW_SHOWNOACTIVATE);
        ffi::UpdateWindow(hwnd);
    }
    let mut msg: ffi::MSG = unsafe { std::mem::zeroed() };
    let mut quit_code = 0i32;
    loop {
        let r = unsafe { ffi::GetMessageW(&mut msg, 0, 0, 0) };
        if r <= 0 {
            if r == 0 {
                quit_code = msg.wParam as i32;
            }
            break;
        }
        unsafe {
            ffi::TranslateMessage(&msg);
            ffi::DispatchMessageW(&msg);
        }
    }
    let outcome = unsafe {
        let st = &mut *APP;
        let out = RunOutcome {
            exit_code: if quit_code != 0 { quit_code } else { st.exit_code },
            smoke_lines: st.smoke_lines.clone(),
        };
        let class_main = ffi::to_wide(MAIN_CLASS);
        let class_zoom = ffi::to_wide(ZOOM_CLASS);
        ffi::UnregisterClassW(class_main.as_ptr(), hinst);
        ffi::UnregisterClassW(class_zoom.as_ptr(), hinst);
        let _ = Box::from_raw(APP);
        APP = std::ptr::null_mut();
        out
    };
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_respects_toggles() {
        let cfg = WindowConfig {
            lang: S::new(crate::i18n::Lang::Zh),
            parent_pid: 0,
            pipe_name: None,
            file_log: FileLog::new(std::env::temp_dir().join("tester_window_test.log")),
            smoke_mode: false,
        };
        let mut st = AppState::new(&cfg);
        let mv = HookEvent {
            kind: crate::models::InputKind::Mouse,
            wparam: models::WM_MOUSEMOVE,
            injected_flags: 0,
            x: 0,
            y: 0,
            mouse_data: 0,
            vk: 0,
            scan: 0,
            time_ms: 0,
            extra: 0,
        };
        assert!(!is_filtered(&st, &mv));
        st.ignore_moves = true;
        assert!(is_filtered(&st, &mv));
        st.ignore_moves = false;
        let up = HookEvent {
            kind: crate::models::InputKind::Key,
            wparam: ffi::WM_KEYUP,
            injected_flags: 0,
            x: 0,
            y: 0,
            mouse_data: 0,
            vk: 0x41,
            scan: 0x1E,
            time_ms: 0,
            extra: 0,
        };
        assert!(!is_filtered(&st, &up));
        st.hide_up = true;
        assert!(is_filtered(&st, &up));
    }
}
