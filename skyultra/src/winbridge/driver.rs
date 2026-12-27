//! WP-D driver install/uninstall launcher (`wb_driver_probe` / `wb_driver_run`).
//!
//! - `wb_driver_probe`: fresh VHID probe serialized to UTF-8 JSON (≤4096 bytes).
//!   Always the single source of truth for "ready" (gap-remediation §5.2 兜底).
//! - `wb_driver_run(kind, args)`: copies the PowerShell command line synchronously
//!   and launches it elevated on a background thread via `ShellExecuteExW`
//!   (`runas`, hidden window). Never blocks the UI thread or Rattle's event loop.
//!   Completion arrives as `EV_DRIVER_RESULT` (kind 27):
//!   `a = (stage << 1) | ok_flag`, `b = code` (exit code, or the Win32 error code
//!   such as 1223 = ERROR_CANCELLED when the UAC prompt is declined, or a
//!   negative sentinel below when the process could not be queried).
//!
//! The scripts write `{ok, stage, exitCode, message, ts}` to `-ResultPath`; this
//! module reads that file back to recover `stage` / `message` for the event and
//! the main log.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::{ffi, log, state, vhid};

pub const DRIVER_KIND_INSTALL: i32 = 1;
pub const DRIVER_KIND_UNINSTALL: i32 = 2;

/// Rattle's probe buffer is 4096 bytes (`bridge.rt::driver_probe`).
pub const PROBE_JSON_CAP: usize = 4096;

/// Background wait for the elevated PowerShell process (gap-remediation §5.2-B).
pub const RESULT_WAIT_TIMEOUT_MS: u32 = 120_000;

pub const DEFAULT_INSTALL_RESULT_PATH: &str = r"C:\ProgramData\SkyUltra\install-result.json";
pub const DEFAULT_UNINSTALL_RESULT_PATH: &str = r"C:\ProgramData\SkyUltra\uninstall-result.json";

/// Stage index 0 = unknown / no result file.
pub const STAGE_UNKNOWN: i32 = 0;

/// UAC declined (`GetLastError()` after `ShellExecuteExW`).
pub const CODE_CANCELED: i32 = ffi::ERROR_CANCELLED as i32; // 1223
/// Negative sentinels for failures that have no process exit code.
pub const CODE_LAUNCH_FAILED: i32 = -1;
pub const CODE_TIMEOUT: i32 = -2;
pub const CODE_QUERY_FAILED: i32 = -3;

const DRIVER_POWERSHELL_EXE: &str = "powershell.exe";
const DRIVER_VERB_RUNAS: &str = "runas";
const MAX_LOG_MESSAGE_CHARS: usize = 400;
const MAX_RESULT_FILE_BYTES: u64 = 64 * 1024;

/// Canonical stage names. `install_vhid.ps1` and `uninstall_vhid.ps1` write
/// exactly these strings into the result file's `stage` field.
const INSTALL_STAGES: [&str; 9] = [
    "unknown",
    "download",
    "verify-archive",
    "extract",
    "verify-binaries",
    "copy",
    "manifest",
    "install-driver",
    "done",
];

const UNINSTALL_STAGES: [&str; 7] = [
    "unknown",
    "stop-process",
    "read-manifest",
    "uninstall-driver",
    "cleanup-files",
    "cleanup-services",
    "done",
];

// ---------------------------------------------------------------------------
// Pure helpers (unit-tested without touching the system)
// ---------------------------------------------------------------------------

pub fn is_valid_kind(kind: i32) -> bool {
    kind == DRIVER_KIND_INSTALL || kind == DRIVER_KIND_UNINSTALL
}

pub fn kind_name(kind: i32) -> &'static str {
    match kind {
        DRIVER_KIND_INSTALL => "install",
        DRIVER_KIND_UNINSTALL => "uninstall",
        _ => "invalid",
    }
}

/// Validates kind + UTF-8 + non-blank command line; returns an owned copy.
pub fn parse_args(kind: i32, args_bytes: &[u8]) -> Result<String, &'static str> {
    if !is_valid_kind(kind) {
        return Err("invalid driver kind");
    }
    if args_bytes.is_empty() {
        return Err("empty arguments");
    }
    let text = std::str::from_utf8(args_bytes).map_err(|_| "arguments are not valid UTF-8")?;
    if text.trim().is_empty() {
        return Err("blank arguments");
    }
    Ok(text.to_string())
}

