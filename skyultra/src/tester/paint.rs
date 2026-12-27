//! GDI painting for the tester window (double-buffered through a compatible
//! bitmap) and for the zoomed screenshot preview window.

use crate::classifier::Rgb;
use crate::ffi::{self, Handle, Hdc, Hwnd, LoadedBitmap, PAINTSTRUCT, RECT};
use crate::i18n::S;
use crate::layout::{self, Rect};
use crate::logger::{LogBuffer, Stats};
use crate::models::{ControlCounters, Marker};

// ---- palette (dark theme, matches the macOS tester look) -------------------

const BG: Rgb = (0.095, 0.105, 0.135);
const PANEL: Rgb = (0.135, 0.150, 0.190);
const PANEL_ALT: Rgb = (0.185, 0.205, 0.260);
const BORDER: Rgb = (0.285, 0.310, 0.375);
const GRID: Rgb = (0.220, 0.245, 0.305);
const TEXT: Rgb = (0.910, 0.925, 0.960);
const TEXT_DIM: Rgb = (0.620, 0.660, 0.740);
const TEXT_MUTED: Rgb = (0.460, 0.490, 0.560);
const ACCENT: Rgb = (0.235, 0.510, 0.930);
const ACCENT_BORDER: Rgb = (0.360, 0.640, 1.000);
const GREEN: Rgb = (0.150, 0.590, 0.340);
const GREEN_BORDER: Rgb = (0.240, 0.760, 0.450);
const RED: Rgb = (0.620, 0.200, 0.210);
const RED_BORDER: Rgb = (0.880, 0.330, 0.340);

const FONT_FACE: &str = "Microsoft YaHei UI";
const DT_LINE: u32 = ffi::DT_LEFT | ffi::DT_VCENTER | ffi::DT_SINGLELINE | ffi::DT_NOPREFIX | ffi::DT_END_ELLIPSIS;
const DT_CENTER_LINE: u32 = ffi::DT_CENTER | ffi::DT_VCENTER | ffi::DT_SINGLELINE | ffi::DT_NOPREFIX | ffi::DT_END_ELLIPSIS;

/// Everything the main window painter needs from the app state.
pub struct PaintState<'a> {
    pub lang: &'a S,
    pub capture_on: bool,
    pub shot_in_progress: bool,
    pub banner_title: &'a str,
    pub banner_detail: &'a str,
    pub banner_verdict: Option<crate::classifier::Verdict>,
    pub status: &'a str,
    pub stats: &'a Stats,
    pub counters: ControlCounters,
    pub markers: &'a [Marker],
    pub pad_summary: &'a str,
    pub recent_text: &'a str,
    pub ignore_moves: bool,
    pub hide_up: bool,
    pub log: &'a LogBuffer,
    pub log_scroll: usize,
    pub unread: usize,
    pub shot: Option<(Handle, i32, i32)>,
}

/// Number of log lines that fit inside the log viewport.
pub fn log_view_lines() -> usize {
    let inner = layout::log_rect().height() - 8;
    ((inner / layout::LINE_HEIGHT).max(1)) as usize
}

fn round_box(hdc: Hdc, r: &Rect, fill: Rgb, border: Rgb) {
    unsafe {
        let brush = ffi::CreateSolidBrush(ffi::rgb_color(fill));
        let pen = ffi::CreatePen(ffi::PS_SOLID, 1, ffi::rgb_color(border));
        let old_brush = ffi::SelectObject(hdc, brush);
        let old_pen = ffi::SelectObject(hdc, pen);
        ffi::RoundRect(hdc, r.left, r.top, r.right, r.bottom, 10, 10);
        ffi::SelectObject(hdc, old_brush);
        ffi::SelectObject(hdc, old_pen);
        ffi::DeleteObject(brush);
        ffi::DeleteObject(pen);
    }
}

fn fill_rect(hdc: Hdc, r: &Rect, rgb: Rgb) {
    let raw = RECT::new(r.left, r.top, r.right, r.bottom);
    unsafe {
        let brush = ffi::CreateSolidBrush(ffi::rgb_color(rgb));
        ffi::FillRect(hdc, &raw, brush);
        ffi::DeleteObject(brush);
    }
}

fn make_font(px: i32, bold: bool) -> Handle {
    let face = ffi::to_wide(FONT_FACE);
    unsafe {
        ffi::CreateFontW(
            -px,
            0,
            0,
            0,
            if bold { 700 } else { 400 },
            0,
            0,
            0,
            1, // DEFAULT_CHARSET
            0,
            0,
            5, // CLEARTYPE_QUALITY
            0,
            face.as_ptr(),
        )
    }
}

