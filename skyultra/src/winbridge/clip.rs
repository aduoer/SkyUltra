//! WP-B: process/system helpers that the UI layer owns.
//! os_build / restart_self / open_log_file / copy_logs_tail, plus the toast
//! notification hook used by copy_logs_tail.

use crate::ffi;
use crate::log;
use std::ptr;

/// Tail of the log copied to the clipboard, in bytes.
const COPY_TAIL_BYTES: usize = 64 * 1024;

/// Windows build number via RtlGetVersion; 0 on failure.
pub fn os_build() -> i32 {
    unsafe {
        let mut vi: ffi::RTL_OSVERSIONINFOW = std::mem::zeroed();
        vi.dwOSVersionInfoSize = std::mem::size_of::<ffi::RTL_OSVERSIONINFOW>() as u32;
        let rc = ffi::RtlGetVersion(&mut vi);
        if rc != 0 {
            log::log_line(&format!("wb_os_build: RtlGetVersion failed rc={}", rc));
            return 0;
        }
        vi.dwBuildNumber as i32
    }
}

/// Current exe path as UTF-16 (without terminator); None when unavailable.
fn current_exe_wide() -> Option<Vec<u16>> {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { ffi::GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    buf.truncate(n);
    Some(buf)
}

/// Release the single-instance mutex, then spawn the same exe with
/// `--restarted`. The new instance retries the mutex for up to 3 s.
/// Returns 0 on success, -1 on failure.
pub fn restart_self() -> i32 {
    let exe_wide = match current_exe_wide() {
        Some(v) => v,
        None => {
            log::log_line("wb_restart_self: GetModuleFileNameW failed");
            return -1;
        }
    };
    let exe = String::from_utf16_lossy(&exe_wide);
    let app = ffi::wide(&exe);
    let cmd_s = format!("\"{}\" --restarted", exe);
    let mut cmd = ffi::wide(&cmd_s);

    let rel = crate::wb_release_mutex();
    log::log_line(&format!(
        "wb_restart_self: release_mutex={} launching={}",
        rel, cmd_s
    ));

    unsafe {
        let mut si: ffi::STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<ffi::STARTUPINFOW>() as u32;
        let mut pi: ffi::PROCESS_INFORMATION = std::mem::zeroed();
        let ok = ffi::CreateProcessW(
            app.as_ptr(),
            cmd.as_mut_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            0,
            ptr::null_mut(),
            ptr::null(),
            &si,
            &mut pi,
        );
        if ok == 0 {
            let err = ffi::GetLastError();
            log::log_line(&format!("wb_restart_self: CreateProcessW failed err={}", err));
            return -1;
        }
        let pid = pi.dwProcessId;
        ffi::CloseHandle(pi.hThread);
        ffi::CloseHandle(pi.hProcess);
        log::log_line(&format!("wb_restart_self: spawned pid={}", pid));
        0
    }
}

/// Open the log file itself in its default editor. 0 ok, -1 failed.
pub fn open_log_file() -> i32 {
    let path = log::log_path();
    let path_s = path.to_string_lossy().to_string();
    let file = ffi::wide(&path_s);
    let op = ffi::wide("open");
    let rc = unsafe {
        ffi::ShellExecuteW(
            0,
            op.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    if rc > 32 {
        log::log_line(&format!("wb_open_log_file: opened {}", path_s));
        0
    } else {
        log::log_line(&format!(
            "wb_open_log_file: ShellExecuteW failed rc={} path={}",
            rc, path_s
        ));
        -1
    }
}

/// Last 64 KiB of the log as UTF-16 text, with a truncated first half-line
/// dropped. 0 ok, 1 empty, 2 no file, -1 clipboard failure.
pub fn copy_logs_tail() -> i32 {
    let path = log::log_path();
    let data = match std::fs::read(&path) {
        Ok(d) => d,
        Err(e) => {
            log::log_line(&format!(
                "wb_copy_logs_tail: no log file path={} err={}",
                path.to_string_lossy(),
                e
            ));
            dlg_post_toast(2);
            return 2;
        }
    };
    let slice: &[u8] = if data.len() > COPY_TAIL_BYTES {
        let raw = &data[data.len() - COPY_TAIL_BYTES..];
        match raw.iter().position(|&b| b == b'\n') {
            Some(i) => &raw[i + 1..],
            None => raw,
        }
    } else {
        &data[..]
    };
    // Drop a possibly-cut UTF-8 sequence at the front of the tail window.
    let start = slice
        .iter()
        .position(|&b| (b & 0xC0) != 0x80 || b < 0x80)
        .unwrap_or(0);
    let text = String::from_utf8_lossy(&slice[start..]).trim().to_string();
    if text.is_empty() {
        log::log_line("wb_copy_logs_tail: log tail is empty");
        dlg_post_toast(1);
        return 1;
    }
    let mut u16s: Vec<u16> = text.encode_utf16().collect();
    u16s.push(0);
    let bytes = u16s.len() * 2;
    let rc = clipboard_set_utf16(&u16s, bytes);
    if rc == 0 {
        log::log_line(&format!("wb_copy_logs_tail: ok chars={} bytes={}", u16s.len() - 1, bytes));
        dlg_post_toast(0);
    }
    rc
}

/// R13b (U-1): copy one UTF-8 string (NUL-free, <= 4096 bytes) to the clipboard.
/// 0 = ok, -1 = bad args or clipboard failure. No toast here: the caller (Rattle)
/// decides the localized toast text (ux-plan U-1 recommends Rattle passes the text).
pub fn set_clipboard_text(text: &str) -> i32 {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 4096 {
        log::log_line(&format!("wb_set_clipboard_text: bad len={}", bytes.len()));
        return -1;
    }
    let mut u16s: Vec<u16> = text.encode_utf16().collect();
    u16s.push(0);
    let rc = clipboard_set_utf16(&u16s, u16s.len() * 2);
    if rc == 0 {
        log::log_line(&format!("wb_set_clipboard_text: ok chars={}", u16s.len() - 1));
    }
    rc
}

fn clipboard_set_utf16(u16s: &[u16], bytes: usize) -> i32 {
    unsafe {
        let mut opened = false;
        for _ in 0..20 {
            if ffi::OpenClipboard(0) != 0 {
                opened = true;
                break;
            }
            ffi::Sleep(15);
        }
        if !opened {
            log::log_line("wb_copy_logs_tail: OpenClipboard failed");
            return -1;
        }
        ffi::EmptyClipboard();
        let h = ffi::GlobalAlloc(ffi::GMEM_MOVEABLE, bytes);
        if h == 0 {
            ffi::CloseClipboard();
            log::log_line("wb_copy_logs_tail: GlobalAlloc failed");
            return -1;
        }
        let p = ffi::GlobalLock(h) as *mut u16;
        if p.is_null() {
            ffi::GlobalFree(h);
            ffi::CloseClipboard();
            log::log_line("wb_copy_logs_tail: GlobalLock failed");
            return -1;
        }
        ptr::copy_nonoverlapping(u16s.as_ptr(), p, u16s.len());
        ffi::GlobalUnlock(h);
        let set = ffi::SetClipboardData(ffi::CF_UNICODETEXT, h);
        ffi::CloseClipboard();
        if set == 0 {
            ffi::GlobalFree(h);
            log::log_line("wb_copy_logs_tail: SetClipboardData failed");
            return -1;
        }
        0
    }
}

/// Forward a copy-logs result code to the UI thread's toast window.
fn dlg_post_toast(code: i32) {
    crate::dlg::post_toast_result(code);
}
