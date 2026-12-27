//! Windows named-pipe client for the SkyUltra control protocol.
//!
//! Protocol (docs/spec/03-control-api.md §9): a single-line UTF-8 JSON request
//! terminated by `\n`, answered with a single-line JSON response plus `\n`
//! over the pipe `\\.\pipe\skyultra-<uuid>`.

use crate::ffi;
use crate::json::{self, Json};
use std::time::{Duration, Instant};

pub const PIPE_PREFIX: &str = "\\\\.\\pipe\\";
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const FILE_GENERIC_READ_WRITE: u32 = 0xC000_0000;
const OPEN_EXISTING: u32 = 3;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PIPE_BUSY: u32 = 231;
const ERROR_BROKEN_PIPE: u32 = 109;
const ERROR_PIPE_NOT_CONNECTED: u32 = 233;

/// A valid pipe name must start with `\\.\pipe\`, have a non-empty suffix and
/// must not exceed the Win32 pipe name limit.
pub fn valid_pipe_name(name: &str) -> bool {
    let t = name.trim();
    t.starts_with(PIPE_PREFIX)
        && t.len() > PIPE_PREFIX.len()
        && t.len() <= 255
        && !t.contains('\0')
        && !t.contains('\n')
        && !t.contains('\r')
        && !t[PIPE_PREFIX.len()..].contains(['\\', '/'])
}