fn draw_text(hdc: Hdc, text: &str, r: &Rect, px: i32, bold: bool, rgb: Rgb, fmt: u32) {
    if text.is_empty() || r.right <= r.left || r.bottom <= r.top {
        return;
    }
    let wide = ffi::to_wide(text);
    let mut rc = RECT::new(r.left, r.top, r.right, r.bottom);
    unsafe {
        let font = make_font(px, bold);
        let old_font = ffi::SelectObject(hdc, font);
        ffi::SetTextColor(hdc, ffi::rgb_color(rgb));
        ffi::SetBkMode(hdc, ffi::TRANSPARENT);
        ffi::DrawTextW(hdc, wide.as_ptr(), -1, &mut rc, fmt);
        ffi::SelectObject(hdc, old_font);
        ffi::DeleteObject(font);
    }
}

fn button(hdc: Hdc, r: &Rect, label: &str, fill: Rgb, border: Rgb, text_rgb: Rgb, px: i32, bold: bool) {
    round_box(hdc, r, fill, border);
    draw_text(hdc, label, r, px, bold, text_rgb, DT_CENTER_LINE);
}

fn checkbox(hdc: Hdc, r: &Rect, checked: bool, label: &str) {
    let box_r = layout::checkbox_box(*r);
    round_box(hdc, &box_r, PANEL_ALT, if checked { ACCENT_BORDER } else { BORDER });
    if checked {
        draw_text(hdc, "✓", &Rect::new(box_r.left - 1, box_r.top - 2, box_r.right + 1, box_r.bottom + 1), 12, true, ACCENT_BORDER, DT_CENTER_LINE);
    }
    let lbl = Rect::new(box_r.right + 6, r.top, r.right, r.bottom);
    draw_text(hdc, label, &lbl, 12, false, TEXT, DT_LINE);
}

fn draw_preview(hdc: Hdc, r: &Rect, shot: Option<(Handle, i32, i32)>, placeholder: &str) {
    match shot {
        Some((hbitmap, w, h)) if w > 0 && h > 0 => unsafe {
            let avail_w = (r.width() - 4).max(1);
            let avail_h = (r.height() - 4).max(1);
            // aspect-fit
            let (dw, dh) = if w * avail_h > h * avail_w {
                (avail_w, ((avail_w as i64 * h as i64 + w as i64 / 2) / w as i64) as i32)
            } else {
                (((avail_h as i64 * w as i64 + h as i64 / 2) / h as i64) as i32, avail_h)
            };
            let dx = r.left + 2 + (avail_w - dw) / 2;
            let dy = r.top + 2 + (avail_h - dh) / 2;
            let mem = ffi::CreateCompatibleDC(hdc);
            if mem != 0 {
                let old = ffi::SelectObject(mem, hbitmap);
                let old_mode = ffi::SetStretchBltMode(hdc, ffi::HALFTONE);
                ffi::StretchBlt(hdc, dx, dy, dw, dh, mem, 0, 0, w, h, ffi::SRCCOPY);
                ffi::SetStretchBltMode(hdc, old_mode);
                ffi::SelectObject(mem, old);
                ffi::DeleteDC(mem);
            }
        },
        _ => {
            round_box(hdc, r, PANEL_ALT, BORDER);
            draw_text(hdc, placeholder, r, 12, false, TEXT_MUTED, DT_CENTER_LINE);
        }
    }
}

fn draw_pad(hdc: Hdc, r: &Rect, markers: &[Marker], summary: &str, lang: &S) {
    round_box(hdc, r, PANEL, BORDER);
    let grid = layout::pad_grid_rect();
    unsafe {
        let pen = ffi::CreatePen(ffi::PS_SOLID, 1, ffi::rgb_color(GRID));
        let old_pen = ffi::SelectObject(hdc, pen);
        let mut x = grid.left;
        while x <= grid.right {
            ffi::MoveToEx(hdc, x, grid.top, std::ptr::null_mut());
            ffi::LineTo(hdc, x, grid.bottom);
            x += layout::PAD_GRID_STEP;
        }
        let mut y = grid.top;
        while y <= grid.bottom {
            ffi::MoveToEx(hdc, grid.left, y, std::ptr::null_mut());
            ffi::LineTo(hdc, grid.right, y);
            y += layout::PAD_GRID_STEP;
        }
        ffi::SelectObject(hdc, old_pen);
        ffi::DeleteObject(pen);
    }
    let gw = (grid.right - grid.left) as f64;
    let gh = (grid.bottom - grid.top) as f64;
    for m in markers {
        let mx = grid.left + (m.rel_x.clamp(0.0, 1.0) * gw).round() as i32;
        let my = grid.top + (m.rel_y.clamp(0.0, 1.0) * gh).round() as i32;
        let col = ffi::rgb_color(m.color);
        unsafe {
            let brush = ffi::CreateSolidBrush(col);
            let pen = ffi::CreatePen(ffi::PS_SOLID, 1, col);
            let old_brush = ffi::SelectObject(hdc, brush);
            let old_pen = ffi::SelectObject(hdc, pen);
            ffi::Ellipse(hdc, mx - 6, my - 6, mx + 6, my + 6);
            ffi::SelectObject(hdc, old_brush);
            ffi::SelectObject(hdc, old_pen);
            ffi::DeleteObject(brush);
            ffi::DeleteObject(pen);
        }
        let lr = Rect::new(mx + 8, my - 8, (mx + 64).min(grid.right), my + 8);
        draw_text(hdc, &lang.marker_label(m.index), &lr, 11, true, TEXT, DT_LINE);
    }
    let sr = layout::pad_summary_rect();
    draw_text(hdc, summary, &Rect::new(sr.left + 6, sr.top, sr.right - 6, sr.bottom), 12, false, TEXT_DIM, DT_LINE);
}

