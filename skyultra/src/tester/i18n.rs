//! Chinese / English copy for the tester UI.
//!
//! The classification tags, source labels and verdict texts live in
//! `classifier.rs` and intentionally stay Chinese in both languages (they are
//! protocol-ish identifiers shown in the log). Everything else is localised.

use crate::logger::Stats;
use crate::models::Marker;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

/// Parse a `--lang` CLI value. `auto` (or empty) yields `None` so callers can
/// fall back to the registry setting / system locale.
pub fn parse_lang_arg(value: &str) -> Option<Lang> {
    match value.trim().to_ascii_lowercase().as_str() {
        "zh" | "cn" | "zh-cn" | "zh_cn" | "chinese" => Some(Lang::Zh),
        "en" | "en-us" | "en_us" | "english" => Some(Lang::En),
        _ => None,
    }
}

/// Resolve the UI language: explicit CLI value wins, then the main app's
/// `LanguageSetting` (`Auto` / `Zh` / `En`), then the system locale name.
pub fn resolve_lang(explicit: Option<Lang>, setting: Option<&str>, sys_locale: Option<&str>) -> Lang {
    if let Some(l) = explicit {
        return l;
    }
    match setting.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("zh") => return Lang::Zh,
        Some("en") => return Lang::En,
        _ => {}
    }
    match sys_locale.map(|s| s.trim().to_ascii_lowercase()) {
        Some(loc) if loc.starts_with("zh") => Lang::Zh,
        Some(loc) if !loc.is_empty() => Lang::En,
        _ => Lang::Zh,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct S {
    pub lang: Lang,
}

impl S {
    pub fn new(lang: Lang) -> Self {
        S { lang }
    }

    fn pick(&self, zh: &'static str, en: &'static str) -> String {
        match self.lang {
            Lang::Zh => zh.to_string(),
            Lang::En => en.to_string(),
        }
    }

    // ---- window chrome ------------------------------------------------

    pub fn window_title(&self, capture_on: bool) -> String {
        match (self.lang, capture_on) {
            (Lang::Zh, true) => "SkyUltraTester [防截屏开启 · sharingType=none]".to_string(),
            (Lang::Zh, false) => "SkyUltraTester [允许截屏 · sharingType=readOnly]".to_string(),
            (Lang::En, true) => "SkyUltraTester [Anti-capture ON · sharingType=none]".to_string(),
            (Lang::En, false) => "SkyUltraTester [Capture allowed · sharingType=readOnly]".to_string(),
        }
    }

    pub fn badge(&self, capture_on: bool) -> String {
        match (self.lang, capture_on) {
            (Lang::Zh, true) => "🛡 防截屏开启 (sharingType = none)".to_string(),
            (Lang::Zh, false) => "✅ 允许截屏 (sharingType = readOnly)".to_string(),
            (Lang::En, true) => "🛡 Anti-capture ON (sharingType = none)".to_string(),
            (Lang::En, false) => "✅ Capture allowed (sharingType = readOnly)".to_string(),
        }
    }

    pub fn toggle_button(&self) -> String {
        self.pick("切换防截屏", "Toggle capture")
    }

    pub fn toggle_status(&self, capture_on: bool) -> String {
        match (self.lang, capture_on) {
            (Lang::Zh, true) => "当前 sharingType = none (防截屏)".to_string(),
            (Lang::Zh, false) => "当前 sharingType = readOnly (允许截屏)".to_string(),
            (Lang::En, true) => "Current sharingType = none (anti-capture)".to_string(),
            (Lang::En, false) => "Current sharingType = readOnly (capture allowed)".to_string(),
        }
    }

    pub fn toggle_syslog(&self, capture_on: bool) -> String {
        match (self.lang, capture_on) {
            (Lang::Zh, true) => "切换窗口 sharingType → none (防截屏开)".to_string(),
            (Lang::Zh, false) => "切换窗口 sharingType → readOnly (可截屏)".to_string(),
            (Lang::En, true) => "Switched window sharingType → none (anti-capture on)".to_string(),
            (Lang::En, false) => "Switched window sharingType → readOnly (capturable)".to_string(),
        }
    }

    pub fn sharing_desc(&self, capture_on: bool) -> String {
        match (self.lang, capture_on) {
            (Lang::Zh, true) => "none (防截屏)".to_string(),
            (Lang::Zh, false) => "readOnly (可截屏)".to_string(),
            (Lang::En, true) => "none (anti-capture)".to_string(),
            (Lang::En, false) => "readOnly (capturable)".to_string(),
        }
    }

    // ---- top row buttons ----------------------------------------------

    pub fn shot_button(&self) -> String {
        self.pick("📷 实测截屏对比", "📷 Screenshot test")
    }

    pub fn shot_button_busy(&self) -> String {
        self.pick("⏳ 正在截屏…", "⏳ Capturing…")
    }

    pub fn sim_click_button(&self) -> String {
        self.pick("🤖 模拟软件点击", "🤖 Simulate click")
    }

    pub fn reset_button(&self) -> String {
        self.pick("重置控件计数", "Reset counters")
    }

    pub fn mock_button_label(&self, kind: usize, count: u64) -> String {
        match (self.lang, kind) {
            (Lang::Zh, 0) => format!("👍 测试按钮A ({})", count),
            (Lang::Zh, 1) => format!("✅ 测试按钮B ({})", count),
            (Lang::Zh, _) => format!("⚙️ 测试按钮C ({})", count),
            (Lang::En, 0) => format!("👍 Test Button A ({})", count),
            (Lang::En, 1) => format!("✅ Test Button B ({})", count),
            (Lang::En, _) => format!("⚙️ Test Button C ({})", count),
        }
    }

    pub fn mock_button_name(&self, kind: usize) -> String {
        match (self.lang, kind) {
            (Lang::Zh, 0) => "按钮A".to_string(),
            (Lang::Zh, 1) => "按钮B".to_string(),
            (Lang::Zh, _) => "按钮C".to_string(),
            (Lang::En, 0) => "Button A".to_string(),
            (Lang::En, 1) => "Button B".to_string(),
            (Lang::En, _) => "Button C".to_string(),
        }
    }

    // ---- banner / stats -------------------------------------------------

    pub fn banner_initial_title(&self) -> String {
        self.pick(
            "等待点击或键盘输入事件 — 实时捕获来源软件名 / PID / f41 / f87 / f42 / f45",
            "Waiting for click or keyboard input — capturing source app / PID / f41 / f87 / f42 / f45",
        )
    }

    pub fn banner_initial_detail(&self) -> String {
        self.pick(
            "原生硬件放行规则：f41 == 0 && f87 != 0 && f42 == 0（软件合成点击将暴露来源进程名与 PID）",
            "Native hardware pass rule: f41 == 0 && f87 != 0 && f42 == 0 (synthetic clicks expose source process name & PID)",
        )
    }

    pub fn banner_cleared_title(&self) -> String {
        self.pick(
            "日志已清空 — 等待下一次点击或键盘输入…",
            "Log cleared — waiting for next click or key input…",
        )
    }

    pub fn banner_cleared_detail(&self) -> String {
        self.pick(
            "原生硬件放行规则：f41 == 0 && f87 != 0 && f42 == 0",
            "Native hardware pass rule: f41 == 0 && f87 != 0 && f42 == 0",
        )
    }

    pub fn status_initial(&self) -> String {
        self.pick(
            "默认防截屏已开启（sharingType=none）— 开关 SkyUltra 后点「实测截屏」或「模拟软件点击」即时对比",
            "Anti-capture is ON by default (sharingType=none) — toggle SkyUltra then use “Screenshot test” or “Simulate click” to compare",
        )
    }

    pub fn stats_line(&self, s: &Stats) -> String {
        match self.lang {
            Lang::Zh => format!(
                "总:{} 放行:{} 合成:{} 无f87:{} 带f42:{} 无事件:{}",
                s.total, s.pass, s.synthetic, s.no_device, s.user_data, s.non_event
            ),
            Lang::En => format!(
                "Total:{} Pass:{} Synth:{} NoF87:{} F42:{} NoEvent:{}",
                s.total, s.pass, s.synthetic, s.no_device, s.user_data, s.non_event
            ),
        }
    }

    // ---- click pad ------------------------------------------------------

    pub fn pad_default_summary(&self) -> String {
        self.pick("点击靶区，查看点击位置和输入来源", "Click pad — see click position and input source")
    }

    pub fn pad_cleared_summary(&self) -> String {
        self.pick(
            "已清空靶区标记 — 等待下一次点击测试…",
            "Markers cleared — waiting for next click test…",
        )
    }

    pub fn pad_hit_summary(&self, event_name: &str, x: f64, y: f64, tag: &str, source: &str, f41: u32, f87: &str) -> String {
        format!(
            "{} ({:.0},{:.0}) | {} | 来源={} | f41={} f87={}",
            event_name, x, y, tag, source, f41, f87
        )
    }

    pub fn marker_label(&self, index: usize) -> String {
        format!("#{}", index)
    }

    // ---- log area chrome ------------------------------------------------

    pub fn log_header(&self) -> String {
        self.pick(
            "实时输入来源日志（点击软件 PID / 硬件设备 ID 实时捕获）",
            "Live input source log (click source PID / hardware device ID)",
        )
    }

    pub fn ignore_moves(&self) -> String {
        self.pick("忽略鼠标移动", "Ignore mouse moves")
    }

    pub fn hide_up(&self) -> String {
        self.pick("隐藏 Up 事件", "Hide Up events")
    }

    pub fn copy_logs(&self) -> String {
        self.pick("复制日志", "Copy log")
    }

    pub fn clear_logs(&self) -> String {
        self.pick("清空日志", "Clear log")
    }

    pub fn jump_bottom(&self, unread: usize) -> String {
        match (self.lang, unread) {
            (Lang::Zh, 0) => "↓ 回到底部".to_string(),
            (Lang::Zh, n) => format!("↓ 回到底部 (+{})", n),
            (Lang::En, 0) => "↓ Jump to bottom".to_string(),
            (Lang::En, n) => format!("↓ Jump to bottom (+{})", n),
        }
    }

    // ---- input row ------------------------------------------------------

    pub fn input_label(&self) -> String {
        self.pick("测试输入框:", "Test input:")
    }

    pub fn input_placeholder(&self) -> String {
        self.pick(
            "点击聚焦后打字 / 中文 / Emoji / Cmd+V，回车或点发送",
            "Click to focus, type / Unicode / Emoji / Ctrl+V, Enter or Send",
        )
    }

    pub fn send_button(&self) -> String {
        self.pick("💬 发送", "💬 Send")
    }

    pub fn clear_input_button(&self) -> String {
        self.pick("清空输入", "Clear input")
    }

    pub fn recent_none(&self) -> String {
        self.pick("最近发送：(无)", "Last sent: (none)")
    }

    pub fn recent_sent(&self, count: u64, msg: &str) -> String {
        let shown = if msg.is_empty() {
            match self.lang {
                Lang::Zh => "(空)".to_string(),
                Lang::En => "(empty)".to_string(),
            }
        } else {
            msg.to_string()
        };
        match self.lang {
            Lang::Zh => format!("最近发送(#{}): {}", count, shown),
            Lang::En => format!("Last sent(#{})：{}", count, shown),
        }
    }

    // ---- preview ---------------------------------------------------------

    pub fn preview_placeholder(&self) -> String {
        self.pick("实测截屏结果区", "Screenshot result area")
    }

    pub fn preview_zoom_title(&self) -> String {
        self.pick("实测截屏对比预览", "Screenshot preview")
    }

    // ---- startup syslog --------------------------------------------------

    pub fn syslog_started(&self, pid: u32) -> String {
        match self.lang {
            Lang::Zh => format!("SkyUltraTester 已启动 | pid={} | 默认开启防截屏 (sharingType=none)", pid),
            Lang::En => format!("SkyUltraTester started | pid={} | anti-capture ON by default (sharingType=none)", pid),
        }
    }

    pub fn syslog_usage(&self) -> String {
        self.pick(
            "使用说明：保持本窗口开启，对比「关闭 SkyUltra」与「开启 SkyUltra」时的实测截屏与点击来源判定。",
            "Tip: keep this window open and compare the screenshot test & click source verdict with SkyUltra off vs on.",
        )
    }

    // ---- mock button actions ---------------------------------------------

    pub fn syslog_reset_targets(&self) -> String {
        self.pick("已重置全部按钮计数与点击靶区", "Reset all button counters and click pad markers")
    }

    pub fn log_control_trigger(&self, time: &str, name: &str, summary: &str) -> String {
        format!("{} [🎯控件触发] {} | 触发方式={}", time, name, summary)
    }

    pub fn status_control_trigger(&self, name: &str, summary: &str) -> String {
        match self.lang {
            Lang::Zh => format!("触发 {} — {}", name, summary),
            Lang::En => format!("Triggered {} — {}", name, summary),
        }
    }

    pub fn banner_ax_control_title(&self, name: &str) -> String {
        match self.lang {
            Lang::Zh => format!("⚡ 无事件控件触发：{}", name),
            Lang::En => format!("⚡ No-event control trigger: {}", name),
        }
    }

    pub fn banner_ax_control_detail(&self) -> String {
        self.pick(
            "未检测到前置键鼠 CGEvent — 疑似通过 AXUIElement(AXPress) 直接触发",
            "No preceding key/mouse event — likely triggered directly via AXUIElement(AXPress)",
        )
    }

    pub fn log_send_message(&self, time: &str, count: u64, msg: &str, summary: &str) -> String {
        format!("{} [💬模拟发送] #{} 内容=\"{}\" | 触发方式={}", time, count, msg, summary)
    }

    pub fn status_send_message(&self, count: u64, msg: &str) -> String {
        match self.lang {
            Lang::Zh => format!("模拟发送 #{}：\"{}\"", count, msg),
            Lang::En => format!("Simulated send #{}: \"{}\"", count, msg),
        }
    }

    pub fn status_clear_input(&self) -> String {
        self.pick("已清空测试输入框", "Cleared test input box")
    }

    pub fn log_focus_input(&self, time: &str, summary: &str) -> String {
        format!("{} [📝聚焦输入] 测试输入框获得焦点 | 触发方式={}", time, summary)
    }

    pub fn log_input_change(&self, time: &str, text: &str, delta_sign: &str, method: &str) -> String {
        format!("{} [⌨️输入变更] 文本=\"{}\" (Δ={}字) | 方式={}", time, text, delta_sign, method)
    }

    pub fn method_keyboard(&self, source: &str) -> String {
        match self.lang {
            Lang::Zh => format!("键盘输入 ← {}", source),
            Lang::En => format!("Keyboard input ← {}", source),
        }
    }

    pub fn method_ime(&self, key_desc: &str, source: &str) -> String {
        match self.lang {
            Lang::Zh => format!("输入法上屏/切换({}) ← {}", key_desc, source),
            Lang::En => format!("IME commit/switch({}) ← {}", key_desc, source),
        }
    }

    pub fn method_mouse_paste(&self, source: &str) -> String {
        match self.lang {
            Lang::Zh => format!("鼠标粘贴/拖拽 ← {}", source),
            Lang::En => format!("Mouse paste/drag ← {}", source),
        }
    }

    pub fn method_ax_write(&self) -> String {
        self.pick(
            "AX/无事件（未检测到前置键鼠 CGEvent，疑似 AXSetValue 直接注入）",
            "AX/no event (no preceding key/mouse event, likely AXSetValue injection)",
        )
    }

    pub fn banner_ax_text_title(&self, text: &str) -> String {
        match self.lang {
            Lang::Zh => format!("⚡ 无事件文本写入：输入框变为 \"{}\"", text),
            Lang::En => format!("⚡ No-event text write: input changed to \"{}\"", text),
        }
    }

    pub fn banner_ax_text_detail(&self) -> String {
        self.pick(
            "未检测到前置键鼠 CGEvent → 疑似通过 AXUIElement(AXSetValue) 或程序直接修改",
            "No preceding key/mouse event → likely AXUIElement(AXSetValue) or direct programmatic change",
        )
    }

    // ---- capture --------------------------------------------------------

    pub fn status_capturing(&self, rect: &str) -> String {
        match self.lang {
            Lang::Zh => format!("正在实测截取本窗口区域 ({})，不关闭防截屏…", rect),
            Lang::En => format!("Capturing this window region ({}) with anti-capture kept on…", rect),
        }
    }

    pub fn syslog_capture_start(&self, sharing: &str, rect: &str) -> String {
        match self.lang {
            Lang::Zh => format!("开始实测截屏对比：保持 sharingType={}，区域={}", sharing, rect),
            Lang::En => format!("Starting screenshot comparison: keeping sharingType={}, rect={}", sharing, rect),
        }
    }

    pub fn hint_mirror(&self, mirror_on: bool) -> String {
        match (self.lang, mirror_on) {
            (Lang::Zh, true) => "SkyUltra 保护已开启 → 防截屏窗口应完整可见".to_string(),
            (Lang::Zh, false) => "SkyUltra 保护已暂停 → 防截屏窗口应已隐身".to_string(),
            (Lang::En, true) => "SkyUltra protection ON → anti-capture window should be fully visible".to_string(),
            (Lang::En, false) => "SkyUltra protection paused → anti-capture window should be hidden".to_string(),
        }
    }

    pub fn hint_unknown(&self) -> String {
        self.pick(
            "开着 SkyUltra 应完整可见，关掉后窗口将隐身",
            "Visible with SkyUltra on, hidden once SkyUltra is off",
        )
    }

    pub fn status_capture_done(&self, hint: &str) -> String {
        match self.lang {
            Lang::Zh => format!("截屏完成（点击右侧预览可放大）— {}", hint),
            Lang::En => format!("Capture done (click preview to zoom) — {}", hint),
        }
    }

    pub fn syslog_capture_done(&self, w: u32, h: u32, via_skyultra: bool, hint: &str) -> String {
        match (self.lang, via_skyultra) {
            (Lang::Zh, true) => format!("实测截屏完成 {}x{}（通过 SkyUltra 截屏） — {}", w, h, hint),
            (Lang::Zh, false) => format!("实测截屏完成 {}x{} — {}", w, h, hint),
            (Lang::En, true) => format!("Screenshot done {}x{} (via SkyUltra) — {}", w, h, hint),
            (Lang::En, false) => format!("Screenshot done {}x{} — {}", w, h, hint),
        }
    }

    pub fn status_capture_failed(&self) -> String {
        self.pick(
            "截屏失败（请确认 SkyUltra 已开启并授予屏幕录制权限）",
            "Capture failed (make sure SkyUltra is running and screen recording is permitted)",
        )
    }

    pub fn syslog_capture_failed(&self) -> String {
        self.pick("实测截屏失败：未生成图像", "Screenshot test failed: no image produced")
    }

    // ---- synthetic click ---------------------------------------------------

    pub fn status_synth_scheduled(&self) -> String {
        self.pick(
            "180ms 后向点击靶区发送模拟软件点击（对比 SkyUltra 开关前后判定结果）…",
            "Sending simulated click to the click pad in 180ms (compare verdict with SkyUltra on/off)…",
        )
    }

    pub fn syslog_synth_prepare(&self, x: i32, y: i32) -> String {
        match self.lang {
            Lang::Zh => format!("准备发送模拟软件点击 CGEventPost(.cghidEventTap) → ({}, {})", x, y),
            Lang::En => format!("About to send simulated click CGEventPost(.cghidEventTap) → ({}, {})", x, y),
        }
    }

    pub fn syslog_synth_pipe(&self, mode: &str) -> String {
        match self.lang {
            Lang::Zh => format!("已触发跨进程模拟软件点击（SkyUltra 当前模式={}）", mode),
            Lang::En => format!("Triggered cross-process simulated click (SkyUltra mode={})", mode),
        }
    }

    pub fn syslog_synth_local(&self) -> String {
        self.pick(
            "已触发模拟软件点击（本地 SendInput 回退）",
            "Triggered simulated click (local SendInput fallback)",
        )
    }

    // ---- copy / clear -------------------------------------------------------

    pub fn status_copied(&self) -> String {
        self.pick("已复制全部事件日志到剪贴板", "Copied all event logs to clipboard")
    }

    pub fn status_cleared(&self) -> String {
        self.pick("已清空事件日志与计数", "Cleared event log and counters")
    }

    // ---- target names -------------------------------------------------------

    pub fn target_name(&self, key: TargetKey) -> String {
        match (self.lang, key) {
            (Lang::Zh, TargetKey::WindowEdge) => "窗口边缘".to_string(),
            (Lang::Zh, TargetKey::TitleBar) => "窗口标题栏".to_string(),
            (Lang::Zh, TargetKey::ButtonA) => "按钮A".to_string(),
            (Lang::Zh, TargetKey::ButtonB) => "按钮B".to_string(),
            (Lang::Zh, TargetKey::ButtonC) => "按钮C".to_string(),
            (Lang::Zh, TargetKey::ClickPad) => "点击靶区".to_string(),
            (Lang::Zh, TargetKey::InputField) => "测试输入框".to_string(),
            (Lang::Zh, TargetKey::SendButton) => "发送按钮".to_string(),
            (Lang::Zh, TargetKey::ClearInput) => "清空输入".to_string(),
            (Lang::Zh, TargetKey::ClearLog) => "清空日志".to_string(),
            (Lang::Zh, TargetKey::CopyLog) => "复制日志".to_string(),
            (Lang::Zh, TargetKey::LogView) => "日志窗口".to_string(),
            (Lang::Zh, TargetKey::MainWindow) => "主窗口".to_string(),
            (Lang::En, TargetKey::WindowEdge) => "Window edge".to_string(),
            (Lang::En, TargetKey::TitleBar) => "Title bar".to_string(),
            (Lang::En, TargetKey::ButtonA) => "Button A".to_string(),
            (Lang::En, TargetKey::ButtonB) => "Button B".to_string(),
            (Lang::En, TargetKey::ButtonC) => "Button C".to_string(),
            (Lang::En, TargetKey::ClickPad) => "Click pad".to_string(),
            (Lang::En, TargetKey::InputField) => "Test input".to_string(),
            (Lang::En, TargetKey::SendButton) => "Send button".to_string(),
            (Lang::En, TargetKey::ClearInput) => "Clear input".to_string(),
            (Lang::En, TargetKey::ClearLog) => "Clear log".to_string(),
            (Lang::En, TargetKey::CopyLog) => "Copy log".to_string(),
            (Lang::En, TargetKey::LogView) => "Log view".to_string(),
            (Lang::En, TargetKey::MainWindow) => "Main window".to_string(),
        }
    }
}

/// Stable target identifiers; text is resolved through `S::target_name`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKey {
    WindowEdge,
    TitleBar,
    ButtonA,
    ButtonB,
    ButtonC,
    ClickPad,
    InputField,
    SendButton,
    ClearInput,
    ClearLog,
    CopyLog,
    LogView,
    MainWindow,
}

