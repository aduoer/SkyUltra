//! WP-C: control named pipe server + helper exports for `cmd.rt`.
//!
//! The server listens on `\\.\pipe\skyultra-<uuid>` (name supplied by Rattle via
//! `wb_pipe_start`). The DACL is built from an SDDL string that grants full
//! access to SYSTEM and the current user SID only, and `PIPE_REJECT_REMOTE_CLIENTS`
//! keeps remote callers out. Each connected client gets a worker thread that
//! reads one JSON line (<= 65536 bytes), hands it to the Rattle event loop via
//! `EV_CMD_REQUEST`, and writes back one JSON line from `wb_cmd_reply`
//! (3 s timeout in the DLL, G-31).
//!
//! Also hosts the Win32 helpers used by `cmd.rt`: current PID, `inspect_windows`
//! JSON, the status `compat` string, the screenshot reply and registry value
//! deletion.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::ffi;
use crate::log;
use crate::mirror;
use crate::state;

/// Maximum accepted request line (bytes, excluding the terminating newline).
const MAX_REQUEST: usize = 65536;
/// How long the DLL waits for Rattle to hand back a reply (G-31).
const REPLY_TIMEOUT_MS: u64 = 3000;

struct Slot {
    request: Option<String>,
    taken: bool,
    tx: SyncSender<Vec<u8>>,
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static NEXT_CLIENT: AtomicI32 = AtomicI32::new(1);
static NAME: Mutex<Option<String>> = Mutex::new(None);
static ACCEPT: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static SLOTS: OnceLock<Mutex<HashMap<i32, Slot>>> = OnceLock::new();

fn slots() -> &'static Mutex<HashMap<i32, Slot>> {
    SLOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

fn valid_pipe_name(name: &str) -> bool {
    if !name.starts_with("\\\\.\\pipe\\") {
        return false;
    }
    let rest = &name[9..];
    if rest.is_empty() || rest.len() > 200 {
        return false;
    }
    !rest
        .chars()
        .any(|c| c == '\\' || c == '/' || (c as u32) < 0x20)
}

// ---------------------------------------------------------------------------
// Security descriptor: D:(A;;FA;;;SY)(A;;FA;;;<UserSid>)
// ---------------------------------------------------------------------------

fn current_user_sid() -> Option<String> {
    unsafe {
        let mut tok: ffi::HANDLE = 0;
        if ffi::OpenProcessToken(-1isize as ffi::HANDLE, ffi::TOKEN_QUERY, &mut tok) == 0
            || tok == 0
        {
            return None;
        }
        let mut len: u32 = 0;
        ffi::GetTokenInformation(
            tok,
            ffi::TOKEN_USER_CLASS,
            std::ptr::null_mut(),
            0,
            &mut len,
        );
        if len == 0 {
            ffi::CloseHandle(tok);
            return None;
        }
        let words = (len as usize + 7) / 8;
        let mut buf: Vec<u64> = vec![0u64; words];
        let ok = ffi::GetTokenInformation(
            tok,
            ffi::TOKEN_USER_CLASS,
            buf.as_mut_ptr() as *mut c_void,
            len,
            &mut len,
        );
        ffi::CloseHandle(tok);
        if ok == 0 {
            return None;
        }
        let tu = &*(buf.as_ptr() as *const ffi::TOKEN_USER);
        let mut s: *mut u16 = std::ptr::null_mut();
        if ffi::ConvertSidToStringSidW(tu.User.Sid, &mut s) == 0 || s.is_null() {
            return None;
        }
        let mut n = 0usize;
        while *s.add(n) != 0 {
            n += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        ffi::LocalFree(s as *mut c_void);
        if sid.is_empty() {
            None
        } else {
            Some(sid)
        }
    }
}

/// Build a self-relative security descriptor from SDDL; caller frees with
/// `LocalFree`. Returns the raw pointer (0 on failure).
fn make_sd(sid: &str) -> usize {
    let sddl = format!("D:(A;;FA;;;SY)(A;;FA;;;{})", sid);
    unsafe {
        let w = ffi::wide(&sddl);
        let mut sd: *mut c_void = std::ptr::null_mut();
        let mut size: u32 = 0;
        if ffi::ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w.as_ptr(),
            ffi::SDDL_REVISION_1,
            &mut sd,
            &mut size,
        ) == 0
            || sd.is_null()
        {
            return 0;
        }
        sd as usize
    }
}

fn create_instance(name_wide: &[u16], sd: usize) -> ffi::HANDLE {
    let mut sa = ffi::SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<ffi::SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd as *mut c_void,
        bInheritHandle: 0,
    };
    unsafe {
        ffi::CreateNamedPipeW(
            name_wide.as_ptr(),
            ffi::PIPE_ACCESS_DUPLEX,
            ffi::PIPE_TYPE_BYTE
                | ffi::PIPE_READMODE_BYTE
                | ffi::PIPE_WAIT
                | ffi::PIPE_REJECT_REMOTE_CLIENTS,
            ffi::PIPE_UNLIMITED_INSTANCES,
            8192,
            8192,
            0,
            &mut sa as *mut ffi::SECURITY_ATTRIBUTES as *mut c_void,
        )
    }
}

