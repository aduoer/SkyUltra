//! Pure data models and formatting helpers for SkyUltraTester.
//!
//! Everything in this module is platform independent so it can be unit tested
//! with `rustc --test` without creating any window or touching the desktop.

use crate::classifier::{Rgb, Verdict};
use std::time::Instant;

/// Seconds within which a preceding pointer event is considered the trigger
/// of a control action / text change.
pub const RECENT_POINTER_SECS: f64 = 0.8;
/// Seconds within which a preceding key event is considered the trigger.
pub const RECENT_KEY_SECS: f64 = 0.8;
/// Seconds within which a preceding modifier change is considered the trigger
/// of a text change (IME commit / layout switch).
pub const RECENT_MODIFIER_SECS: f64 = 0.35;
/// Maximum number of click markers kept in the click pad.
pub const MARKER_CAP: usize = 24;
/// Lifetime of a `synth_click` ownership hint.
pub const SYNTH_OWNER_TTL_MS: u64 = 5_000;

/// Terminal-style display width: non-ASCII scalars count as 2 columns.
pub fn display_width(s: &str) -> usize {
    s.chars().map(|c| if (c as u32) > 0x7F { 2 } else { 1 }).sum()
}

/// Right-pad `s` with spaces to at least `width` display columns.
/// Never truncates: longer strings are returned unchanged.
pub fn pad_to(s: &str, width: usize) -> String {
    let w = display_width(s);
    if w >= width {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + (width - w));
    out.push_str(s);
    for _ in 0..(width - w) {
        out.push(' ');
    }
    out
}

/// Format a wall-clock time as `HH:mm:ss.SSS`.
pub fn format_time(hour: u32, minute: u32, second: u32, millis: u32) -> String {
    format!("{:02}:{:02}:{:02}.{:03}", hour, minute, second, millis)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Mouse,
    Key,
}

/// One raw event captured by the low-level hooks (or synthetic test vectors).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookEvent {
    pub kind: InputKind,
    /// Original window message (`WM_LBUTTONDOWN`, `WM_KEYDOWN`, ...).
    pub wparam: u32,
    /// `f41`: synthesized-input flags derived from the hook structure.
    pub injected_flags: u32,
    /// Screen coordinates for mouse events.
    pub x: i32,
    pub y: i32,
    /// Wheel delta (high word) or XButton id (high word) for mouse events.
    pub mouse_data: u32,
    pub vk: u32,
    pub scan: u32,
    pub time_ms: u32,
    pub extra: u64,
}

impl HookEvent {
    pub fn is_mouse(&self) -> bool {
        self.kind == InputKind::Mouse
    }

    pub fn is_primary(&self) -> bool {
        match self.kind {
            InputKind::Mouse => is_primary_mouse_message(self.wparam),
            InputKind::Key => is_key_down_message(self.wparam) && !is_modifier_vk(self.vk),
        }
    }

    pub fn is_modifier(&self) -> bool {
        self.kind == InputKind::Key && is_modifier_vk(self.vk)
    }

    /// Human readable event name shown in the log (macOS naming convention).
    pub fn event_name(&self) -> String {
        match self.kind {
            InputKind::Mouse => match self.wparam {
                WM_MOUSEMOVE => "MouseMove".to_string(),
                WM_LBUTTONDOWN => "LeftDown".to_string(),
                WM_LBUTTONUP => "LeftUp".to_string(),
                WM_RBUTTONDOWN => "RightDown".to_string(),
                WM_RBUTTONUP => "RightUp".to_string(),
                WM_MBUTTONDOWN => "MiddleDown".to_string(),
                WM_MBUTTONUP => "MiddleUp".to_string(),
                WM_XBUTTONDOWN => format!("XButtonDown({})", self.xbutton_id()),
                WM_XBUTTONUP => format!("XButtonUp({})", self.xbutton_id()),
                WM_MOUSEWHEEL => format!("Scroll(dy={:.1})", (self.wheel_delta() as f64) / 120.0),
                other => format!("MouseMsg(0x{:X})", other),
            },
            InputKind::Key => {
                let base = if is_key_down_message(self.wparam) { "KeyDown" } else { "KeyUp" };
                if is_modifier_vk(self.vk) {
                    format!("FlagsChanged({})", base)
                } else {
                    base.to_string()
                }
            }
        }
    }

    fn xbutton_id(&self) -> u32 {
        (self.mouse_data >> 16) & 0xFFFF
    }

    fn wheel_delta(&self) -> i32 {
        ((self.mouse_data >> 16) as i16) as i32
    }
}

pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_XBUTTONDOWN: u32 = 0x020B;
pub const WM_XBUTTONUP: u32 = 0x020C;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;