/// Maps a script `stage` name to the small integer carried in `EV_DRIVER_RESULT`.
pub fn stage_index(kind: i32, name: &str) -> i32 {
    let table: &[&str] = match kind {
        DRIVER_KIND_INSTALL => &INSTALL_STAGES,
        DRIVER_KIND_UNINSTALL => &UNINSTALL_STAGES,
        _ => return STAGE_UNKNOWN,
    };
    let trimmed = name.trim();
    for (idx, known) in table.iter().enumerate() {
        if known.eq_ignore_ascii_case(trimmed) {
            return idx as i32;
        }
    }
    STAGE_UNKNOWN
}

/// `EV_DRIVER_RESULT` packing: `a = (stage << 1) | ok_flag`, `b = code`.
pub fn pack_result(stage_idx: i32, ok: bool, code: i32) -> (i32, i32) {
    let stage = if stage_idx < 0 { STAGE_UNKNOWN } else { stage_idx };
    let ok_bit = if ok { 1 } else { 0 };
    ((stage << 1) | ok_bit, code)
}

/// Whether the run counts as success: exit code 0 and no explicit `"ok": false`.
pub fn is_success(exit_code: i32, result_ok: Option<bool>) -> bool {
    exit_code == 0 && result_ok != Some(false)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultSummary {
    pub ok: Option<bool>,
    pub stage: String,
    pub message: String,
    pub exit_code: Option<i64>,
    pub ts: String,
}

/// Minimal flat-JSON object reader for `{ok, stage, exitCode, message, ts}`.
/// No external crates: hand-scans top-level `"key": value` pairs.
pub fn parse_result_json(json: &str) -> ResultSummary {
    let mut out = ResultSummary::default();
    let bytes = json.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let Some((key, next)) = read_json_string(bytes, i) else { break };
            i = next;
            // find ':' after key
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] != b':' {
                continue;
            }
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            if bytes[i] == b'"' {
                let Some((value, next)) = read_json_string(bytes, i) else { break };
                i = next;
                match key.as_str() {
                    "stage" => out.stage = value,
                    "message" => out.message = value,
                    "ts" => out.ts = value,
                    _ => {}
                }
            } else {
                let start = i;
                while i < bytes.len() && bytes[i] != b',' && bytes[i] != b'}' && bytes[i] != b'\n' {
                    i += 1;
                }
                let token = json[start..i].trim();
                match key.as_str() {
                    "ok" => out.ok = parse_json_bool(token),
                    "exitCode" => out.exit_code = token.parse::<i64>().ok(),
                    _ => {}
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn parse_json_bool(token: &str) -> Option<bool> {
    if token.eq_ignore_ascii_case("true") {
        Some(true)
    } else if token.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// Reads a JSON string starting at the opening quote; decodes the common escapes.
fn read_json_string(bytes: &[u8], start: usize) -> Option<(String, usize)> {
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                let esc = *bytes.get(i)?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'u' => {
                        let hex = std::str::from_utf8(bytes.get(i + 1..i + 5)?).ok()?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        i += 4;
                    }
                    _ => out.push(esc as char),
                }
                i += 1;
            }
            b => {
                // Copy UTF-8 sequences through; non-ASCII bytes are valid in JSON text.
                let ch_len = utf8_len(b);
                let end = (i + ch_len).min(bytes.len());
                match std::str::from_utf8(&bytes[i..end]) {
                    Ok(s) => out.push_str(s),
                    Err(_) => out.push('\u{FFFD}'),
                }
                i = end;
            }
        }
    }
    None
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else if first >> 3 == 0b11110 {
        4
    } else {
        1
    }
}

/// Extracts the value of `-ResultPath` from a PowerShell command line
/// (case-insensitive; quoted or unquoted value).
pub fn extract_result_path(args: &str) -> Option<String> {
    let lower = args.to_ascii_lowercase();
    let needle = "-resultpath";
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(needle) {
        let at = search_from + rel;
        search_from = at + needle.len();
        // must be preceded by a boundary (start or whitespace/quote)
        let prev_ok = at == 0 || {
            let p = lower.as_bytes()[at - 1];
            p.is_ascii_whitespace() || p == b'"' || p == b'\''
        };
        if !prev_ok {
            continue;
        }
        let rest = &args[search_from..];
        // next char must be whitespace, quote, or ':' (PowerShell `-ResultPath:...`) — normally whitespace
        let trimmed_rest = rest.trim_start();
        if trimmed_rest.is_empty() && rest.is_empty() {
            return None;
        }
        let leading_ws = rest.len() - trimmed_rest.len();
        if leading_ws == 0 {
            // e.g. "-ResultPathFoo" is a different parameter name
            continue;
        }
        let value_src = trimmed_rest;
        let value = if let Some(stripped) = value_src.strip_prefix('"') {
            let end = stripped.find('"')?;
            &stripped[..end]
        } else if let Some(stripped) = value_src.strip_prefix('\'') {
            let end = stripped.find('\'')?;
            &stripped[..end]
        } else {
            let end = value_src
                .find(|c: char| c.is_ascii_whitespace())
                .unwrap_or(value_src.len());
            &value_src[..end]
        };
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        return Some(value.to_string());
    }
    None
}