fn handle_ok(h: ffi::HANDLE) -> bool {
    h != 0 && h != -1isize
}

// ---------------------------------------------------------------------------
// Server lifecycle
// ---------------------------------------------------------------------------

/// Start the control pipe server. `bridge` is validated/logged only: the
/// virtual-HID bridge pipe is not served by this worker.
pub fn start(ctrl: &str, bridge: &str) -> i32 {
    if !valid_pipe_name(ctrl) {
        log::log_line("wb_pipe_start: invalid control pipe name");
        return -1;
    }
    if !bridge.is_empty() && !valid_pipe_name(bridge) {
        log::log_line("wb_pipe_start: invalid bridge pipe name");
        return -1;
    }
    if RUNNING.load(Ordering::SeqCst) {
        log::log_line("wb_pipe_start: already running");
        return 0;
    }
    let sid = match current_user_sid() {
        Some(s) => s,
        None => {
            log::log_line("wb_pipe_start: current user SID unavailable");
            return -1;
        }
    };
    let sd = make_sd(&sid);
    if sd == 0 {
        log::log_line("wb_pipe_start: security descriptor build failed");
        return -1;
    }
    {
        let mut g = lock(&NAME);
        *g = Some(ctrl.to_string());
    }
    RUNNING.store(true, Ordering::SeqCst);
    let wname = ffi::wide(ctrl);
    let (rtx, rrx) = mpsc::sync_channel::<i32>(1);
    let handle = thread::spawn(move || accept_loop(wname, sd, rtx));
    {
        let mut g = lock(&ACCEPT);
        *g = Some(handle);
    }
    match rrx.recv_timeout(Duration::from_millis(3000)) {
        Ok(0) => {
            log::log_line(&format!(
                "wb_pipe_start: listening path={} user_sid={} bridge={}",
                ctrl, sid, bridge
            ));
            0
        }
        _ => {
            log::log_line("wb_pipe_start: CreateNamedPipeW failed");
            RUNNING.store(false, Ordering::SeqCst);
            let h = {
                let mut g = lock(&ACCEPT);
                g.take()
            };
            if let Some(h) = h {
                let _ = h.join();
            }
            -1
        }
    }
}

/// Stop the server: wake the accept thread with a throwaway client connection,
/// join it, then fail any pending command slots.
pub fn stop() -> i32 {
    if !RUNNING.swap(false, Ordering::SeqCst) {
        return 0;
    }
    let name = {
        let g = lock(&NAME);
        g.clone()
    };
    if let Some(n) = name {
        let w = ffi::wide(&n);
        unsafe {
            let h = ffi::CreateFileW(
                w.as_ptr(),
                ffi::FILE_GENERIC_OPEN_RW,
                0,
                std::ptr::null_mut(),
                ffi::OPEN_EXISTING,
                0,
                0,
            );
            if handle_ok(h) {
                ffi::CloseHandle(h);
            }
        }
    }
    let handle = {
        let mut g = lock(&ACCEPT);
        g.take()
    };
    if let Some(h) = handle {
        let _ = h.join();
    }
    {
        let mut map = lock(slots());
        for (_, slot) in map.drain() {
            let msg = b"{\"ok\":false,\"error\":\"server shutting down\"}".to_vec();
            let _ = slot.tx.try_send(msg);
        }
    }
    log::log_line("wb_pipe_stop: stopped");
    0
}

