//! SkyUltraTester — standalone anti-capture & HID source verification window.
//!
//! Native Win32 (no third-party crates). Built as a console exe first and then
//! patched to the GUI subsystem by `tools/patch_gui.py`; `--self-test` and
//! `--smoke-test` keep printing `CHECK name=PASS|FAIL detail` lines.

mod capture;
mod classifier;
mod ffi;
mod guard;
mod i18n;
mod json;
mod layout;
mod logger;
mod models;
mod paint;
mod pipe_client;
mod screenshot;
mod synth;
mod window;

use std::path::{Path, PathBuf};

const SINGLE_INSTANCE_MUTEX: &str = "Local\\SkyUltraTesterSingleInstance";
const REG_SUBKEY: &str = "Software\\SkyUltra";
const REG_LANG_VALUE: &str = "LanguageSetting";
const REG_PIPE_VALUE: &str = "ControlPipePath";
const ENV_PARENT_PID: &str = "SKYULTRA_PARENT_PID";
const ENV_CONTROL_PIPE: &str = "SKYULTRA_CONTROL_PIPE";
const ENV_E2E_LOG: &str = "SKYULTRA_E2E_TARGET_LOG";
const ENV_E2E_LOG_ALT: &str = "SKYDRIVER_E2E_TARGET_LOG";
const EXIT_OK: i32 = 0;
const EXIT_CHECK_FAILED: i32 = 1;
const EXIT_USAGE: i32 = 2;

#[derive(Default)]
struct Cli {
    parent_pid: Option<u32>,
    control_pipe: Option<String>,
    lang: Option<String>,
    log_path: Option<String>,
    out: Option<String>,
    self_test: bool,
    smoke_test: bool,
    help: bool,
}

fn usage() -> &'static str {
    "SkyUltraTester [--lang zh|en|auto] [--parent-pid <n>] [--control-pipe <\\\\.\\pipe\\name>]\n\
     \x20               [--log-path <file>] [--self-test] [--smoke-test] [--out <file>] [--help]"
}

/// Parse CLI args. Supports both `--key value` and `--key=value`.
fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        let (key, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (arg, None),
        };
        match key {
            "--help" | "-h" => {
                cli.help = true;
            }
            "--self-test" => {
                cli.self_test = true;
            }
            "--smoke-test" => {
                cli.smoke_test = true;
            }
            "--parent-pid" | "--control-pipe" | "--lang" | "--log-path" | "--out" => {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} 缺少参数值"))?
                    }
                };
                match key {
                    "--parent-pid" => {
                        let pid: u32 = value
                            .trim()
                            .parse()
                            .map_err(|_| format!("--parent-pid 不是有效数字: {value}"))?;
                        cli.parent_pid = Some(pid);
                    }
                    "--control-pipe" => cli.control_pipe = Some(value),
                    "--lang" => cli.lang = Some(value),
                    "--log-path" => cli.log_path = Some(value),
                    "--out" => cli.out = Some(value),
                    _ => unreachable!(),
                }
            }
            other => return Err(format!("未知参数: {other}")),
        }
        i += 1;
    }
    // Environment fallbacks used when the tester is launched by a parent app.
    if cli.parent_pid.is_none() {
        if let Some(v) = ffi::env_var(ENV_PARENT_PID) {
            if let Ok(pid) = v.trim().parse::<u32>() {
                cli.parent_pid = Some(pid);
            }
        }
    }
    if cli.control_pipe.is_none() {
        if let Some(v) = ffi::env_var(ENV_CONTROL_PIPE) {
            if !v.trim().is_empty() {
                cli.control_pipe = Some(v);
            }
        }
    }
    Ok(cli)
}