/// Makes an arbitrary script message safe for a single log line.
pub fn sanitize_message(raw: &str) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    for ch in raw.chars() {
        if count >= MAX_LOG_MESSAGE_CHARS {
            out.push_str("...");
            break;
        }
        let c = if ch == '\r' || ch == '\n' || ch == '\t' || (ch as u32) < 0x20 {
            ' '
        } else {
            ch
        };
        out.push(c);
        count += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Copies probe JSON bytes into a caller buffer. Returns byte count or -1.
pub fn write_probe_bytes(json: &str, out: *mut u8, cap: usize) -> i32 {
    if out.is_null() || cap == 0 {
        return -1;
    }
    let bytes = json.as_bytes();
    if bytes.len() > cap {
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    }
    bytes.len() as i32
}

// ---------------------------------------------------------------------------
// Public entry points (called from lib.rs)
// ---------------------------------------------------------------------------

/// Fresh probe JSON, written into `out` (capacity `cap` bytes). Returns the
/// UTF-8 byte count, or -1 on null/too-small buffer.
pub fn probe_into(out: *mut u8, cap: usize) -> i32 {
    if out.is_null() || cap == 0 {
        return -1;
    }
    let json = vhid::fresh_probe().to_json();
    let n = write_probe_bytes(&json, out, cap);
    if n < 0 {
        log::log_line(&format!(
            "driver-probe: buffer too small (cap={}, need={})",
            cap,
            json.len()
        ));
    }
    n
}

/// Validates + copies `args_bytes`, then launches the elevated script on a
/// background thread. 0 = queued, -1 = rejected / spawn failed.
pub fn run(kind: i32, args_bytes: &[u8]) -> i32 {
    let args = match parse_args(kind, args_bytes) {
        Ok(a) => a,
        Err(reason) => {
            log::log_line(&format!(
                "driver-run: rejected kind={} len={} ({})",
                kind,
                args_bytes.len(),
                reason
            ));
            return -1;
        }
    };
    let thread_name = format!("skyultra-driver-{}", kind_name(kind));
    match std::thread::Builder::new()
        .name(thread_name)
        .spawn(move || run_thread(kind, args))
    {
        Ok(_) => {
            log::log_line(&format!("driver-run: queued kind={}", kind_name(kind)));
            0
        }
        Err(e) => {
            log::log_line(&format!(
                "driver-run: spawn thread failed kind={}: {}",
                kind_name(kind),
                e
            ));
            -1
        }
    }
}

/// Serializes driver launches so two elevated prompts cannot race each other.
static LAUNCH_LOCK_HELD: AtomicBool = AtomicBool::new(false);

struct LaunchGuard;

impl Drop for LaunchGuard {
    fn drop(&mut self) {
        LAUNCH_LOCK_HELD.store(false, Ordering::Release);
    }
}

fn acquire_launch_guard() -> Option<LaunchGuard> {
    if LAUNCH_LOCK_HELD
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        Some(LaunchGuard)
    } else {
        None
    }
}