pub fn is_primary_mouse_message(wparam: u32) -> bool {
    matches!(
        wparam,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
    )
}

pub fn is_key_down_message(wparam: u32) -> bool {
    wparam == WM_KEYDOWN || wparam == WM_SYSKEYDOWN
}

pub fn is_key_up_message(wparam: u32) -> bool {
    wparam == WM_KEYUP || wparam == WM_SYSKEYUP
}

/// Virtual keys that represent modifier state.
pub fn is_modifier_vk(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x14 | 0x90 | 0x91 | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// Short familiar names for common virtual keys.
pub fn key_name(vk: u32) -> Option<&'static str> {
    Some(match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x10 => "Shift",
        0x11 => "Ctrl",
        0x12 => "Alt",
        0x13 => "Pause",
        0x14 => "CapsLock",
        0x1B => "Esc",
        0x20 => "Space",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5B => "LWin",
        0x5C => "RWin",
        0x90 => "NumLock",
        0x91 => "ScrollLock",
        0xA0 => "LShift",
        0xA1 => "RShift",
        0xA2 => "LCtrl",
        0xA3 => "RCtrl",
        0xA4 => "LAlt",
        0xA5 => "RAlt",
        _ => return None,
    })
}

/// Compact key description used in the `posOrKey` log column.
pub fn key_desc(vk: u32, scan: u32) -> String {
    match key_name(vk) {
        Some(name) => format!("{}(vk=0x{:02X},sc=0x{:02X})", name, vk, scan),
        None => format!("vk=0x{:02X},sc=0x{:02X}", vk, scan),
    }
}

/// Fully classified event record shown in the log / banner.
#[derive(Clone, Debug)]
pub struct EventRecord {
    pub time_text: String,
    pub verdict: Verdict,
    pub event_name: String,
    pub target_name: String,
    pub win_point: (i32, i32),
    pub screen_point: (i32, i32),
    pub is_mouse: bool,
    pub key_desc: String,
    pub source_label: String,
    pub source_verdict: &'static str,
    pub f41: u32,
    pub f87: u64,
    pub f45: i32,
    pub f42: u64,
    pub f7: u32,
    pub at: Instant,
}

impl EventRecord {
    /// `posOrKey` column: `win(x,y) scr(x,y)` for mouse, `key=<desc>` for keys.
    pub fn pos_or_key(&self) -> String {
        if self.is_mouse {
            format!(
                "win({},{}) scr({},{})",
                self.win_point.0, self.win_point.1, self.screen_point.0, self.screen_point.1
            )
        } else {
            format!("key={}", self.key_desc)
        }
    }

    /// Suffix appended to the log line for mouse events carrying `f7`.
    pub fn extra_mouse(&self) -> String {
        if self.is_mouse {
            format!(" f7={}", self.f7)
        } else {
            String::new()
        }
    }

    /// Short summary of the event used in trigger-context descriptions.
    pub fn trigger_text(&self) -> String {
        if self.is_mouse {
            format!("{}", self.event_name)
        } else {
            format!("{} {}", self.event_name, self.key_desc)
        }
    }
}

/// One dot drawn on the click pad. Coordinates are relative to the pad's
/// top-left corner in client pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub rel_x: f64,
    pub rel_y: f64,
    pub color: Rgb,
    pub index: usize,
}

/// Append a marker and keep only the newest `MARKER_CAP` entries.
pub fn push_marker(markers: &mut Vec<Marker>, marker: Marker) {
    markers.push(marker);
    if markers.len() > MARKER_CAP {
        let excess = markers.len() - MARKER_CAP;
        markers.drain(0..excess);
    }
}

/// Counters for the mock target controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlCounters {
    pub test_a: u64,
    pub test_b: u64,
    pub test_c: u64,
    pub hits: u64,
}

/// Result of looking back at recent input events to explain a control action.
#[derive(Clone, Debug, PartialEq)]
pub struct TriggerCtx {
    pub verdict: Verdict,
    /// e.g. `LeftDown ← 硬件HID` or `AX/无事件（未检测到前置键鼠 CGEvent）`.
    pub summary: String,
    pub is_ax_suspected: bool,
}

/// `AX/无事件` summary text (spec wording kept in both languages).
pub const AX_NO_EVENT_SUMMARY: &str = "AX/无事件（未检测到前置键鼠 CGEvent）";