fn exe_dir() -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    let hmodule = unsafe { ffi::GetModuleHandleW(std::ptr::null()) };
    let n = unsafe { ffi::GetModuleFileNameW(hmodule, buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize >= buf.len() {
        return None;
    }
    let path = ffi::from_wide(&buf[..n as usize]);
    PathBuf::from(path).parent().map(|p| p.to_path_buf())
}

fn system_locale() -> Option<String> {
    let mut buf = vec![0u16; 85];
    let n = unsafe { ffi::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        None
    } else {
        Some(ffi::from_wide(&buf[..n as usize]))
    }
}

fn resolve_ui_lang(cli: &Cli) -> i18n::Lang {
    let explicit = cli.lang.as_deref().and_then(i18n::parse_lang_arg);
    let setting = ffi::reg_read_hkcu_string(REG_SUBKEY, REG_LANG_VALUE);
    let locale = system_locale();
    i18n::resolve_lang(explicit, setting.as_deref(), locale.as_deref())
}

fn resolve_log(cli: &Cli) -> PathBuf {
    let fallback = exe_dir();
    let fallback_ref: Option<&Path> = fallback.as_deref();
    let env_a = ffi::env_var(ENV_E2E_LOG);
    let env_b = ffi::env_var(ENV_E2E_LOG_ALT);
    let local = ffi::env_var("LOCALAPPDATA");
    logger::resolve_log_path(
        cli.log_path.as_deref(),
        env_a.as_deref(),
        env_b.as_deref(),
        local.as_deref(),
        fallback_ref,
    )
}

fn resolve_pipe(cli: &Cli) -> Option<String> {
    let env = ffi::env_var(ENV_CONTROL_PIPE);
    let reg = pipe_client::read_reg_pipe();
    pipe_client::discover_pipe(cli.control_pipe.as_deref(), env.as_deref(), reg.as_deref())
}

/// Holds the single-instance mutex handle for the lifetime of the process.
struct InstanceLock {
    handle: ffi::Handle,
}

impl InstanceLock {
    /// `Ok(Some(lock))` — acquired; `Ok(None)` — another instance is running.
    fn acquire() -> Result<Option<InstanceLock>, String> {
        let name = ffi::to_wide(SINGLE_INSTANCE_MUTEX);
        let handle = unsafe { ffi::CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle == 0 {
            return Err(format!("CreateMutexW failed (err={})", unsafe { ffi::GetLastError() }));
        }
        let err = unsafe { ffi::GetLastError() };
        if err == ffi::ERROR_ALREADY_EXISTS {
            unsafe {
                ffi::CloseHandle(handle);
            }
            return Ok(None);
        }
        Ok(Some(InstanceLock { handle }))
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        unsafe {
            ffi::CloseHandle(self.handle);
        }
    }
}

fn check(lines: &mut Vec<String>, name: &str, ok: bool, detail: &str) {
    lines.push(format!(
        "CHECK {}={} {}",
        name,
        if ok { "PASS" } else { "FAIL" },
        detail
    ));
}

fn write_out(path: &str, lines: &[String]) -> Result<(), String> {
    let p = Path::new(path);
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create out dir {}: {}", parent.display(), e))?;
        }
    }
    let mut body = String::new();
    for l in lines {
        body.push_str(l);
        body.push('\n');
    }
    std::fs::write(p, body).map_err(|e| format!("write {}: {}", p.display(), e))
}

fn emit(lines: &[String], out: Option<&str>) {
    for l in lines {
        println!("{l}");
    }
    if let Some(path) = out {
        if let Err(e) = write_out(path, lines) {
            eprintln!("SkyUltraTester: {e}");
        }
    }
}

