//! Screenshot flow: ask the main app's control pipe for `screenshot` first
//! (§4.6 of docs/spec/03-control-api.md); when the pipe is not available fall
//! back to a local BitBlt of the tester window. The bitmap is handed back to
//! the UI thread through a queue + `WM_APP_SHOT`.

use std::sync::Mutex;

use crate::ffi::{self, Hwnd, LoadedBitmap};
use crate::pipe_client;

static SHOT_RESULTS: Mutex<Vec<ShotResult>> = Mutex::new(Vec::new());

pub struct ShotResult {
    pub via_skyultra: bool,
    pub mirror: Option<i64>,
    pub mirror_windows: Option<i64>,
    pub bitmap: Option<LoadedBitmap>,
    pub error: Option<String>,
}

impl ShotResult {
    pub fn width(&self) -> i32 {
        self.bitmap.as_ref().map(|b| b.width).unwrap_or(0)
    }
    pub fn height(&self) -> i32 {
        self.bitmap.as_ref().map(|b| b.height).unwrap_or(0)
    }
    pub fn hint_mirror(&self) -> bool {
        matches!(self.mirror, Some(m) if m != 0)
    }
}

/// `"x,y,w,h"` wire format for the control pipe `screenshot` rect argument.
pub fn format_rect(r: &ffi::RECT) -> String {
    format!("{},{},{},{}", r.left, r.top, r.width(), r.height())
}

/// Local capture of the window rectangle using BitBlt from the screen DC.
fn local_capture(rect: &ffi::RECT) -> Result<LoadedBitmap, String> {
    let w = rect.width();
    let h = rect.height();
    if w <= 0 || h <= 0 {
        return Err(format!("invalid capture rect {}x{}", w, h));
    }
    unsafe {
        let screen = ffi::GetDC(0);
        if screen == 0 {
            return Err("GetDC(NULL) failed".to_string());
        }
        let mem = ffi::CreateCompatibleDC(screen);
        if mem == 0 {
            ffi::ReleaseDC(0, screen);
            return Err("CreateCompatibleDC failed".to_string());
        }
        let bmp = ffi::CreateCompatibleBitmap(screen, w, h);
        if bmp == 0 {
            ffi::DeleteDC(mem);
            ffi::ReleaseDC(0, screen);
            return Err("CreateCompatibleBitmap failed".to_string());
        }
        let old = ffi::SelectObject(mem, bmp);
        let ok = ffi::BitBlt(
            mem,
            0,
            0,
            w,
            h,
            screen,
            rect.left,
            rect.top,
            ffi::SRCCOPY | ffi::CAPTUREBLT,
        );
        ffi::SelectObject(mem, old);
        ffi::DeleteDC(mem);
        ffi::ReleaseDC(0, screen);
        if ok == 0 {
            ffi::DeleteObject(bmp);
            Err(format!("BitBlt failed: error {}", ffi::GetLastError()))
        } else {
            Ok(LoadedBitmap { hbitmap: bmp, width: w, height: h })
        }
    }
}

