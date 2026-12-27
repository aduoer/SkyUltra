//! In-memory log buffer, statistics and event-log file writer.

use crate::classifier::{format_device_id, format_user_data, Rgb, Verdict};
use crate::models::{pad_to, EventRecord};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Maximum number of lines kept in the UI log buffer.
pub const LOG_CAP: usize = 1200;
/// Default log directory (relative to `%LOCALAPPDATA%`).
pub const LOG_SUBDIR: &str = "SkyUltra/tester";
/// Default log file name.
pub const LOG_FILE_NAME: &str = "tester_events.log";

#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub text: String,
    pub color: Rgb,
}

#[derive(Clone, Debug, Default)]
pub struct LogBuffer {
    entries: VecDeque<LogEntry>,
}

impl LogBuffer {
    pub fn new() -> Self {
        Self { entries: VecDeque::with_capacity(64) }
    }

    pub fn push(&mut self, text: String, color: Rgb) {
        if self.entries.len() >= LOG_CAP {
            self.entries.pop_front();
        }
        self.entries.push_back(LogEntry { text, color });
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &VecDeque<LogEntry> {
        &self.entries
    }

    /// Join every log line with `\n` (used for clipboard copy).
    pub fn joined_text(&self) -> String {
        self.entries
            .iter()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Index of the first visible entry when scrolled `scroll_from_bottom`
    /// lines away from the bottom and `visible_lines` fit on screen.
    pub fn first_visible(&self, scroll_from_bottom: usize, visible_lines: usize) -> usize {
        let len = self.entries.len();
        if visible_lines == 0 || len <= visible_lines {
            return 0;
        }
        let max_scroll = len - visible_lines;
        let scroll = scroll_from_bottom.min(max_scroll);
        len - visible_lines - scroll
    }

    /// Maximum scroll offset (in lines) for the given viewport height.
    pub fn max_scroll(&self, visible_lines: usize) -> usize {
        self.entries.len().saturating_sub(visible_lines)
    }

    /// Collect the visible entries for a viewport of `visible_lines` lines.
    pub fn visible(&self, scroll_from_bottom: usize, visible_lines: usize) -> Vec<&LogEntry> {
        let start = self.first_visible(scroll_from_bottom, visible_lines);
        self.entries.iter().skip(start).take(visible_lines).collect()
    }
}

/// Verdict counters shown in the stats label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub total: u64,
    pub pass: u64,
    pub synthetic: u64,
    pub no_device: u64,
    pub user_data: u64,
    pub non_event: u64,
}

impl Stats {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_event(&mut self, verdict: Verdict) {
        self.total += 1;
        match verdict {
            Verdict::HardwarePass => self.pass += 1,
            Verdict::SyntheticInjected => self.synthetic += 1,
            Verdict::SuspiciousNoDevice => self.no_device += 1,
            Verdict::SuspiciousUserData => self.user_data += 1,
            Verdict::NonEventAction => self.non_event += 1,
            Verdict::NeutralInfo => {}
        }
    }