/// Look back at the most recent pointer / keyboard record.
///
/// `pointer` and `keyboard` are `(record, age_in_seconds)` pairs; `allow_keyboard`
/// mirrors macOS `recentTriggerContext(allowKeyboard:)`.
pub fn recent_trigger_context(
    pointer: Option<(&EventRecord, f64)>,
    keyboard: Option<(&EventRecord, f64)>,
    allow_keyboard: bool,
) -> TriggerCtx {
    if let Some((rec, age)) = pointer {
        if age >= 0.0 && age < RECENT_POINTER_SECS {
            return TriggerCtx {
                verdict: rec.verdict,
                summary: format!("{} ← {}", rec.event_name, rec.source_label),
                is_ax_suspected: false,
            };
        }
    }
    if allow_keyboard {
        if let Some((rec, age)) = keyboard {
            if age >= 0.0 && age < RECENT_KEY_SECS {
                return TriggerCtx {
                    verdict: rec.verdict,
                    summary: format!("{} ← {}", rec.trigger_text(), rec.source_label),
                    is_ax_suspected: false,
                };
            }
        }
    }
    TriggerCtx {
        verdict: Verdict::NonEventAction,
        summary: AX_NO_EVENT_SUMMARY.to_string(),
        is_ax_suspected: true,
    }
}

/// Owner hint for a `synth_click` issued through the control pipe. Valid for a
/// short time window so the tester can label the synthetic event with the
/// requesting process instead of `INJECTED`.
#[derive(Clone, Debug)]
pub struct SynthOwner {
    pub label: String,
    pub pid: Option<i64>,
    pub expires_at: Instant,
}

impl SynthOwner {
    pub fn active(&self, now: Instant) -> Option<(&str, Option<i64>)> {
        if now < self.expires_at {
            Some((self.label.as_str(), self.pid))
        } else {
            None
        }
    }

    pub fn expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }

    pub fn describe(&self) -> String {
        match self.pid {
            Some(pid) => format!("{}(pid={})", self.label, pid),
            None => self.label.clone(),
        }
    }
}