/// Pure, window-less self checks (`--self-test`). Never sends synthetic input.
fn self_test() -> (Vec<String>, i32) {
    use crate::classifier::{
        classify, format_device_id, format_user_data, synthetic_state_id, Classification, Verdict,
    };
    use crate::i18n::{resolve_lang, Lang, S};
    use crate::layout::{self, Hit};
    use crate::logger;
    use crate::models::{self, EventRecord, SynthOwner};
    use crate::pipe_client;

    let mut lines: Vec<String> = Vec::new();

    // --- classifier verdicts -------------------------------------------------
    let hw = classify(0, 0x1f2a, 0, true, None);
    check(
        &mut lines,
        "classifier_hw_pass",
        hw.verdict == Verdict::HardwarePass && hw.verdict.tag() == "✅硬件/放行",
        &format!("verdict={:?}", hw.verdict),
    );
    let inj = classify(0x1, 0, 0, true, None);
    check(
        &mut lines,
        "classifier_injected",
        inj.verdict == Verdict::SyntheticInjected && inj.verdict.tag() == "🚨合成/告警",
        &format!("verdict={:?} label={}", inj.verdict, inj.source_label),
    );
    let inj_owner = classify(0x1, 0, 0, true, Some(("SkyUltra", Some(42))));
    check(
        &mut lines,
        "classifier_injected_owner",
        inj_owner.verdict == Verdict::SyntheticInjected
            && inj_owner.source_label.contains("SkyUltra(pid=42)"),
        &format!("label={}", inj_owner.source_label),
    );
    let no_dev = classify(0, 0, 0, true, None);
    check(
        &mut lines,
        "classifier_no_device_primary",
        no_dev.verdict == Verdict::SuspiciousNoDevice
            && no_dev.verdict.tag() == "⚠️异常/无f87",
        &format!("verdict={:?}", no_dev.verdict),
    );
    let no_dev_sec = classify(0, 0, 0, false, None);
    check(
        &mut lines,
        "classifier_no_device_secondary",
        no_dev_sec.verdict == Verdict::NeutralInfo,
        &format!("verdict={:?}", no_dev_sec.verdict),
    );
    let user_data = classify(0, 0x10, 0xAB, true, None);
    check(
        &mut lines,
        "classifier_user_data",
        user_data.verdict == Verdict::SuspiciousUserData
            && user_data.verdict.tag() == "⚠️带f42标记",
        &format!("verdict={:?}", user_data.verdict),
    );
    check(
        &mut lines,
        "classifier_non_event",
        Classification::non_event_action().verdict == Verdict::NonEventAction,
        "non_event_action",
    );
    check(
        &mut lines,
        "verdict_tag_count",
        Verdict::all().len() == 6,
        &format!("count={}", Verdict::all().len()),
    );

    // --- synthetic state id / formatting ------------------------------------
    check(
        &mut lines,
        "synthetic_state_id",
        synthetic_state_id(0, 0x1f2a) == 1 && synthetic_state_id(1, 0) == 0,
        "hid=1 injected=0",
    );
    check(
        &mut lines,
        "format_device_id",
        format_device_id(0x1f2a) == "0x1f2a" && format_device_id(0) == "0x0",
        &format!("{} / {}", format_device_id(0x1f2a), format_device_id(0)),
    );
    check(
        &mut lines,
        "format_user_data",
        format_user_data(0) == "0" && format_user_data(0xAB) == "0xab",
        &format!("{} / {}", format_user_data(0), format_user_data(0xAB)),
    );
    check(
        &mut lines,
        "format_time",
        models::format_time(9, 5, 7, 42) == "09:05:07.042",
        &models::format_time(9, 5, 7, 42),
    );
    check(
        &mut lines,
        "key_desc",
        models::key_desc(0x10, 0x2A) == "Shift(vk=0x10,sc=0x2A)",
        &models::key_desc(0x10, 0x2A),
    );
    check(
        &mut lines,
        "primary_messages",
        models::is_primary_mouse_message(models::WM_LBUTTONDOWN)
            && !models::is_primary_mouse_message(models::WM_MOUSEWHEEL)
            && models::is_key_down_message(models::WM_KEYDOWN)
            && models::is_key_up_message(models::WM_KEYUP)
            && models::is_modifier_vk(0x10),
        "lbuttondown primary, wheel not",
    );

    // --- trigger context ----------------------------------------------------
    let ctx = models::recent_trigger_context(None, None, true);
    check(
        &mut lines,
        "trigger_ax_fallback",
        ctx.is_ax_suspected && ctx.verdict == Verdict::NonEventAction,
        &ctx.summary,
    );
    let rec = EventRecord {
        time_text: "09:05:07.042".to_string(),
        verdict: Verdict::HardwarePass,
        event_name: "LeftDown".to_string(),
        target_name: "ClickPad".to_string(),
        win_point: (10, 20),
        screen_point: (100, 200),
        is_mouse: true,
        key_desc: String::new(),
        source_label: "硬件HID".to_string(),
        source_verdict: "放行(硬件事件)",
        f41: 0,
        f87: 0x1f2a,
        f45: 1,
        f42: 0,
        f7: 0,
        at: std::time::Instant::now(),
    };
    let ctx2 = models::recent_trigger_context(Some((&rec, 0.1)), None, true);
    check(
        &mut lines,
        "trigger_pointer_recent",
        !ctx2.is_ax_suspected && ctx2.verdict == Verdict::HardwarePass,
        &ctx2.summary,
    );
    let ctx3 = models::recent_trigger_context(Some((&rec, 1.5)), None, true);
    check(
        &mut lines,
        "trigger_pointer_stale",
        ctx3.is_ax_suspected,
        &ctx3.summary,
    );

    // --- logger formatting --------------------------------------------------
    let ev_line = logger::format_event_line(&rec);
    check(
        &mut lines,
        "format_event_line",
        ev_line.contains("[✅硬件/放行]") && ev_line.contains("f87=0x1f2a") && ev_line.contains("判定:放行(硬件事件)"),
        &ev_line,
    );
    let sys = logger::format_syslog("09:05:07.042", "测试");
    check(
        &mut lines,
        "format_syslog",
        sys == "09:05:07.042 [ℹ️系统] 测试",
        &sys,
    );
    let lp = logger::resolve_log_path(Some("x.log"), Some("a.log"), Some("b.log"), Some("C:\\L"), None);
    check(
        &mut lines,
        "resolve_log_path_explicit",
        lp == PathBuf::from("x.log"),
        &lp.display().to_string(),
    );
    let lp2 = logger::resolve_log_path(None, None, None, Some("C:\\L"), None);
    check(
        &mut lines,
        "resolve_log_path_localappdata",
        lp2.ends_with("SkyUltra/tester/tester_events.log") || lp2.ends_with("SkyUltra\\tester\\tester_events.log"),
        &lp2.display().to_string(),
    );

    // --- layout / hit testing ----------------------------------------------
    let toggle = layout::toggle_rect().center();
    check(
        &mut lines,
        "hit_test_toggle",
        layout::hit_test(toggle.0, toggle.1) == Hit::ToggleCapture,
        &format!("at={:?}", toggle),
    );
    check(
        &mut lines,
        "hit_test_outside",
        layout::hit_test(-10, -10) == Hit::None,
        "(-10,-10)",
    );
    let pad = layout::pad_grid_rect().center();
    check(
        &mut lines,
        "hit_test_pad",
        matches!(layout::hit_test(pad.0, pad.1), Hit::Pad(..)),
        &format!("at={:?}", pad),
    );
    check(
        &mut lines,
        "identify_target_pad",
        layout::identify_target(pad.0, pad.1) == i18n::TargetKey::ClickPad,
        "ClickPad",
    );
    let edit = layout::edit_rect().center();
    check(
        &mut lines,
        "identify_target_input",
        layout::identify_target(edit.0, edit.1) == i18n::TargetKey::InputField,
        "InputField",
    );
    let send = layout::send_rect().center();
    check(
        &mut lines,
        "identify_target_send",
        layout::identify_target(send.0, send.1) == i18n::TargetKey::SendButton,
        "SendButton",
    );
    let rel = layout::pad_rel(i32::MAX, i32::MIN);
    check(
        &mut lines,
        "pad_rel_clamped",
        rel == (1.0, 0.0),
        &format!("rel={:?}", rel),
    );

    // --- synth owner --------------------------------------------------------
    let now = std::time::Instant::now();
    let owner = SynthOwner {
        label: "SkyUltra".to_string(),
        pid: Some(7),
        expires_at: now + std::time::Duration::from_secs(5),
    };
    let active_now = owner.active(now);
    let expired_later = owner.expired(now + std::time::Duration::from_secs(6));
    check(
        &mut lines,
        "synth_owner_window",
        matches!(active_now, Some(("SkyUltra", Some(7)))) && expired_later,
        &owner.describe(),
    );

    // --- pipe client --------------------------------------------------------
    check(
        &mut lines,
        "valid_pipe_name",
        pipe_client::valid_pipe_name("\\\\.\\pipe\\skyultra-abc")
            && !pipe_client::valid_pipe_name("C:\\pipe\\x")
            && !pipe_client::valid_pipe_name("\\\\.\\pipe\\"),
        "prefix check",
    );
    let req = pipe_client::synth_click_request(123.0, 456.5);
    check(
        &mut lines,
        "synth_request",
        req == "{\"cmd\":\"synth_click\",\"x\":123,\"y\":456.5}",
        &req,
    );
    let sreq = pipe_client::screenshot_request("0,0,10,20");
    check(
        &mut lines,
        "screenshot_request",
        sreq == "{\"cmd\":\"screenshot\",\"rect\":\"0,0,10,20\"}",
        &sreq,
    );
    let sr = pipe_client::parse_synth_reply(
        "{\"ok\":true,\"x\":10,\"y\":20,\"mode\":\"vhid\",\"pid\":7,\"processName\":\"SkyUltra.exe\"}",
    );
    check(
        &mut lines,
        "synth_reply",
        matches!(&sr, Ok(r) if r.ok && r.mode.as_deref() == Some("vhid") && r.owner_name.as_deref() == Some("SkyUltra.exe") && r.owner_pid == Some(7)),
        &format!("{:?}", sr),
    );
    let ssr = pipe_client::parse_screenshot_reply(
        "{\"ok\":true,\"path\":\"C:\\\\a.png\",\"mirror\":1,\"mirrorWindows\":2}",
    );
    check(
        &mut lines,
        "screenshot_reply",
        matches!(&ssr, Ok(r) if r.ok && r.mirror == Some(1) && r.mirror_windows == Some(2)),
        &format!("{:?}", ssr),
    );
    let ssr_err = pipe_client::parse_screenshot_reply("{\"ok\":false,\"error\":\"busy\"}");
    check(
        &mut lines,
        "screenshot_reply_error",
        matches!(&ssr_err, Ok(r) if !r.ok && r.error.as_deref() == Some("busy")),
        &format!("{:?}", ssr_err),
    );

    // --- i18n ---------------------------------------------------------------
    let zh = S::new(Lang::Zh);
    let en = S::new(Lang::En);
    check(
        &mut lines,
        "title_zh_on",
        zh.window_title(true) == "SkyUltraTester [防截屏开启 · sharingType=none]",
        &zh.window_title(true),
    );
    check(
        &mut lines,
        "title_zh_off",
        zh.window_title(false) == "SkyUltraTester [允许截屏 · sharingType=readOnly]",
        &zh.window_title(false),
    );
    check(
        &mut lines,
        "title_en_on",
        en.window_title(true) == "SkyUltraTester [Anti-capture ON · sharingType=none]",
        &en.window_title(true),
    );
    check(
        &mut lines,
        "title_en_off",
        en.window_title(false) == "SkyUltraTester [Capture allowed · sharingType=readOnly]",
        &en.window_title(false),
    );
    check(
        &mut lines,
        "parse_lang_arg",
        i18n::parse_lang_arg("zh") == Some(Lang::Zh)
            && i18n::parse_lang_arg("EN") == Some(Lang::En)
            && i18n::parse_lang_arg("auto") == None,
        "zh/en/auto",
    );
    check(
        &mut lines,
        "resolve_lang",
        resolve_lang(Some(Lang::En), Some("zh"), Some("zh-CN")) == Lang::En
            && resolve_lang(None, Some("zh"), Some("en-US")) == Lang::Zh
            && resolve_lang(None, Some("auto"), Some("zh-CN")) == Lang::Zh
            && resolve_lang(None, None, Some("en-US")) == Lang::En,
        "explicit > setting > locale",
    );

    let passed = lines.iter().all(|l| l.contains("=PASS"));
    (lines, if passed { EXIT_OK } else { EXIT_CHECK_FAILED })
}