fn accept_loop(name_wide: Vec<u16>, sd: usize, ready_tx: SyncSender<i32>) {
    let mut cur = create_instance(&name_wide, sd);
    if !handle_ok(cur) {
        let _ = ready_tx.send(-1);
        unsafe {
            ffi::LocalFree(sd as *mut c_void);
        }
        RUNNING.store(false, Ordering::SeqCst);
        return;
    }
    let _ = ready_tx.send(0);
    loop {
        if !RUNNING.load(Ordering::SeqCst) {
            break;
        }
        let ok = unsafe { ffi::ConnectNamedPipe(cur, std::ptr::null_mut()) } != 0;
        let err = unsafe { ffi::GetLastError() } as u32;
        let connected = ok || err == ffi::ERROR_PIPE_CONNECTED;
        if !connected {
            if !RUNNING.load(Ordering::SeqCst) {
                break;
            }
            unsafe {
                ffi::CloseHandle(cur);
            }
            cur = create_instance(&name_wide, sd);
            if !handle_ok(cur) {
                log::log_line(&format!(
                    "wb_pipe: CreateNamedPipeW failed mid-run err={}",
                    err
                ));
                cur = 0;
                break;
            }
            unsafe {
                ffi::Sleep(10);
            }
            continue;
        }
        let next = create_instance(&name_wide, sd);
        if !RUNNING.load(Ordering::SeqCst) {
            unsafe {
                ffi::CloseHandle(cur);
                if handle_ok(next) {
                    ffi::CloseHandle(next);
                }
            }
            cur = 0;
            break;
        }
        if !handle_ok(next) {
            log::log_line("wb_pipe: CreateNamedPipeW failed for next instance");
            unsafe {
                ffi::CloseHandle(cur);
            }
            cur = 0;
            break;
        }
        let id = NEXT_CLIENT.fetch_add(1, Ordering::SeqCst);
        let h = cur;
        thread::spawn(move || client_loop(h, id));
        cur = next;
    }
    if handle_ok(cur) {
        unsafe {
            ffi::CloseHandle(cur);
        }
    }
    unsafe {
        ffi::LocalFree(sd as *mut c_void);
    }
    RUNNING.store(false, Ordering::SeqCst);
}