/// Best-effort fallback text for an unreachable control pipe.
pub fn synth_owner_from_mode(mode: &str) -> String {
    let trimmed = mode.trim();
    if trimmed.is_empty() {
        "SkyUltra".to_string()
    } else {
        format!("SkyUltra({})", trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classifier::classify;

    fn sample_record(verdict: Verdict, event_name: &str, source_label: &str) -> EventRecord {
        EventRecord {
            time_text: "12:00:00.000".into(),
            verdict,
            event_name: event_name.into(),
            target_name: "主窗口".into(),
            win_point: (10, 20),
            screen_point: (110, 220),
            is_mouse: !event_name.starts_with("Key"),
            key_desc: key_desc(0x41, 0x1E),
            source_label: source_label.into(),
            source_verdict: cls_verdict(verdict),
            f41: 0,
            f87: 0x1234,
            f45: 1,
            f42: 0,
            f7: 0,
            at: Instant::now(),
        }
    }

    fn cls_verdict(v: Verdict) -> &'static str {
        match v {
            Verdict::HardwarePass => "放行(硬件事件)",
            Verdict::SyntheticInjected => "告警(f41!=0)",
            _ => "x",
        }
    }

    #[test]
    fn display_width_counts_wide_chars() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width("🚨合成"), 2 + 4);
        assert_eq!(display_width(""), 0);
    }

    #[test]
    fn pad_to_pads_and_never_truncates() {
        assert_eq!(pad_to("abc", 6), "abc   ");
        assert_eq!(pad_to("🚨", 4), "🚨  ");
        assert_eq!(pad_to("longer-than-width", 4), "longer-than-width");
        assert_eq!(pad_to("ab", 2), "ab");
    }

    #[test]
    fn format_time_is_zero_padded() {
        assert_eq!(format_time(1, 2, 3, 4), "01:02:03.004");
        assert_eq!(format_time(23, 59, 59, 999), "23:59:59.999");
    }

    #[test]
    fn mouse_event_names_follow_macos_convention() {
        let mk = |wparam: u32, mouse_data: u32| HookEvent {
            kind: InputKind::Mouse,
            wparam,
            injected_flags: 0,
            x: 1,
            y: 2,
            mouse_data,
            vk: 0,
            scan: 0,
            time_ms: 0,
            extra: 0,
        };
        assert_eq!(mk(WM_MOUSEMOVE, 0).event_name(), "MouseMove");
        assert_eq!(mk(WM_LBUTTONDOWN, 0).event_name(), "LeftDown");
        assert_eq!(mk(WM_RBUTTONUP, 0).event_name(), "RightUp");
        assert_eq!(mk(WM_MBUTTONDOWN, 0).event_name(), "MiddleDown");
        assert_eq!(mk(WM_XBUTTONDOWN, 0x0001_0000).event_name(), "XButtonDown(1)");
        assert_eq!(mk(WM_MOUSEWHEEL, 0xFF88_0000).event_name(), "Scroll(dy=-1.0)");
        assert_eq!(mk(WM_MOUSEWHEEL, 0x0078_0000).event_name(), "Scroll(dy=1.0)");
    }

    #[test]
    fn primary_and_modifier_classification() {
        let mk = |kind: InputKind, wparam: u32, vk: u32| HookEvent {
            kind,
            wparam,
            injected_flags: 0,
            x: 0,
            y: 0,
            mouse_data: 0,
            vk,
            scan: 0,
            time_ms: 0,
            extra: 0,
        };
        assert!(mk(InputKind::Mouse, WM_LBUTTONDOWN, 0).is_primary());
        assert!(!mk(InputKind::Mouse, WM_MOUSEMOVE, 0).is_primary());
        assert!(!mk(InputKind::Mouse, WM_MOUSEWHEEL, 0).is_primary());
        assert!(mk(InputKind::Key, WM_KEYDOWN, 0x41).is_primary());
        assert!(!mk(InputKind::Key, WM_KEYDOWN, 0xA0).is_primary());
        assert!(mk(InputKind::Key, WM_KEYDOWN, 0xA0).is_modifier());
        assert!(mk(InputKind::Key, WM_KEYUP, 0x41).event_name().starts_with("KeyUp"));
    }

    #[test]
    fn key_desc_formats_known_and_unknown_keys() {
        assert_eq!(key_desc(0x0D, 0x1C), "Enter(vk=0x0D,sc=0x1C)");
        assert_eq!(key_desc(0x41, 0x1E), "vk=0x41,sc=0x1E");
    }

    #[test]
    fn markers_are_capped_to_newest() {
        let mut v = Vec::new();
        for i in 0..(MARKER_CAP + 5) {
            push_marker(&mut v, Marker { rel_x: i as f64, rel_y: 0.0, color: (1.0, 1.0, 1.0), index: i });
        }
        assert_eq!(v.len(), MARKER_CAP);
        assert_eq!(v.first().unwrap().index, 5);
        assert_eq!(v.last().unwrap().index, MARKER_CAP + 4);
    }

    #[test]
    fn trigger_context_prefers_recent_pointer_then_keyboard() {
        let p = sample_record(Verdict::HardwarePass, "LeftDown", "硬件HID");
        let k = sample_record(Verdict::SyntheticInjected, "KeyDown", "合成注入:x(pid=1)");
        let ctx = recent_trigger_context(Some((&p, 0.1)), Some((&k, 0.05)), true);
        assert_eq!(ctx.verdict, Verdict::HardwarePass);
        assert_eq!(ctx.summary, "LeftDown ← 硬件HID");
        assert!(!ctx.is_ax_suspected);

        let ctx = recent_trigger_context(Some((&p, 2.0)), Some((&k, 0.05)), true);
        assert_eq!(ctx.verdict, Verdict::SyntheticInjected);
        assert_eq!(ctx.summary, "KeyDown vk=0x41,sc=0x1E ← 合成注入:x(pid=1)");

        let ctx = recent_trigger_context(Some((&p, 2.0)), Some((&k, 0.05)), false);
        assert!(ctx.is_ax_suspected);
        assert_eq!(ctx.verdict, Verdict::NonEventAction);
        assert_eq!(ctx.summary, AX_NO_EVENT_SUMMARY);

        assert_eq!(RECENT_POINTER_SECS, 0.8);
        assert_eq!(RECENT_MODIFIER_SECS, 0.35);
        // classifier linkage sanity
        assert_eq!(classify(0, 0, 0, true, None).source_label, "疑似伪造(f41=0,无硬件设备ID)");
    }

    #[test]
    fn synth_owner_expires() {
        let now = Instant::now();
        let owner = SynthOwner {
            label: "demo.exe".into(),
            pid: Some(42),
            expires_at: now + std::time::Duration::from_millis(1),
        };
        assert_eq!(owner.active(now), Some(("demo.exe", Some(42))));
        assert_eq!(owner.describe(), "demo.exe(pid=42)");
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(owner.active(Instant::now()), None);
        assert!(owner.expired(Instant::now()));
        assert_eq!(synth_owner_from_mode("vhid"), "SkyUltra(vhid)");
        assert_eq!(synth_owner_from_mode(""), "SkyUltra");
    }

    #[test]
    fn record_columns_format() {
        let r = sample_record(Verdict::HardwarePass, "LeftDown", "硬件HID");
        assert_eq!(r.pos_or_key(), "win(10,20) scr(110,220)");
        assert_eq!(r.extra_mouse(), " f7=0");
        let mut k = r.clone();
        k.is_mouse = false;
        assert_eq!(k.pos_or_key(), "key=vk=0x41,sc=0x1E");
        assert_eq!(k.extra_mouse(), "");
        assert_eq!(k.trigger_text(), "LeftDown vk=0x41,sc=0x1E");
    }
}
