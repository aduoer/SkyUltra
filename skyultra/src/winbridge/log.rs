//! Log file: `%LOCALAPPDATA%\SkyUltra\logs\skyultra.log`.
//! Each line is prefixed with a local timestamp; file is opened in append mode per write
//! so the log stays readable while the app is running.
#![allow(dead_code)]

use crate::ffi;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// WP-I: one line per write even when the Rattle thread, the UI thread and the relay /
/// mirror / tester threads log at the same moment (append mode alone interleaved lines).
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn log_dir() -> PathBuf {
    match std::env::var("LOCALAPPDATA") {
        Ok(v) if !v.is_empty() => PathBuf::from(v).join("SkyUltra").join("logs"),
        _ => {
            let mut buf = vec![0u16; 512];
            let n = unsafe { ffi::GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32) };
            let exe = String::from_utf16_lossy(&buf[..n as usize]);
            let dir = std::path::Path::new(&exe)
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            dir.join("logs")
        }
    }
}

pub fn log_path() -> PathBuf {
    log_dir().join("skyultra.log")
}

fn timestamp() -> String {
    let mut st = ffi::SYSTEMTIME::default();
    unsafe { ffi::GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
    )
}

pub fn log_line(msg: &str) {
    let _guard = match LOG_LOCK.lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    };
    let dir = log_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("skyultra.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{}] {}", timestamp(), msg);
    }
}