fn run_thread(kind: i32, args: String) {
    let Some(_guard) = acquire_launch_guard() else {
        log::log_line(&format!(
            "driver-run: kind={} rejected because another driver operation is still in progress",
            kind_name(kind)
        ));
        push_result(kind, false, CODE_LAUNCH_FAILED, STAGE_UNKNOWN, "another driver operation is already running");
        return;
    };

    let result_path = extract_result_path(&args);
    clear_stale_result(result_path.as_deref());

    let verb = ffi::wide(DRIVER_VERB_RUNAS);
    let file = ffi::wide(DRIVER_POWERSHELL_EXE);
    let params = ffi::wide(&args);
    let mut sei = ffi::SHELLEXECUTEINFOW::default();
    sei.fMask = ffi::SEE_MASK_NOCLOSEPROCESS | ffi::SEE_MASK_FLAG_NO_UI;
    sei.hwnd = 0;
    sei.lpVerb = verb.as_ptr();
    sei.lpFile = file.as_ptr();
    sei.lpParameters = params.as_ptr();
    sei.lpDirectory = std::ptr::null();
    sei.nShow = ffi::SW_HIDE;

    let launched = unsafe { ffi::ShellExecuteExW(&mut sei) };
    if launched == 0 {
        let err = unsafe { ffi::GetLastError() };
        let code = err as i32;
        let message = if err == ffi::ERROR_CANCELLED {
            "UAC prompt canceled by user"
        } else {
            "ShellExecuteExW failed"
        };
        log::log_line(&format!(
            "driver-run: kind={} launch failed err={} ({})",
            kind_name(kind),
            err,
            message
        ));
        push_result(kind, false, code, STAGE_UNKNOWN, message);
        return;
    }

    let process = sei.hProcess;
    if process == 0 {
        log::log_line(&format!(
            "driver-run: kind={} ShellExecuteExW returned no process handle",
            kind_name(kind)
        ));
        push_result(kind, false, CODE_LAUNCH_FAILED, STAGE_UNKNOWN, "no process handle returned");
        return;
    }

    let waited = unsafe { ffi::WaitForSingleObject(process, RESULT_WAIT_TIMEOUT_MS) };
    if waited == ffi::WAIT_TIMEOUT {
        unsafe { ffi::CloseHandle(process) };
        log::log_line(&format!(
            "driver-run: kind={} timed out after {} ms",
            kind_name(kind),
            RESULT_WAIT_TIMEOUT_MS
        ));
        push_result(kind, false, CODE_TIMEOUT, STAGE_UNKNOWN, "driver script timed out");
        return;
    }

    let mut raw_exit: ffi::DWORD = 0;
    let queried = unsafe { ffi::GetExitCodeProcess(process, &mut raw_exit) };
    unsafe { ffi::CloseHandle(process) };
    if queried == 0 {
        log::log_line(&format!(
            "driver-run: kind={} GetExitCodeProcess failed err={}",
            kind_name(kind),
            unsafe { ffi::GetLastError() }
        ));
        push_result(kind, false, CODE_QUERY_FAILED, STAGE_UNKNOWN, "could not query exit code");
        return;
    }

    let exit_code = raw_exit as i32;
    let summary = read_result_summary(result_path.as_deref());
    let ok = is_success(exit_code, summary.ok);
    let stage_idx = if summary.stage.trim().is_empty() {
        STAGE_UNKNOWN
    } else {
        stage_index(kind, &summary.stage)
    };
    let safe_message = sanitize_message(&summary.message);
    log::log_line(&format!(
        "driver-run: kind={} exit={} ok={} stage={}({}) message=\"{}\"",
        kind_name(kind),
        exit_code,
        ok,
        if stage_idx == STAGE_UNKNOWN { "unknown" } else { summary.stage.trim() },
        stage_idx,
        safe_message
    ));
    push_result(kind, ok, exit_code, stage_idx, &safe_message);
}

