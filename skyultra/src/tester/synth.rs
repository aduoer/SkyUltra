//! Synthetic click flow (§4.7 `synth_click`): ask the main app's control pipe
//! to produce the click; when the pipe is unavailable fall back to a local
//! `SendInput` absolute move + left down/up. Only ever started by an explicit
//! user click on the "Simulate Click" button — never from tests or startup.

use std::sync::Mutex;

use crate::ffi::{self, Hwnd};
use crate::pipe_client;

static SYNTH_RESULTS: Mutex<Vec<SynthResult>> = Mutex::new(Vec::new());

/// Delay before the click is dispatched (macOS reference: 180 ms).
pub const SYNTH_DELAY_MS: u32 = 180;

pub struct SynthResult {
    pub x: i32,
    pub y: i32,
    pub via_pipe: bool,
    pub mode: Option<String>,
    pub owner_name: Option<String>,
    pub owner_pid: Option<i64>,
    pub error: Option<String>,
}

fn mouse_input(dx: i32, dy: i32, flags: u32) -> ffi::INPUT {
    ffi::INPUT {
        r#type: ffi::INPUT_MOUSE,
        u: ffi::INPUT_UNION {
            mi: ffi::MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Normalize a screen point to the 0..65535 absolute coordinate space used by
/// `SendInput` MOUSEEVENTF_ABSOLUTE (virtual screen desktop).
pub fn normalize_absolute(x: i32, y: i32, vx: i32, vy: i32, vw: i32, vh: i32) -> (i32, i32) {
    let nx = if vw > 1 {
        (((x - vx) as i64 * 65535) / (vw - 1) as i64).clamp(0, 65535) as i32
    } else {
        0
    };
    let ny = if vh > 1 {
        (((y - vy) as i64 * 65535) / (vh - 1) as i64).clamp(0, 65535) as i32
    } else {
        0
    };
    (nx, ny)
}

/// Local fallback: SendInput absolute move, left button down, 40 ms, up.
pub fn local_synth_click(x: i32, y: i32) -> Result<(), String> {
    unsafe {
        let vx = ffi::GetSystemMetrics(ffi::SM_XVIRTUALSCREEN);
        let vy = ffi::GetSystemMetrics(ffi::SM_YVIRTUALSCREEN);
        let vw = ffi::GetSystemMetrics(ffi::SM_CXVIRTUALSCREEN);
        let vh = ffi::GetSystemMetrics(ffi::SM_CYVIRTUALSCREEN);
        let (nx, ny) = normalize_absolute(x, y, vx, vy, vw, vh);

        let move_in = mouse_input(nx, ny, ffi::MOUSEEVENTF_MOVE | ffi::MOUSEEVENTF_ABSOLUTE);
        if ffi::SendInput(1, &move_in, std::mem::size_of::<ffi::INPUT>() as i32) != 1 {
            return Err(format!("SendInput(move) failed: error {}", ffi::GetLastError()));
        }
        let down = mouse_input(0, 0, ffi::MOUSEEVENTF_LEFTDOWN);
        if ffi::SendInput(1, &down, std::mem::size_of::<ffi::INPUT>() as i32) != 1 {
            return Err(format!("SendInput(down) failed: error {}", ffi::GetLastError()));
        }
        ffi::Sleep(40);
        let up = mouse_input(0, 0, ffi::MOUSEEVENTF_LEFTUP);
        if ffi::SendInput(1, &up, std::mem::size_of::<ffi::INPUT>() as i32) != 1 {
            return Err(format!("SendInput(up) failed: error {}", ffi::GetLastError()));
        }
        Ok(())
    }
}

/// Run the whole synth click flow (blocking; called from a worker thread).
pub fn synth_click(x: i32, y: i32, pipe: Option<&str>) -> SynthResult {
    let mut pipe_error: Option<String> = None;
    if let Some(pipe_name) = pipe {
        let req = pipe_client::synth_click_request(x as f64, y as f64);
        match pipe_client::send_command(pipe_name, &req, 4000) {
            Ok(line) => match pipe_client::parse_synth_reply(&line) {
                Ok(reply) if reply.ok => {
                    return SynthResult {
                        x,
                        y,
                        via_pipe: true,
                        mode: reply.mode,
                        owner_name: reply.owner_name,
                        owner_pid: reply.owner_pid,
                        error: None,
                    };
                }
                Ok(reply) => {
                    pipe_error = Some(reply.error.unwrap_or_else(|| "synth_click failed".to_string()));
                }
                Err(e) => pipe_error = Some(format!("bad synth_click reply: {}", e)),
            },
            Err(e) => pipe_error = Some(e),
        }
    }

    match local_synth_click(x, y) {
        Ok(()) => SynthResult {
            x,
            y,
            via_pipe: false,
            mode: None,
            owner_name: None,
            owner_pid: None,
            error: pipe_error,
        },
        Err(e) => SynthResult {
            x,
            y,
            via_pipe: false,
            mode: None,
            owner_name: None,
            owner_pid: None,
            error: Some(match pipe_error {
                Some(pe) => format!("{}; local fallback: {}", pe, e),
                None => e,
            }),
        },
    }
}

/// Start the synthetic click on a worker thread; result arrives via `WM_APP_SYNTH`.
pub fn start_synth(hwnd: Hwnd, x: i32, y: i32, pipe: Option<String>) {
    let _ = std::thread::Builder::new()
        .name("sky-tester-synth".to_string())
        .spawn(move || {
            let res = synth_click(x, y, pipe.as_deref());
            if let Ok(mut q) = SYNTH_RESULTS.lock() {
                q.push(res);
            }
            unsafe {
                ffi::PostMessageW(hwnd, ffi::WM_APP_SYNTH, 0, 0);
            }
        });
}

/// Take all completed synth results (UI thread).
pub fn take_results() -> Vec<SynthResult> {
    match SYNTH_RESULTS.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_normalization_edges() {
        assert_eq!(normalize_absolute(0, 0, 0, 0, 1920, 1080), (0, 0));
        assert_eq!(normalize_absolute(1919, 1079, 0, 0, 1920, 1080), (65535, 65535));
        assert_eq!(normalize_absolute(-1, -1, 0, 0, 1920, 1080), (0, 0));
        assert_eq!(normalize_absolute(5000, 5000, 0, 0, 1920, 1080), (65535, 65535));
    }

    #[test]
    fn absolute_normalization_virtual_screen_offset() {
        // Secondary monitor to the left: virtual origin negative.
        let (nx, ny) = normalize_absolute(-1920, 0, -1920, 0, 3840, 1080);
        assert_eq!(nx, 0);
        assert_eq!(ny, 0);
        let (nx2, _) = normalize_absolute(0, 0, -1920, 0, 3840, 1080);
        // Endpoint-inclusive mapping: centre of a 3840-wide desktop maps to
        // ~32768 (half of 65535), within a few units of the midpoint.
        assert!((nx2 - 32768).abs() <= 16);
    }

    #[test]
    fn zero_size_screen_is_safe() {
        assert_eq!(normalize_absolute(10, 10, 0, 0, 0, 0), (0, 0));
        assert_eq!(normalize_absolute(10, 10, 0, 0, 1, 1), (0, 0));
    }

    #[test]
    fn input_struct_has_win64_size() {
        assert_eq!(std::mem::size_of::<ffi::INPUT>(), 40);
        assert_eq!(std::mem::size_of::<ffi::MOUSEINPUT>(), 32);
    }

    #[test]
    fn synth_input_layout_is_mouse() {
        let i = mouse_input(1, 2, ffi::MOUSEEVENTF_MOVE);
        assert_eq!(i.r#type, ffi::INPUT_MOUSE);
        unsafe {
            assert_eq!(i.u.mi.dx, 1);
            assert_eq!(i.u.mi.dy, 2);
            assert_eq!(i.u.mi.dwFlags, ffi::MOUSEEVENTF_MOVE);
        }
    }
}