/// Choose the pipe path: explicit CLI arg, `SKYULTRA_CONTROL_PIPE` env var, then
/// the registry value `HKCU\Software\SkyUltra\ControlPipePath`.
pub fn discover_pipe(
    explicit: Option<&str>,
    env: Option<&str>,
    reg: Option<&str>,
) -> Option<String> {
    for cand in [explicit, env, reg] {
        if let Some(c) = cand {
            let t = c.trim();
            if valid_pipe_name(t) {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// Read the control pipe path from the registry (HKCU).
pub fn read_reg_pipe() -> Option<String> {
    ffi::reg_read_hkcu_string("Software\\SkyUltra", "ControlPipePath")
}

pub fn synth_click_request(x: f64, y: f64) -> String {
    json::obj_from_raw(&[
        ("cmd", json::quote("synth_click")),
        ("x", format!("{}", json_num(x))),
        ("y", format!("{}", json_num(y))),
    ])
}

pub fn screenshot_request(rect: &str) -> String {
    json::obj_from_raw(&[("cmd", json::quote("screenshot")), ("rect", json::quote(rect))])
}

fn json_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}

/// Open the pipe (retrying while it is busy / not yet created until the
/// deadline), write `request` + `\n`, then read until a newline arrives or the
/// deadline expires. Returns the trimmed response line.
pub fn send_command(pipe_name: &str, request: &str, timeout_ms: u32) -> Result<String, String> {
    if !valid_pipe_name(pipe_name) {
        return Err(format!("invalid pipe name: {}", pipe_name));
    }
    if request.contains('\n') || request.contains('\r') {
        return Err("request must be a single line".to_string());
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
    let wide = ffi::to_wide(pipe_name.trim());

    let handle = unsafe { open_with_retry(&wide, deadline)? };

    let result = (|| -> Result<String, String> {
        let mut payload = request.as_bytes().to_vec();
        payload.push(b'\n');
        write_all(handle, &payload)?;
        read_line(handle, deadline)
    })();

    unsafe {
        ffi::CloseHandle(handle);
    }
    result
}

unsafe fn open_with_retry(wide: &[u16], deadline: Instant) -> Result<ffi::Handle, String> {
    loop {
        let h = ffi::CreateFileW(
            wide.as_ptr(),
            FILE_GENERIC_READ_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            0,
        );
        if h != ffi::INVALID_HANDLE_VALUE {
            return Ok(h);
        }
        let err = ffi::GetLastError();
        if err != ERROR_FILE_NOT_FOUND && err != ERROR_PIPE_BUSY {
            return Err(format!("CreateFileW({}) failed: error {}", wide_len_text(wide), err));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(format!("pipe not available (error {})", err));
        }
        let remain = deadline.duration_since(now).as_millis().min(100) as u32;
        ffi::WaitNamedPipeW(wide.as_ptr(), remain.max(1));
    }
}

fn wide_len_text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn write_all(handle: ffi::Handle, data: &[u8]) -> Result<(), String> {
    let mut written: u32 = 0;
    let ok = unsafe {
        ffi::WriteFile(
            handle,
            data.as_ptr() as *const _,
            data.len() as u32,
            &mut written,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(format!("WriteFile failed: error {}", unsafe { ffi::GetLastError() }));
    }
    if written as usize != data.len() {
        return Err(format!("short write {}/{}", written, data.len()));
    }
    Ok(())
}

fn read_line(handle: ffi::Handle, deadline: Instant) -> Result<String, String> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let mut avail: u32 = 0;
        let peek = unsafe {
            ffi::PeekNamedPipe(
                handle,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut avail,
                std::ptr::null_mut(),
            )
        };
        if peek == 0 {
            let err = unsafe { ffi::GetLastError() };
            if matches!(err, ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED) && !buf.is_empty() {
                break;
            }
            if err == ERROR_BROKEN_PIPE || err == ERROR_PIPE_NOT_CONNECTED {
                return Err(format!("pipe closed before response (error {})", err));
            }
            return Err(format!("PeekNamedPipe failed: error {}", err));
        }
        if avail > 0 {
            let want = (avail as usize).min(chunk.len());
            let mut got: u32 = 0;
            let ok = unsafe {
                ffi::ReadFile(
                    handle,
                    chunk.as_mut_ptr() as *mut _,
                    want as u32,
                    &mut got,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(format!("ReadFile failed: error {}", unsafe { ffi::GetLastError() }));
            }
            if got > 0 {
                buf.extend_from_slice(&chunk[..got as usize]);
                if buf.len() > MAX_RESPONSE_BYTES {
                    return Err("response too large".to_string());
                }
                if let Some(pos) = buf.iter().position(|&b| b == b'\n' || b == b'\r') {
                    // If the terminator is '\r' wait briefly for the '\n'? A
                    // single-line protocol makes the first EOL the end.
                    buf.truncate(pos);
                    break;
                }
            }
        } else {
            if !buf.is_empty() && Instant::now() >= deadline {
                break;
            }
            if Instant::now() >= deadline {
                return Err("timed out waiting for pipe response".to_string());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    String::from_utf8(buf).map_err(|_| "response is not valid UTF-8".to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenshotReply {
    pub ok: bool,
    pub error: Option<String>,
    pub path: Option<String>,
    pub mirror: Option<i64>,
    pub mirror_windows: Option<i64>,
}

pub fn parse_screenshot_reply(body: &str) -> Result<ScreenshotReply, String> {
    let v = json::parse(body.trim()).map_err(|e| format!("invalid JSON reply: {}", e))?;
    let ok = v
        .get("ok")
        .and_then(Json::as_bool)
        .ok_or_else(|| "reply missing boolean 'ok'".to_string())?;
    let error = v.get("error").and_then(Json::as_str).map(|s| s.to_string());
    let path = v.get("path").and_then(Json::as_str).map(|s| s.to_string());
    let mirror = v.get("mirror").and_then(Json::as_i64);
    let mirror_windows = v.get("mirrorWindows").and_then(Json::as_i64);
    Ok(ScreenshotReply { ok, error, path, mirror, mirror_windows })
}

#[derive(Clone, Debug, PartialEq)]
pub struct SynthReply {
    pub ok: bool,
    pub error: Option<String>,
    pub mode: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Source process identity when the pipe server reports it (G-22).
    pub owner_name: Option<String>,
    pub owner_pid: Option<i64>,
}

pub fn parse_synth_reply(body: &str) -> Result<SynthReply, String> {
    let v = json::parse(body.trim()).map_err(|e| format!("invalid JSON reply: {}", e))?;
    let ok = v
        .get("ok")
        .and_then(Json::as_bool)
        .ok_or_else(|| "reply missing boolean 'ok'".to_string())?;
    let error = v.get("error").and_then(Json::as_str).map(|s| s.to_string());
    let mode = v.get("mode").and_then(Json::as_str).map(|s| s.to_string());
    let x = v.get("x").and_then(Json::as_f64);
    let y = v.get("y").and_then(Json::as_f64);
    let owner_name = v
        .get("processName")
        .and_then(Json::as_str)
        .or_else(|| v.get("process").and_then(Json::as_str))
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());
    let owner_pid = v
        .get("sourcePid")
        .and_then(Json::as_i64_loose)
        .or_else(|| v.get("pid").and_then(Json::as_i64_loose));
    Ok(SynthReply { ok, error, mode, x, y, owner_name, owner_pid })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_pipe_names() {
        assert!(valid_pipe_name("\\\\.\\pipe\\skyultra-abc123"));
        assert!(valid_pipe_name("  \\\\.\\pipe\\skyultra-abc123  "));
        assert!(!valid_pipe_name("\\\\.\\pipe\\"));
        assert!(!valid_pipe_name("skyultra-abc"));
        assert!(!valid_pipe_name("\\\\.\\pipe\\a\\b"));
        assert!(!valid_pipe_name("\\\\.\\pipe\\bad\nname"));
        let long = format!("\\\\.\\pipe\\{}", "x".repeat(260));
        assert!(!valid_pipe_name(&long));
    }

    #[test]
    fn discovery_priority() {
        assert_eq!(
            discover_pipe(Some("\\\\.\\pipe\\a"), Some("\\\\.\\pipe\\b"), Some("\\\\.\\pipe\\c")),
            Some("\\\\.\\pipe\\a".to_string())
        );
        assert_eq!(
            discover_pipe(Some("bad"), Some("\\\\.\\pipe\\b"), Some("\\\\.\\pipe\\c")),
            Some("\\\\.\\pipe\\b".to_string())
        );
        assert_eq!(
            discover_pipe(None, Some("  "), Some("\\\\.\\pipe\\c")),
            Some("\\\\.\\pipe\\c".to_string())
        );
        assert_eq!(discover_pipe(None, None, Some("nope")), None);
    }

    #[test]
    fn request_builders() {
        assert_eq!(synth_click_request(640.0, 420.5), r#"{"cmd":"synth_click","x":640,"y":420.5}"#);
        assert_eq!(screenshot_request("10,20,300,200"), r#"{"cmd":"screenshot","rect":"10,20,300,200"}"#);
    }

    #[test]
    fn parses_screenshot_replies() {
        let r = parse_screenshot_reply(
            r#"{"ok":true,"path":"C:\\Temp\\shot-abc.png","mirror":1,"mirrorWindows":2}"#,
        )
        .unwrap();
        assert!(r.ok);
        assert_eq!(r.path.as_deref(), Some("C:\\Temp\\shot-abc.png"));
        assert_eq!(r.mirror, Some(1));
        assert_eq!(r.mirror_windows, Some(2));
        let f = parse_screenshot_reply(r#"{"ok":false,"error":"invalid rect format"}"#).unwrap();
        assert!(!f.ok);
        assert_eq!(f.error.as_deref(), Some("invalid rect format"));
        assert!(parse_screenshot_reply("not json").is_err());
        assert!(parse_screenshot_reply(r#"{"path":"x"}"#).is_err());
    }

    #[test]
    fn parses_synth_replies() {
        let r = parse_synth_reply(r#"{"ok":true,"pid":12345,"mode":"vhid","prerequisitesReady":1}"#).unwrap();
        assert!(r.ok);
        assert_eq!(r.mode.as_deref(), Some("vhid"));
        assert_eq!(r.owner_pid, Some(12345));

        let g22 = parse_synth_reply(
            r#"{"ok":true,"x":10,"y":20,"mode":"off","pid":9,"sourcePid":777,"process":"skyultra.exe","processName":"SkyUltra"}"#,
        )
        .unwrap();
        assert_eq!(g22.owner_name.as_deref(), Some("SkyUltra"));
        assert_eq!(g22.owner_pid, Some(777));
        assert_eq!(g22.x, Some(10.0));

        let bad = parse_synth_reply(r#"{"ok":false,"error":"missing numeric x/y"}"#).unwrap();
        assert!(!bad.ok);
        assert_eq!(bad.error.as_deref(), Some("missing numeric x/y"));
    }

    #[test]
    fn send_command_rejects_bad_input() {
        assert!(send_command("not-a-pipe", "{}", 50).is_err());
        assert!(send_command("\\\\.\\pipe\\x", "{\n}", 50).is_err());
    }

    #[test]
    fn send_command_times_out_on_missing_pipe() {
        let name = format!("\\\\.\\pipe\\skyultra-nonexistent-{}", std::process::id());
        let start = Instant::now();
        let err = send_command(&name, r#"{"cmd":"status"}"#, 120).unwrap_err();
        assert!(err.contains("pipe not available"), "unexpected error: {}", err);
        assert!(start.elapsed() >= Duration::from_millis(100));
    }
}