fn clear_stale_result(path: Option<&str>) {
    let Some(p) = path else { return };
    match std::fs::remove_file(p) {
        Ok(_) => log::log_line(&format!("driver-run: removed stale result file {}", p)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::log_line(&format!(
            "driver-run: could not remove stale result file {}: {}",
            p, e
        )),
    }
}

fn read_result_summary(path: Option<&str>) -> ResultSummary {
    let Some(p) = path else { return ResultSummary::default() };
    match std::fs::metadata(p) {
        Ok(meta) if meta.len() > MAX_RESULT_FILE_BYTES => {
            log::log_line(&format!(
                "driver-run: result file {} too large ({} bytes); ignored",
                p,
                meta.len()
            ));
            return ResultSummary::default();
        }
        Ok(_) => {}
        Err(_) => return ResultSummary::default(),
    }
    match std::fs::read_to_string(p) {
        Ok(text) => parse_result_json(&text),
        Err(e) => {
            log::log_line(&format!("driver-run: could not read result file {}: {}", p, e));
            ResultSummary::default()
        }
    }
}

fn push_result(kind: i32, ok: bool, code: i32, stage_idx: i32, _message: &str) {
    let (a, b) = pack_result(stage_idx, ok, code);
    let _ = kind;
    state::push_event(state::EV_DRIVER_RESULT, a, b);
}

// ---------------------------------------------------------------------------
// Tests (all offline; no ShellExecuteExW / no real script execution)
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_stage_index_install_table() {
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "download"), 1);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "verify-archive"), 2);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "extract"), 3);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "verify-binaries"), 4);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "copy"), 5);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "manifest"), 6);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "install-driver"), 7);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "done"), 8);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "  DONE  "), 8);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "bogus"), STAGE_UNKNOWN);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, ""), STAGE_UNKNOWN);
    }

    #[test]
    fn driver_stage_index_uninstall_table() {
        assert_eq!(stage_index(DRIVER_KIND_UNINSTALL, "stop-process"), 1);
        assert_eq!(stage_index(DRIVER_KIND_UNINSTALL, "read-manifest"), 2);
        assert_eq!(stage_index(DRIVER_KIND_UNINSTALL, "uninstall-driver"), 3);
        assert_eq!(stage_index(DRIVER_KIND_UNINSTALL, "cleanup-files"), 4);
        assert_eq!(stage_index(DRIVER_KIND_UNINSTALL, "cleanup-services"), 5);
        assert_eq!(stage_index(DRIVER_KIND_UNINSTALL, "done"), 6);
        // install-only stage is unknown for uninstall and vice versa
        assert_eq!(stage_index(DRIVER_KIND_UNINSTALL, "verify-archive"), STAGE_UNKNOWN);
        assert_eq!(stage_index(DRIVER_KIND_INSTALL, "stop-process"), STAGE_UNKNOWN);
        assert_eq!(stage_index(99, "done"), STAGE_UNKNOWN);
    }

    #[test]
    fn driver_pack_result_layout() {
        assert_eq!(pack_result(8, true, 0), (17, 0));
        assert_eq!(pack_result(8, false, 1), (16, 1));
        assert_eq!(pack_result(0, false, 1223), (0, 1223));
        assert_eq!(pack_result(0, true, 0), (1, 0));
        assert_eq!(pack_result(3, false, CODE_TIMEOUT), (6, -2));
        assert_eq!(pack_result(-5, false, 1), (0, 1));
        // a encodes stage<<1|ok: decode back
        let (a, b) = pack_result(7, true, 0);
        assert_eq!((a >> 1, a & 1, b), (7, 1, 0));
    }

    #[test]
    fn driver_parse_result_json_success() {
        let text = r#"{"ok":true,"stage":"done","exitCode":0,"message":"SHA-256 verified: ABC","ts":"2026-12-27T04:00:00Z"}"#;
        let s = parse_result_json(text);
        assert_eq!(s.ok, Some(true));
        assert_eq!(s.stage, "done");
        assert_eq!(s.exit_code, Some(0));
        assert_eq!(s.message, "SHA-256 verified: ABC");
        assert_eq!(s.ts, "2026-12-27T04:00:00Z");
    }

    #[test]
    fn driver_parse_result_json_escapes() {
        let text = r#"{"ok":false,"stage":"verify-archive","exitCode":1,"message":"bad \"hash\"\npath C:\\x\\y","ts":"t"}"#;
        let s = parse_result_json(text);
        assert_eq!(s.ok, Some(false));
        assert_eq!(s.stage, "verify-archive");
        assert_eq!(s.exit_code, Some(1));
        assert_eq!(s.message, "bad \"hash\"\npath C:\\x\\y");
    }

    #[test]
    fn driver_parse_result_json_unicode_and_garbage() {
        let text = "{\"message\":\"哈希校验失败\",\"stage\":\"verify-archive\",\"ok\":false,\"exitCode\": 1}";
        let s = parse_result_json(text);
        assert_eq!(s.message, "哈希校验失败");
        assert_eq!(s.stage, "verify-archive");
        assert_eq!(s.ok, Some(false));

        for garbage in ["", "not json", "{}", "[]", "null", "{\"unterminated"] {
            let g = parse_result_json(garbage);
            assert_eq!(g, ResultSummary::default(), "garbage={:?}", garbage);
        }
    }

    #[test]
    fn driver_parse_result_json_key_order_and_extra_fields() {
        let text = r#"{"extra":{"a":1},"exitCode":0,"stage":"copy","ok":true,"message":"m","ts":"t"}"#;
        let s = parse_result_json(text);
        assert_eq!(s.stage, "copy");
        assert_eq!(s.ok, Some(true));
        assert_eq!(s.exit_code, Some(0));
        assert_eq!(s.message, "m");
    }

    #[test]
    fn driver_extract_result_path_quoted_and_unquoted() {
        let a = r#"-NoProfile -File "C:\a b\install_vhid.ps1" -ExpectedSha256 AB -ResultPath "C:\ProgramData\SkyUltra\install-result.json""#;
        assert_eq!(
            extract_result_path(a),
            Some(r"C:\ProgramData\SkyUltra\install-result.json".to_string())
        );
        let b = "-NoProfile -File x.ps1 -resultpath /tmp/r.json -Other 1";
        assert_eq!(extract_result_path(b), Some("/tmp/r.json".to_string()));
        let c = "-NoProfile -File x.ps1 -ResultPath 'C:\\p\\r.json'";
        assert_eq!(extract_result_path(c), Some(r"C:\p\r.json".to_string()));
    }

    #[test]
    fn driver_extract_result_path_missing_or_empty() {
        assert_eq!(extract_result_path(""), None);
        assert_eq!(extract_result_path("-NoProfile -File x.ps1"), None);
        assert_eq!(extract_result_path("-ResultPath"), None);
        assert_eq!(extract_result_path("-ResultPath \"\""), None);
        assert_eq!(extract_result_path("-ResultPathFoo x"), None);
        assert_eq!(extract_result_path("-ResultPathx \"C:\\r.json\""), None);
    }

    #[test]
    fn driver_parse_args_validation() {
        assert_eq!(parse_args(1, b"-NoProfile").unwrap(), "-NoProfile");
        assert_eq!(parse_args(2, b"-File x").unwrap(), "-File x");
        assert!(parse_args(0, b"-x").is_err());
        assert!(parse_args(3, b"-x").is_err());
        assert!(parse_args(1, b"").is_err());
        assert!(parse_args(1, b"   ").is_err());
        assert!(parse_args(1, &[0xff, 0xfe]).is_err());
    }

    #[test]
    fn driver_is_success_rules() {
        assert!(is_success(0, None));
        assert!(is_success(0, Some(true)));
        assert!(!is_success(0, Some(false)));
        assert!(!is_success(1, None));
        assert!(!is_success(1, Some(true)));
        assert!(!is_success(1223, None));
    }

    #[test]
    fn driver_sanitize_message_rules() {
        assert_eq!(sanitize_message("a\r\nb\tc\u{0007}d"), "a b c d");
        assert_eq!(sanitize_message("  many   spaces  "), "many spaces");
        assert_eq!(sanitize_message(""), "");
        let long = "x".repeat(MAX_LOG_MESSAGE_CHARS + 50);
        let s = sanitize_message(&long);
        assert!(s.len() <= MAX_LOG_MESSAGE_CHARS + 3);
        assert!(s.ends_with("..."));
        let cjk = "汉".repeat(MAX_LOG_MESSAGE_CHARS + 10);
        let s = sanitize_message(&cjk);
        assert!(s.chars().count() <= MAX_LOG_MESSAGE_CHARS + 3);
    }

    #[test]
    fn driver_write_probe_bytes_bounds() {
        let json = "{\"installed\":false}";
        let mut buf = [0u8; 64];
        assert_eq!(write_probe_bytes(json, std::ptr::null_mut(), 64), -1);
        assert_eq!(write_probe_bytes(json, buf.as_mut_ptr(), 0), -1);
        assert_eq!(write_probe_bytes(json, buf.as_mut_ptr(), 4), -1);
        let n = write_probe_bytes(json, buf.as_mut_ptr(), buf.len());
        assert_eq!(n as usize, json.len());
        assert_eq!(&buf[..n as usize], json.as_bytes());
    }

    #[test]
    fn driver_probe_into_null_is_minus_one() {
        assert_eq!(probe_into(std::ptr::null_mut(), 4096), -1);
        let mut buf = [0u8; 8];
        assert_eq!(probe_into(buf.as_mut_ptr(), 0), -1);
    }

    #[test]
    fn driver_error_codes_are_distinct_and_nonzero() {
        assert_eq!(CODE_CANCELED, 1223);
        assert_eq!(CODE_LAUNCH_FAILED, -1);
        assert_eq!(CODE_TIMEOUT, -2);
        assert_eq!(CODE_QUERY_FAILED, -3);
        assert_eq!(STAGE_UNKNOWN, 0);
        assert!(is_valid_kind(DRIVER_KIND_INSTALL) && is_valid_kind(DRIVER_KIND_UNINSTALL));
        assert!(!is_valid_kind(0) && !is_valid_kind(5));
    }
}