    /// A control / text action without a preceding input event.
    pub fn record_ax_action(&mut self) {
        self.total += 1;
        self.non_event += 1;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Format one classified event exactly like the macOS tester log line.
pub fn format_event_line(rec: &EventRecord) -> String {
    format!(
        "{} [{}] {} @{} {} | 来源={} | f41={} f87={} f45={} f42={}{} | 判定:{}",
        rec.time_text,
        rec.verdict.tag(),
        pad_to(&rec.event_name, 14),
        pad_to(&rec.target_name, 12),
        pad_to(&rec.pos_or_key(), 27),
        pad_to(&rec.source_label, 22),
        rec.f41,
        format_device_id(rec.f87),
        rec.f45,
        format_user_data(rec.f42),
        rec.extra_mouse(),
        rec.source_verdict,
    )
}

/// Format a system log line shown in gray.
pub fn format_syslog(time_text: &str, msg: &str) -> String {
    format!("{} [ℹ️系统] {}", time_text, msg)
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(|s| s.trim()).filter(|s| !s.is_empty())
}

/// Resolve the event log path.
///
/// Priority: `explicit` → `SKYULTRA_E2E_TARGET_LOG` → `SKYDRIVER_E2E_TARGET_LOG`
/// → `%LOCALAPPDATA%\SkyUltra\tester\tester_events.log` → `fallback_dir`.
pub fn resolve_log_path(
    explicit: Option<&str>,
    env_skyultra: Option<&str>,
    env_skydriver: Option<&str>,
    local_app_data: Option<&str>,
    fallback_dir: Option<&Path>,
) -> PathBuf {
    if let Some(p) = non_empty(explicit) {
        return PathBuf::from(p);
    }
    if let Some(p) = non_empty(env_skyultra) {
        return PathBuf::from(p);
    }
    if let Some(p) = non_empty(env_skydriver) {
        return PathBuf::from(p);
    }
    if let Some(base) = non_empty(local_app_data) {
        return PathBuf::from(base).join(LOG_SUBDIR).join(LOG_FILE_NAME);
    }
    if let Some(dir) = fallback_dir {
        return dir.join(LOG_FILE_NAME);
    }
    PathBuf::from(LOG_FILE_NAME)
}

/// Append-only event log file writer.
#[derive(Clone, Debug)]
pub struct FileLog {
    pub path: PathBuf,
}

impl FileLog {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn ensure_parent(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!("create log dir {}: {}", parent.display(), e)
                })?;
            }
        }
        Ok(())
    }

    pub fn append_line(&self, line: &str) -> Result<(), String> {
        self.ensure_parent()?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| format!("open log {}: {}", self.path.display(), e))?;
        let mut data = String::with_capacity(line.len() + 1);
        data.push_str(line);
        data.push('\n');
        file.write_all(data.as_bytes())
            .map_err(|e| format!("write log {}: {}", self.path.display(), e))
    }

    /// Truncate (or create) the log file.
    pub fn reset(&self) -> Result<(), String> {
        self.ensure_parent()?;
        let _ = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.path)
            .map_err(|e| format!("reset log {}: {}", self.path.display(), e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classifier::SYSLOG_GRAY;
    use std::time::Instant;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "skyultra_tester_log_test_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn sample_event() -> EventRecord {
        EventRecord {
            time_text: "01:02:03.004".into(),
            verdict: Verdict::SyntheticInjected,
            event_name: "LeftDown".into(),
            target_name: "主窗口".into(),
            win_point: (100, 200),
            screen_point: (150, 250),
            is_mouse: true,
            key_desc: String::new(),
            source_label: "合成注入:demo.exe(pid=1234)".into(),
            source_verdict: "告警(f41!=0)",
            f41: 1,
            f87: 0,
            f45: 0,
            f42: 0,
            f7: 0,
            at: Instant::now(),
        }
    }

    #[test]
    fn event_line_matches_spec_layout() {
        let line = format_event_line(&sample_event());
        let expected = concat!(
            "01:02:03.004 [🚨合成/告警] ",
            "LeftDown       @",
            "主窗口      ",
            " win(100,200) scr(150,250)   | 来源=",
            "合成注入:demo.exe(pid=1234) | f41=1 f87=0x0 f45=0 f42=0 f7=0 | 判定:告警(f41!=0)"
        );
        assert_eq!(line, expected);
        assert!(line.contains("f41=1"));
        assert!(line.contains("f45=0"));
        assert!(line.contains("f42=0"));
    }

    #[test]
    fn keyboard_event_line_uses_key_column() {
        let mut rec = sample_event();
        rec.verdict = Verdict::HardwarePass;
        rec.event_name = "KeyDown".into();
        rec.is_mouse = false;
        rec.key_desc = "vk=0x41,sc=0x1E".into();
        rec.source_label = "硬件HID".into();
        rec.source_verdict = "放行(硬件事件)";
        rec.f41 = 0;
        rec.f87 = 0xABC;
        rec.f45 = 1;
        let line = format_event_line(&rec);
        assert!(line.contains("[✅硬件/放行]"));
        assert!(line.contains("key=vk=0x41,sc=0x1E"));
        assert!(line.contains("f87=0xabc"));
        assert!(line.contains("f45=1"));
        assert!(!line.contains(" f7="));
    }

    #[test]
    fn syslog_line_matches_spec() {
        assert_eq!(
            format_syslog("12:00:00.000", "hello"),
            "12:00:00.000 [ℹ️系统] hello"
        );
    }

    #[test]
    fn stats_accumulate_and_reset() {
        let mut s = Stats::new();
        s.record_event(Verdict::HardwarePass);
        s.record_event(Verdict::SyntheticInjected);
        s.record_event(Verdict::SuspiciousNoDevice);
        s.record_event(Verdict::SuspiciousUserData);
        s.record_event(Verdict::NeutralInfo);
        s.record_ax_action();
        assert_eq!(
            s,
            Stats { total: 6, pass: 1, synthetic: 1, no_device: 1, user_data: 1, non_event: 1 }
        );
        s.reset();
        assert_eq!(s, Stats::default());
    }

    #[test]
    fn log_buffer_caps_and_joins() {
        let mut buf = LogBuffer::new();
        for i in 0..(LOG_CAP + 10) {
            buf.push(format!("line {}", i), SYSLOG_GRAY);
        }
        assert_eq!(buf.len(), LOG_CAP);
        assert_eq!(buf.entries().front().unwrap().text, "line 10");
        let joined = buf.joined_text();
        assert!(joined.starts_with("line 10\nline 11"));
        assert!(!joined.contains("line 9\n"));
        buf.clear();
        assert!(buf.is_empty());
    }

    #[test]
    fn log_buffer_visible_window_scrolls() {
        let mut buf = LogBuffer::new();
        for i in 0..=9 {
            buf.push(format!("l{}", i), SYSLOG_GRAY);
        }
        assert_eq!(buf.max_scroll(4), 6);
        assert_eq!(buf.first_visible(0, 4), 6);
        assert_eq!(buf.first_visible(3, 4), 3);
        assert_eq!(buf.first_visible(100, 4), 0);
        let vis = buf.visible(0, 4);
        assert_eq!(vis.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), vec!["l6", "l7", "l8", "l9"]);
        let vis = buf.visible(6, 4);
        assert_eq!(vis[0].text, "l0");
        assert_eq!(LogBuffer::new().first_visible(0, 4), 0);
        assert_eq!(buf.max_scroll(20), 0);
    }

    #[test]
    fn log_path_priority() {
        let fb = PathBuf::from("C:/fallback");
        assert_eq!(
            resolve_log_path(Some("C:/explicit.log"), Some("C:/a.log"), Some("C:/b.log"), Some("C:/Local"), Some(&fb)),
            PathBuf::from("C:/explicit.log")
        );
        assert_eq!(
            resolve_log_path(None, Some("C:/a.log"), Some("C:/b.log"), Some("C:/Local"), Some(&fb)),
            PathBuf::from("C:/a.log")
        );
        assert_eq!(
            resolve_log_path(Some("  "), None, Some("C:/b.log"), Some("C:/Local"), Some(&fb)),
            PathBuf::from("C:/b.log")
        );
        assert_eq!(
            resolve_log_path(None, None, None, Some("C:/Local"), Some(&fb)),
            PathBuf::from("C:/Local/SkyUltra/tester/tester_events.log")
        );
        assert_eq!(
            resolve_log_path(None, None, Some(""), None, Some(&fb)),
            fb.join("tester_events.log")
        );
    }

    #[test]
    fn file_log_appends_and_resets() {
        let dir = temp_dir("append");
        let path = dir.join("nested").join("tester_events.log");
        let log = FileLog::new(path.clone());
        log.append_line("first").unwrap();
        log.append_line("second").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text, "first\nsecond\n");
        log.reset().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "");
        log.append_line("third").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "third\n");
        let _ = fs::remove_dir_all(&dir);
    }
}