fn draw_log(hdc: Hdc, st: &PaintState) {
    let r = layout::log_rect();
    round_box(hdc, &r, PANEL, BORDER);
    let inner = Rect::new(r.left + 8, r.top + 4, r.right - 8, r.bottom - 4);
    let lines = log_view_lines();
    for (i, entry) in st.log.visible(st.log_scroll, lines).into_iter().enumerate() {
        let y = inner.top + i as i32 * layout::LINE_HEIGHT;
        let lr = Rect::new(inner.left, y, inner.right, y + layout::LINE_HEIGHT);
        draw_text(hdc, &entry.text, &lr, 12, false, entry.color, DT_LINE);
    }
    if st.log_scroll > 0 {
        let jr = layout::jump_rect();
        button(hdc, &jr, &st.lang.jump_bottom(st.unread), ACCENT, ACCENT_BORDER, TEXT, 12, true);
    }
}

fn draw(req: &PaintState, hdc: Hdc) {
    let lang = req.lang;
    fill_rect(hdc, &Rect::new(0, 0, layout::CLIENT_W, layout::CLIENT_H), BG);

    // top status line
    draw_text(hdc, req.status, &layout::status_rect(), 15, true, TEXT, DT_LINE);

    // badge + toggle
    let capture_fill = if req.capture_on { GREEN } else { RED };
    let capture_border = if req.capture_on { GREEN_BORDER } else { RED_BORDER };
    button(hdc, &layout::badge_rect(), &lang.badge(req.capture_on), capture_fill, capture_border, TEXT, 13, true);
    button(hdc, &layout::toggle_rect(), &lang.toggle_button(), PANEL_ALT, ACCENT_BORDER, TEXT, 12, true);

    // screenshot / simulate click buttons
    let shot_label = if req.shot_in_progress { lang.shot_button_busy() } else { lang.shot_button() };
    let shot_fill = if req.shot_in_progress { PANEL } else { ACCENT };
    let shot_border = if req.shot_in_progress { BORDER } else { ACCENT_BORDER };
    button(hdc, &layout::shot_rect(), &shot_label, shot_fill, shot_border, TEXT, 12, true);
    button(hdc, &layout::sim_rect(), &lang.sim_click_button(), PANEL_ALT, BORDER, TEXT, 12, true);

    // preview thumbnail
    let pr = layout::preview_rect();
    draw_preview(hdc, &pr, req.shot, &lang.preview_placeholder());

    // verdict banner
    let br = layout::banner_rect();
    let (bbg, bborder) = match req.banner_verdict {
        Some(v) => (v.banner_bg(), v.banner_border()),
        None => (crate::classifier::NEUTRAL_BG, crate::classifier::NEUTRAL_BORDER),
    };
    round_box(hdc, &br, bbg, bborder);
    draw_text(hdc, req.banner_title, &layout::banner_title_rect(), 15, true, TEXT, DT_LINE);
    draw_text(hdc, req.banner_detail, &layout::banner_detail_rect(), 12, false, TEXT_DIM, DT_LINE);

    // mock buttons, reset, stats
    for k in 0..3 {
        let count = match k {
            0 => req.counters.test_a,
            1 => req.counters.test_b,
            _ => req.counters.test_c,
        };
        button(hdc, &layout::mock_rect(k), &lang.mock_button_label(k, count), PANEL, BORDER, TEXT, 12, true);
    }
    button(hdc, &layout::reset_rect(), &lang.reset_button(), PANEL, BORDER, TEXT, 12, true);
    let sr = layout::stats_rect();
    draw_text(
        hdc,
        &lang.stats_line(req.stats),
        &Rect::new(sr.left, sr.top, sr.right, sr.bottom),
        12,
        false,
        TEXT_DIM,
        ffi::DT_LEFT | ffi::DT_WORDBREAK | ffi::DT_NOPREFIX,
    );

    // click pad
    draw_pad(hdc, &layout::pad_rect(), req.markers, req.pad_summary, lang);

    // input row
    draw_text(hdc, &lang.input_label(), &layout::input_label_rect(), 12, true, TEXT, DT_LINE);
    button(hdc, &layout::send_rect(), &lang.send_button(), ACCENT, ACCENT_BORDER, TEXT, 12, true);
    button(hdc, &layout::clear_input_rect(), &lang.clear_input_button(), PANEL_ALT, BORDER, TEXT, 12, true);
    round_box(hdc, &layout::recent_rect(), PANEL_ALT, BORDER);
    let rr = layout::recent_rect();
    draw_text(hdc, req.recent_text, &Rect::new(rr.left + 6, rr.top, rr.right - 6, rr.bottom), 12, false, TEXT_DIM, DT_LINE);

    // toolbar
    draw_text(hdc, &lang.log_header(), &layout::toolbar_header_rect(), 14, true, TEXT, DT_LINE);
    checkbox(hdc, &layout::ignore_rect(), req.ignore_moves, &lang.ignore_moves());
    checkbox(hdc, &layout::hide_up_rect(), req.hide_up, &lang.hide_up());
    button(hdc, &layout::copy_rect(), &lang.copy_logs(), PANEL_ALT, BORDER, TEXT, 12, true);
    button(hdc, &layout::clear_logs_rect(), &lang.clear_logs(), PANEL_ALT, BORDER, TEXT, 12, true);

    // log viewport
    draw_log(hdc, req);
}