/// Marker type re-exported so `i18n` stays the single source of copy.
pub type MarkerAlias = Marker;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logger::Stats;

    #[test]
    fn parse_and_resolve() {
        assert_eq!(parse_lang_arg("zh"), Some(Lang::Zh));
        assert_eq!(parse_lang_arg(" EN "), Some(Lang::En));
        assert_eq!(parse_lang_arg("auto"), None);
        assert_eq!(parse_lang_arg("de"), None);
        assert_eq!(resolve_lang(Some(Lang::En), Some("Zh"), Some("zh-CN")), Lang::En);
        assert_eq!(resolve_lang(None, Some("Zh"), Some("en-US")), Lang::Zh);
        assert_eq!(resolve_lang(None, Some("En"), Some("zh-CN")), Lang::En);
        assert_eq!(resolve_lang(None, Some("Auto"), Some("zh-CN")), Lang::Zh);
        assert_eq!(resolve_lang(None, None, Some("en-US")), Lang::En);
        assert_eq!(resolve_lang(None, None, None), Lang::Zh);
    }

    #[test]
    fn zh_titles_match_spec() {
        let s = S::new(Lang::Zh);
        assert_eq!(s.window_title(true), "SkyUltraTester [防截屏开启 · sharingType=none]");
        assert_eq!(s.window_title(false), "SkyUltraTester [允许截屏 · sharingType=readOnly]");
        assert_eq!(s.badge(true), "🛡 防截屏开启 (sharingType = none)");
        assert_eq!(s.badge(false), "✅ 允许截屏 (sharingType = readOnly)");
    }

    #[test]
    fn en_titles_keep_format() {
        let s = S::new(Lang::En);
        assert!(s.window_title(true).starts_with("SkyUltraTester ["));
        assert!(s.window_title(false).contains("readOnly"));
        assert!(s.badge(true).contains("none"));
    }

    #[test]
    fn stats_and_buttons() {
        let s = S::new(Lang::Zh);
        let mut st = Stats::new();
        st.total = 5;
        st.pass = 3;
        st.synthetic = 1;
        st.no_device = 1;
        st.non_event = 0;
        st.user_data = 2;
        assert_eq!(s.stats_line(&st), "总:5 放行:3 合成:1 无f87:1 带f42:2 无事件:0");
        assert_eq!(s.mock_button_label(0, 4), "👍 测试按钮A (4)");
        assert_eq!(s.mock_button_label(1, 0), "✅ 测试按钮B (0)");
        assert_eq!(s.mock_button_label(2, 7), "⚙️ 测试按钮C (7)");
        assert_eq!(s.mock_button_name(0), "按钮A");
        assert_eq!(s.target_name(TargetKey::ClickPad), "点击靶区");
        assert_eq!(S::new(Lang::En).target_name(TargetKey::InputField), "Test input");
    }

    #[test]
    fn jump_and_recent() {
        let zh = S::new(Lang::Zh);
        assert_eq!(zh.jump_bottom(0), "↓ 回到底部");
        assert_eq!(zh.jump_bottom(3), "↓ 回到底部 (+3)");
        assert_eq!(zh.recent_sent(2, ""), "最近发送(#2): (空)");
        assert_eq!(zh.recent_sent(2, "hi"), "最近发送(#2): hi");
        let en = S::new(Lang::En);
        assert_eq!(en.jump_bottom(0), "↓ Jump to bottom");
        assert_eq!(en.recent_sent(1, "x"), "Last sent(#1)：x");
    }

    #[test]
    fn log_and_status_templates() {
        let s = S::new(Lang::Zh);
        assert_eq!(
            s.log_control_trigger("12:00:00.001", "按钮A", "LeftDown ← 硬件HID"),
            "12:00:00.001 [🎯控件触发] 按钮A | 触发方式=LeftDown ← 硬件HID"
        );
        assert_eq!(
            s.log_send_message("12:00:00.001", 1, "hi", "Keyboard input ← 硬件HID"),
            "12:00:00.001 [💬模拟发送] #1 内容=\"hi\" | 触发方式=Keyboard input ← 硬件HID"
        );
        assert_eq!(
            s.log_input_change("12:00:00.001", "abc", "+3", "键盘输入 ← 硬件HID"),
            "12:00:00.001 [⌨️输入变更] 文本=\"abc\" (Δ=+3字) | 方式=键盘输入 ← 硬件HID"
        );
        assert_eq!(s.status_synth_scheduled(), "180ms 后向点击靶区发送模拟软件点击（对比 SkyUltra 开关前后判定结果）…");
        assert_eq!(s.syslog_capture_done(100, 50, true, "h"), "实测截屏完成 100x50（通过 SkyUltra 截屏） — h");
        assert_eq!(s.syslog_capture_done(100, 50, false, "h"), "实测截屏完成 100x50 — h");
        assert_eq!(s.status_capturing("1,2,3,4"), "正在实测截取本窗口区域 (1,2,3,4)，不关闭防截屏…");
        let en = S::new(Lang::En);
        assert_eq!(en.method_ax_write(), "AX/no event (no preceding key/mouse event, likely AXSetValue injection)");
        assert!(en.banner_ax_text_title("x").contains("x"));
        assert_eq!(en.hint_mirror(true), "SkyUltra protection ON → anti-capture window should be fully visible");
        assert_eq!(en.hint_mirror(false), "SkyUltra protection paused → anti-capture window should be hidden");
    }
}