fn write_all(h: ffi::HANDLE, data: &[u8]) -> bool {
    let mut off = 0usize;
    while off < data.len() {
        let mut written: u32 = 0;
        let n = (data.len() - off).min(0x4000_0000) as u32;
        let ok = unsafe {
            ffi::WriteFile(
                h,
                data[off..].as_ptr() as *const c_void,
                n,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || written == 0 {
            return false;
        }
        off += written as usize;
    }
    unsafe {
        ffi::FlushFileBuffers(h);
    }
    true
}

fn send_line(h: ffi::HANDLE, body: &[u8]) -> bool {
    let mut line = Vec::with_capacity(body.len() + 1);
    line.extend_from_slice(body);
    line.push(b'\n');
    write_all(h, &line)
}

fn client_loop(h: ffi::HANDLE, id: i32) {
    let mut cpid: u32 = 0;
    unsafe {
        ffi::GetNamedPipeClientProcessId(h, &mut cpid);
    }
    log::log_line(&format!(
        "skyultra: control pipe client connected id={} pid={}",
        id, cpid
    ));
    let mut buf: Vec<u8> = Vec::new();
    let mut line: Option<Vec<u8>> = None;
    let mut too_large = false;
    loop {
        let mut chunk = [0u8; 4096];
        let mut read: u32 = 0;
        let ok = unsafe {
            ffi::ReadFile(
                h,
                chunk.as_mut_ptr() as *mut c_void,
                chunk.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || read == 0 {
            // Peer closed (or pipe broken): flush any buffered partial line.
            if !buf.is_empty() && !too_large {
                line = Some(std::mem::take(&mut buf));
            }
            break;
        }
        buf.extend_from_slice(&chunk[..read as usize]);
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            buf.truncate(pos);
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            line = Some(std::mem::take(&mut buf));
            break;
        }
        if buf.len() > MAX_REQUEST {
            too_large = true;
            break;
        }
    }
    if too_large {
        let _ = send_line(h, b"{\"ok\":false,\"error\":\"request too large\"}");
        log::log_line(&format!("skyultra: control pipe client={} request too large", id));
    } else if let Some(bytes) = line {
        match String::from_utf8(bytes) {
            Ok(text) => serve_request(h, id, text),
            Err(_) => {
                let _ = send_line(h, b"{\"ok\":false,\"error\":\"invalid json\"}");
                log::log_line(&format!("skyultra: control pipe client={} invalid utf-8", id));
            }
        }
    }
    unsafe {
        ffi::DisconnectNamedPipe(h);
        ffi::CloseHandle(h);
    }
    log::log_line(&format!(
        "skyultra: control pipe client disconnected id={} pid={}",
        id, cpid
    ));
}

fn serve_request(h: ffi::HANDLE, id: i32, text: String) {
    if text.len() > MAX_REQUEST {
        let _ = send_line(h, b"{\"ok\":false,\"error\":\"request too large\"}");
        return;
    }
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(1);
    {
        let mut map = lock(slots());
        map.insert(
            id,
            Slot {
                request: Some(text),
                taken: false,
                tx,
            },
        );
    }
    state::push_event(state::EV_CMD_REQUEST, id, 0);
    match rx.recv_timeout(Duration::from_millis(REPLY_TIMEOUT_MS)) {
        Ok(bytes) => {
            if !send_line(h, &bytes) {
                log::log_line(&format!("skyultra: control pipe client={} reply write failed", id));
            }
        }
        Err(_) => {
            log::log_line(&format!("skyultra: control pipe client={} reply timeout", id));
            let _ = send_line(
                h,
                b"{\"ok\":false,\"error\":\"command timed out in host\"}",
            );
        }
    }
    {
        let mut map = lock(slots());
        map.remove(&id);
    }
}

/// Take the buffered request for `client_id` into `buf` (returns byte length
/// or -1). The line is handed out once.
pub fn take(client_id: i32, buf: *mut u8, cap: usize) -> i32 {
    if buf.is_null() || cap == 0 {
        return -1;
    }
    let mut map = lock(slots());
    let slot = match map.get_mut(&client_id) {
        Some(s) => s,
        None => return -1,
    };
    if slot.taken {
        return -1;
    }
    let req = match &slot.request {
        Some(r) => r,
        None => return -1,
    };
    let bytes = req.as_bytes();
    if bytes.len() > cap {
        slot.taken = true;
        log::log_line(&format!(
            "wb_cmd_take: client={} request len={} exceeds cap={}",
            client_id,
            bytes.len(),
            cap
        ));
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
    }
    slot.taken = true;
    bytes.len() as i32
}

/// Deliver a reply body for `client_id` (one line is written by the client
/// thread). Returns 0 on success, -1 when the client is unknown or its queue
/// already has a reply.
pub fn reply(client_id: i32, ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() || len == 0 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
    let map = lock(slots());
    match map.get(&client_id) {
        Some(s) => match s.tx.try_send(bytes) {
            Ok(_) => 0,
            Err(_) => -1,
        },
        None => -1,
    }
}

// ---------------------------------------------------------------------------
// JSON helpers
// ---------------------------------------------------------------------------

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn error_json(msg: &str) -> String {
    format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(msg))
}

// ---------------------------------------------------------------------------
// cmd.rt helper exports
// ---------------------------------------------------------------------------

/// PID of the main (Rattle) process.
pub fn current_pid() -> i32 {
    std::process::id() as i32
}

/// `{"ok":true,"windows":[...]}` from `mirror::inspect_windows(30)`.
pub fn inspect_windows_json() -> String {
    let wins = mirror::inspect_windows(30);
    let mut s = String::from("{\"ok\":true,\"windows\":[");
    for (i, w) in wins.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let bounds = w.bounds;
        s.push_str(&format!(
            "{{\"hwnd\":{},\"pid\":{},\"owner\":\"{}\",\"affinity\":{},\"protected\":{},\"bounds\":{{\"x\":{},\"y\":{},\"w\":{},\"h\":{}}}}}",
            w.hwnd,
            w.pid,
            json_escape(&w.owner),
            w.affinity,
            if w.protected { 1 } else { 0 },
            bounds.left,
            bounds.top,
            w.width(),
            w.height()
        ));
    }
    s.push_str("]}");
    s
}

/// Status `compat` string with the real OS version (RtlGetVersion).
pub fn compat_string() -> String {
    unsafe {
        let mut vi: ffi::RTL_OSVERSIONINFOW = std::mem::zeroed();
        vi.dwOSVersionInfoSize = std::mem::size_of::<ffi::RTL_OSVERSIONINFOW>() as u32;
        if ffi::RtlGetVersion(&mut vi) != 0 {
            return String::from("Windows unknown (wdaExclude=0x0, crossProcWdaBlocked=1, noHook=1)");
        }
        let major = vi.dwMajorVersion;
        let minor = vi.dwMinorVersion;
        let build = vi.dwBuildNumber;
        let label = if major == 10 && build >= 22000 {
            format!("Windows 11")
        } else if major == 10 {
            format!("Windows 10")
        } else {
            format!("Windows {}", major)
        };
        // WDA (SetWindowDisplayAffinity WDA_EXCLUDEFROMCAPTURE, build 19041+) is
        // honoured on this platform, so player-side exclusion is available.
        let wda_mask: u32 = if major == 10 && build >= 19041 { 0x1 } else { 0x0 };
        format!(
            "{} {}.{}.{} (wdaExclude=0x{:X}, crossProcWdaBlocked=1, noHook=1)",
            label, major, minor, build, wda_mask
        )
    }
}

// ---------------------------------------------------------------------------
// Screenshot
// ---------------------------------------------------------------------------

fn file_attrs(path: &str) -> u32 {
    unsafe {
        let w = ffi::wide(path);
        ffi::GetFileAttributesW(w.as_ptr())
    }
}

fn temp_dir() -> String {
    unsafe {
        let mut buf = vec![0u16; 520];
        let n = ffi::GetTempPathW(buf.len() as u32, buf.as_mut_ptr()) as usize;
        if n == 0 || n > buf.len() {
            return String::from(".");
        }
        let s = String::from_utf16_lossy(&buf[..n]);
        // GetTempPathW normally ends with a backslash; return without it.
        let trimmed = s.trim_end_matches('\\').to_string();
        if trimmed.is_empty() {
            s
        } else {
            trimmed
        }
    }
}

fn current_dir() -> String {
    unsafe {
        let mut buf = vec![0u16; 520];
        let n = ffi::GetCurrentDirectoryW(buf.len() as u32, buf.as_mut_ptr()) as usize;
        if n == 0 || n > buf.len() {
            return String::from(".");
        }
        let s = String::from_utf16_lossy(&buf[..n]);
        s.trim_end_matches('\\').to_string()
    }
}

fn canon_lower(p: &str) -> String {
    match std::fs::canonicalize(p) {
        Ok(pb) => {
            let mut s = pb.to_string_lossy().into_owned();
            // Strip \\?\ prefix that canonicalize adds on Windows.
            if s.starts_with("\\\\?\\") {
                s = s[4..].to_string();
            }
            s.to_lowercase()
        }
        Err(_) => p.trim_end_matches('\\').to_lowercase(),
    }
}

fn rand_token() -> String {
    let t = unsafe { ffi::GetTickCount() } as u64;
    let pid = std::process::id() as u64;
    let cnt = NEXT_CLIENT.load(Ordering::SeqCst) as u64;
    let addr = &t as *const u64 as u64;
    let mut x = t
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(pid.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(cnt.wrapping_mul(0x94D0_49BB_1331_11EB))
        .wrapping_add(addr);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    format!("{:012x}", x & 0xFFFF_FFFF_FFFF)
}

fn resolve_target_path(raw: &str) -> Result<String, String> {
    let temp = temp_dir();
    let root = canon_lower(&temp);
    if raw.is_empty() {
        return Ok(format!("{}\\shot-{}.png", temp, rand_token()));
    }
    if raw.contains("..") {
        return Err(String::from("path must resolve under user temp dir"));
    }
    let mut p = raw.replace('/', "\\");
    if p.ends_with('\\') {
        return Err(String::from("path must resolve under user temp dir"));
    }
    let is_abs = p.starts_with("\\\\")
        || (p.len() >= 2 && p.as_bytes()[1] == b':');
    if !is_abs {
        p = format!("{}\\{}", current_dir(), p);
    }
    let (parent, filename) = match p.rfind('\\') {
        Some(i) => (p[..i].to_string(), p[i + 1..].to_string()),
        None => return Err(String::from("path must resolve under user temp dir")),
    };
    if filename.is_empty() || filename == "." || filename == ".." {
        return Err(String::from("invalid screenshot filename"));
    }
    let pa = file_attrs(&parent);
    if pa == ffi::INVALID_FILE_ATTRIBUTES || (pa & ffi::FILE_ATTRIBUTE_DIRECTORY) == 0 {
        return Err(String::from("screenshot parent directory does not exist"));
    }
    let canon_parent = canon_lower(&parent);
    let inside = canon_parent == root
        || canon_parent.starts_with(&format!("{}\\", root));
    if !inside {
        return Err(String::from("path must resolve under user temp dir"));
    }
    let sep = if canon_parent.ends_with('\\') { "" } else { "\\" };
    let full = format!("{}{}{}", canon_parent, sep, filename);
    let attrs = file_attrs(&full);
    if attrs != ffi::INVALID_FILE_ATTRIBUTES && (attrs & ffi::FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(String::from("refusing to overwrite symlink"));
    }
    Ok(full)
}

fn parse_rect(raw: &str) -> Result<(i32, i32, i32, i32), String> {
    let bad = String::from("invalid rect format (expected x,y,w,h)");
    if raw.len() < 7 || raw.len() > 64 {
        return Err(bad);
    }
    if !raw
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ',')
    {
        return Err(bad);
    }
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != 4 || parts.iter().any(|p| p.is_empty()) {
        return Err(bad);
    }
    let mut vals = [0f64; 4];
    for (i, p) in parts.iter().enumerate() {
        match p.parse::<f64>() {
            Ok(v) if v.is_finite() => vals[i] = v,
            _ => return Err(bad),
        }
    }
    let (x, y, w, h) = (vals[0], vals[1], vals[2], vals[3]);
    if w <= 0.0 || h <= 0.0 || w > 16384.0 || h > 16384.0 {
        return Err(bad);
    }
    if x.abs() > 100000.0 || y.abs() > 100000.0 {
        return Err(bad);
    }
    Ok((x as i32, y as i32, w as i32, h as i32))
}

fn capture_bgra(x: i32, y: i32, w: i32, h: i32) -> Result<Vec<u8>, String> {
    unsafe {
        let screen = ffi::GetDC(0);
        if screen == 0 {
            return Err(format!(
                "screenshot failed: GetDC (win32 error {})",
                ffi::GetLastError()
            ));
        }
        let mem = ffi::CreateCompatibleDC(screen);
        if mem == 0 {
            let e = ffi::GetLastError();
            ffi::ReleaseDC(0, screen);
            return Err(format!("screenshot failed: CreateCompatibleDC (win32 error {})", e));
        }
        let bmi = ffi::BITMAPINFOHEADER {
            biSize: std::mem::size_of::<ffi::BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: ffi::BI_RGB_MODE,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbm = ffi::CreateDIBSection(
            mem,
            &bmi,
            ffi::DIB_RGB_COLORS,
            &mut bits,
            0,
            0,
        );
        if hbm == 0 || bits.is_null() {
            let e = ffi::GetLastError();
            ffi::DeleteDC(mem);
            ffi::ReleaseDC(0, screen);
            return Err(format!(
                "screenshot failed: CreateDIBSection (win32 error {})",
                e
            ));
        }
        let old = ffi::SelectObject(mem, hbm);
        let ok = ffi::BitBlt(mem, 0, 0, w, h, screen, x, y, ffi::SRCCOPY);
        if ok == 0 {
            let e = ffi::GetLastError();
            ffi::SelectObject(mem, old);
            ffi::DeleteObject(hbm);
            ffi::DeleteDC(mem);
            ffi::ReleaseDC(0, screen);
            return Err(format!("screenshot failed: BitBlt (win32 error {})", e));
        }
        let n = (w as usize) * (h as usize) * 4;
        let data = std::slice::from_raw_parts(bits as *const u8, n).to_vec();
        ffi::SelectObject(mem, old);
        ffi::DeleteObject(hbm);
        ffi::DeleteDC(mem);
        ffi::ReleaseDC(0, screen);
        Ok(data)
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            if c & 1 != 0 {
                c = (c >> 1) ^ 0xEDB8_8320;
            } else {
                c >>= 1;
            }
        }
    }
    c ^ 0xFFFF_FFFF
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let c = crc32(&out[start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

fn encode_png(bgra: &[u8], w: usize, h: usize) -> Vec<u8> {
    let row_bytes = w * 3 + 1;
    let mut raw: Vec<u8> = Vec::with_capacity(row_bytes * h);
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            let i = (y * w + x) * 4;
            raw.push(bgra[i + 2]);
            raw.push(bgra[i + 1]);
            raw.push(bgra[i]);
        }
    }
    let mut out: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr: Vec<u8> = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png_chunk(&mut out, b"IHDR", &ihdr);
    let mut z: Vec<u8> = vec![0x78, 0x01];
    let mut pos = 0usize;
    while pos < raw.len() {
        let n = (raw.len() - pos).min(65535);
        let last = pos + n >= raw.len();
        z.push(if last { 1 } else { 0 });
        let len16 = n as u16;
        z.extend_from_slice(&len16.to_le_bytes());
        z.extend_from_slice(&(!len16).to_le_bytes());
        z.extend_from_slice(&raw[pos..pos + n]);
        pos += n;
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    png_chunk(&mut out, b"IDAT", &z);
    png_chunk(&mut out, b"IEND", &[]);
    out
}

/// Build the complete `screenshot` reply JSON. `rect` is `Some(s)` when the
/// client sent a `rect` field (string). `wid` is validated by cmd.rt and
/// ignored on Windows.
pub fn screenshot_reply(
    path: Option<&str>,
    rect: Option<&str>,
    mirror: i32,
    mirror_windows: i32,
) -> String {
    let full = match resolve_target_path(path.unwrap_or("")) {
        Ok(p) => p,
        Err(e) => return error_json(&e),
    };
    let (x, y, w, h) = match rect {
        Some(r) => match parse_rect(r) {
            Ok(v) => v,
            Err(e) => return error_json(&e),
        },
        None => unsafe {
            let vx = ffi::GetSystemMetrics(ffi::SM_XVIRTUALSCREEN);
            let vy = ffi::GetSystemMetrics(ffi::SM_YVIRTUALSCREEN);
            let mut vw = ffi::GetSystemMetrics(ffi::SM_CXVIRTUALSCREEN);
            let mut vh = ffi::GetSystemMetrics(ffi::SM_CYVIRTUALSCREEN);
            if vw <= 0 || vh <= 0 {
                vw = ffi::GetSystemMetrics(0);
                vh = ffi::GetSystemMetrics(1);
            }
            if vw <= 0 || vh <= 0 {
                return error_json("screenshot failed: no screen metrics");
            }
            (vx, vy, vw, vh)
        },
    };
    let bgra = match capture_bgra(x, y, w, h) {
        Ok(b) => b,
        Err(e) => return error_json(&e),
    };
    let png = encode_png(&bgra, w as usize, h as usize);
    if let Err(e) = std::fs::write(&full, &png) {
        return error_json(&format!("screenshot failed: write {} ({})", full, e));
    }
    log::log_line(&format!(
        "skyultra: screenshot path={} rect={},{},{},{} bytes={}",
        full,
        x,
        y,
        w,
        h,
        png.len()
    ));
    format!(
        "{{\"ok\":true,\"path\":\"{}\",\"mirror\":{},\"mirrorWindows\":{}}}",
        json_escape(&full),
        mirror,
        mirror_windows
    )
}

// ---------------------------------------------------------------------------
// Registry helper: delete a value under HKCU (used to clean ControlPipePath)
// ---------------------------------------------------------------------------

pub fn reg_delete_value(key: &str, name: &str) -> i32 {
    if key.is_empty() || name.is_empty() {
        return -1;
    }
    unsafe {
        let sk = ffi::wide(key);
        let nm = ffi::wide(name);
        let mut hk: ffi::HKEY = 0;
        let rc = ffi::RegOpenKeyExW(
            ffi::HKEY_CURRENT_USER,
            sk.as_ptr(),
            0,
            ffi::KEY_SET_VALUE,
            &mut hk,
        );
        if rc != 0 {
            return 0;
        }
        let rc2 = ffi::RegDeleteValueW(hk, nm.as_ptr());
        ffi::RegCloseKey(hk);
        if rc2 == 0 || rc2 == ffi::ERROR_FILE_NOT_FOUND as i32 {
            0
        } else {
            log::log_line(&format!(
                "wb_reg_delete_value: delete failed key={} name={} rc={}",
                key, name, rc2
            ));
            -1
        }
    }
}