/// Paint the main window: render into an off-screen bitmap, then blit in one go.
pub fn paint_main(hwnd: Hwnd, req: &PaintState) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = ffi::BeginPaint(hwnd, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut cr = RECT::default();
        ffi::GetClientRect(hwnd, &mut cr);
        let (w, h) = (cr.width().max(1), cr.height().max(1));
        let mem = ffi::CreateCompatibleDC(hdc);
        if mem == 0 {
            draw(req, hdc);
            ffi::EndPaint(hwnd, &ps);
            return;
        }
        let bmp = ffi::CreateCompatibleBitmap(hdc, w, h);
        let old = ffi::SelectObject(mem, bmp);
        draw(req, mem);
        ffi::BitBlt(hdc, 0, 0, w, h, mem, 0, 0, ffi::SRCCOPY);
        ffi::SelectObject(mem, old);
        ffi::DeleteObject(bmp);
        ffi::DeleteDC(mem);
        ffi::EndPaint(hwnd, &ps);
    }
}

/// Paint the zoom window with the full-size screenshot (aspect-fit, HALFTONE).
pub fn paint_zoom(hwnd: Hwnd, bmp: Option<&LoadedBitmap>) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = ffi::BeginPaint(hwnd, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut cr = RECT::default();
        ffi::GetClientRect(hwnd, &mut cr);
        fill_rect(hdc, &Rect::new(0, 0, cr.width(), cr.height()), (0.03, 0.03, 0.04));
        if let Some(b) = bmp {
            if b.width > 0 && b.height > 0 {
                let cw = cr.width().max(1);
                let ch = cr.height().max(1);
                let (dw, dh) = if b.width * ch > b.height * cw {
                    (cw, ((cw as i64 * b.height as i64 + b.width as i64 / 2) / b.width as i64).max(1) as i32)
                } else {
                    (((ch as i64 * b.width as i64 + b.height as i64 / 2) / b.height as i64).max(1) as i32, ch)
                };
                let dx = (cw - dw) / 2;
                let dy = (ch - dh) / 2;
                let mem = ffi::CreateCompatibleDC(hdc);
                if mem != 0 {
                    let old = ffi::SelectObject(mem, b.hbitmap);
                    let old_mode = ffi::SetStretchBltMode(hdc, ffi::HALFTONE);
                    ffi::StretchBlt(hdc, dx, dy, dw, dh, mem, 0, 0, b.width, b.height, ffi::SRCCOPY);
                    ffi::SetStretchBltMode(hdc, old_mode);
                    ffi::SelectObject(mem, old);
                    ffi::DeleteDC(mem);
                }
            }
        }
        ffi::EndPaint(hwnd, &ps);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_viewport_fits_lines() {
        let lines = log_view_lines();
        // 350px viewport, 18px line height, 8px padding -> 19 lines
        assert_eq!(lines, 19);
    }

    #[test]
    fn palette_colors_are_valid_triples() {
        for c in [BG, PANEL, PANEL_ALT, BORDER, TEXT, ACCENT, GREEN, RED] {
            assert_eq!(c.0 >= 0.0 && c.0 <= 1.0 && c.1 >= 0.0 && c.1 <= 1.0 && c.2 >= 0.0 && c.2 <= 1.0, true);
        }
    }
}