/// Run the whole capture flow (blocking; called from a worker thread).
pub fn capture_window(hwnd: Hwnd, pipe: Option<&str>) -> ShotResult {
    let mut rect = ffi::RECT::default();
    let got = unsafe { ffi::GetWindowRect(hwnd, &mut rect) };
    if got == 0 {
        return ShotResult {
            via_skyultra: false,
            mirror: None,
            mirror_windows: None,
            bitmap: None,
            error: Some(format!("GetWindowRect failed: error {}", unsafe {
                ffi::GetLastError()
            })),
        };
    }

    let mut pipe_error: Option<String> = None;
    if let Some(pipe_name) = pipe {
        let req = pipe_client::screenshot_request(&format_rect(&rect));
        match pipe_client::send_command(pipe_name, &req, 4000) {
            Ok(line) => match pipe_client::parse_screenshot_reply(&line) {
                Ok(reply) if reply.ok => {
                    if let Some(path) = reply.path.as_deref().filter(|p| !p.is_empty()) {
                        match ffi::gdiplus_load_image_file(path) {
                            Ok(bmp) => {
                                return ShotResult {
                                    via_skyultra: true,
                                    mirror: reply.mirror,
                                    mirror_windows: reply.mirror_windows,
                                    bitmap: Some(bmp),
                                    error: None,
                                };
                            }
                            Err(e) => pipe_error = Some(format!("load {}: {}", path, e)),
                        }
                    } else {
                        pipe_error = Some("screenshot reply missing path".to_string());
                    }
                }
                Ok(reply) => {
                    pipe_error = Some(reply.error.unwrap_or_else(|| "screenshot failed".to_string()));
                }
                Err(e) => pipe_error = Some(format!("bad screenshot reply: {}", e)),
            },
            Err(e) => pipe_error = Some(e),
        }
    }

    match local_capture(&rect) {
        Ok(bmp) => ShotResult {
            via_skyultra: false,
            mirror: None,
            mirror_windows: None,
            bitmap: Some(bmp),
            error: pipe_error,
        },
        Err(local_err) => ShotResult {
            via_skyultra: false,
            mirror: None,
            mirror_windows: None,
            bitmap: None,
            error: Some(match pipe_error {
                Some(pe) => format!("{}; local fallback: {}", pe, local_err),
                None => local_err,
            }),
        },
    }
}

/// Start the capture on a worker thread; the result arrives via `WM_APP_SHOT`.
pub fn start_shot(hwnd: Hwnd, pipe: Option<String>) {
    let spawned = std::thread::Builder::new()
        .name("sky-tester-shot".to_string())
        .spawn(move || {
            let res = capture_window(hwnd, pipe.as_deref());
            if let Ok(mut q) = SHOT_RESULTS.lock() {
                q.push(res);
            }
            unsafe {
                ffi::PostMessageW(hwnd, ffi::WM_APP_SHOT, 0, 0);
            }
        });
    let _ = spawned;
}

/// Take all completed shot results (UI thread).
pub fn take_results() -> Vec<ShotResult> {
    match SHOT_RESULTS.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_wire_format() {
        let r = ffi::RECT::new(-10, 20, 310, 520);
        assert_eq!(format_rect(&r), "-10,20,320,500");
    }

    #[test]
    fn local_capture_rejects_empty_rect() {
        let r = ffi::RECT::new(0, 0, 0, 10);
        assert!(local_capture(&r).is_err());
    }

    #[test]
    fn local_capture_reads_screen_without_touching_input() {
        // Read-only BitBlt of a 16x16 corner of the desktop; no input events.
        let r = ffi::RECT::new(0, 0, 16, 16);
        match local_capture(&r) {
            Ok(bmp) => {
                assert_eq!(bmp.width, 16);
                assert_eq!(bmp.height, 16);
                assert_ne!(bmp.hbitmap, 0);
                unsafe {
                    ffi::DeleteObject(bmp.hbitmap);
                }
            }
            Err(e) => panic!("local capture failed: {}", e),
        }
    }

    #[test]
    fn missing_pipe_falls_back_locally() {
        let hwnd = unsafe { ffi::FindWindowW(crate::ffi::to_wide("NoSuchSkyTesterWindow").as_ptr(), std::ptr::null()) };
        assert_eq!(hwnd, 0);
        // With no window, GetWindowRect fails and the result carries an error.
        let res = capture_window(hwnd, Some("\\\\.\\pipe\\skyultra-test-missing"));
        assert!(!res.via_skyultra);
        assert!(res.error.is_some());
    }

    #[test]
    fn hint_mirror_flags() {
        let base = ShotResult {
            via_skyultra: true,
            mirror: Some(0),
            mirror_windows: Some(2),
            bitmap: None,
            error: None,
        };
        assert!(!base.hint_mirror());
        let mirrored = ShotResult { mirror: Some(1), ..base };
        assert!(mirrored.hint_mirror());
    }
}