fn run_window(cli: &Cli) -> i32 {
    let lock = match InstanceLock::acquire() {
        Ok(Some(l)) => l,
        Ok(None) => {
            if cli.smoke_test {
                emit(
                    &["CHECK single_instance=FAIL already-running".to_string()],
                    cli.out.as_deref(),
                );
                return EXIT_CHECK_FAILED;
            }
            return EXIT_OK;
        }
        Err(e) => {
            if cli.smoke_test {
                emit(
                    &[format!("CHECK single_instance=FAIL {e}")],
                    cli.out.as_deref(),
                );
                return EXIT_CHECK_FAILED;
            }
            eprintln!("SkyUltraTester: {e}");
            return EXIT_USAGE;
        }
    };

    let lang = resolve_ui_lang(cli);
    let log_path = resolve_log(cli);
    let pipe_name = resolve_pipe(cli);
    let parent_pid = cli.parent_pid.filter(|&p| p != 0).unwrap_or(0);
    let cfg = window::WindowConfig {
        lang: i18n::S::new(lang),
        parent_pid,
        pipe_name,
        file_log: logger::FileLog::new(log_path),
        smoke_mode: cli.smoke_test,
    };
    let outcome = window::run(cfg);
    drop(lock);
    if !outcome.smoke_lines.is_empty() {
        emit(&outcome.smoke_lines, cli.out.as_deref());
    }
    outcome.exit_code
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("SkyUltraTester: {e}");
            eprintln!("{}", usage());
            std::process::exit(EXIT_USAGE);
        }
    };
    if cli.help {
        println!("{}", usage());
        std::process::exit(EXIT_OK);
    }
    if cli.self_test {
        let (lines, code) = self_test();
        emit(&lines, cli.out.as_deref());
        std::process::exit(code);
    }
    let code = run_window(&cli);
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parse_args_variants() {
        let c = parse_args(&s(&[
            "--lang=en",
            "--parent-pid",
            "1234",
            "--control-pipe",
            "\\\\.\\pipe\\skyultra-x",
            "--smoke-test",
            "--out",
            "o.txt",
        ]))
        .expect("parse ok");
        assert_eq!(c.lang.as_deref(), Some("en"));
        assert_eq!(c.parent_pid, Some(1234));
        assert_eq!(c.control_pipe.as_deref(), Some("\\\\.\\pipe\\skyultra-x"));
        assert!(c.smoke_test);
        assert!(!c.self_test);
        assert_eq!(c.out.as_deref(), Some("o.txt"));
    }

    #[test]
    fn parse_args_rejects_bad_input() {
        assert!(parse_args(&s(&["--bogus"])).is_err());
        assert!(parse_args(&s(&["--parent-pid", "abc"])).is_err());
        assert!(parse_args(&s(&["--lang"])).is_err());
    }

    #[test]
    fn parse_args_flags() {
        let c = parse_args(&s(&["--self-test", "--help"])).expect("parse ok");
        assert!(c.self_test && c.help && !c.smoke_test);
        assert!(c.parent_pid.is_none());
    }

    #[test]
    fn self_test_all_pass() {
        let (lines, code) = self_test();
        let failed: Vec<&String> = lines.iter().filter(|l| l.contains("=FAIL")).collect();
        assert!(failed.is_empty(), "failed checks: {:?}", failed);
        assert_eq!(code, EXIT_OK);
        assert!(lines.len() >= 30, "expected >=30 checks, got {}", lines.len());
    }
}
