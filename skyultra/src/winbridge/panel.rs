//! Panel window: geometry, hit testing and painting.
//! Layout and palette mirror reference/Skypro-pr17/windows/src/Skypro.App/SkyproPanelForm.cs,
//! extended with the Round 2 views (disclaimer, dashboard toggles, footer status, dialog overlay).
#![allow(dead_code)]

use crate::ffi;
use crate::gfx::{rgb, Canvas};
use crate::icon;
use crate::state::*;
use std::ffi::c_void;

pub const PANEL_W: i32 = 372;
pub const PANEL_H_READY: i32 = 277;
pub const PANEL_H_GATE: i32 = 359;
pub const PANEL_H_DISCLAIMER: i32 = 430;
const EDGE_MARGIN: i32 = 10;
const BAR_GAP: i32 = 8;

// Palette (PR17 SkyproPanelForm)
const CANVAS_TOP: u32 = rgb(0xFC, 0xFD, 0xFF);
const CANVAS_BOTTOM: u32 = rgb(0xF2, 0xF7, 0xFF);
const CARD_FILL: u32 = rgb(0xFF, 0xFF, 0xFF);
const CARD_BORDER: u32 = rgb(0xDE, 0xE8, 0xF5);
const PANEL_BORDER: u32 = rgb(0xCC, 0xDB, 0xF0);
const INK_PRIMARY: u32 = rgb(0x14, 0x1C, 0x2E);
const INK_SECONDARY: u32 = rgb(0x6B, 0x78, 0x8F);
const INK_TERTIARY: u32 = rgb(0x8F, 0x9C, 0xB0);
const SKY_BLUE: u32 = rgb(0x1A, 0x75, 0xFC);
const EMERALD: u32 = rgb(0x0D, 0xAD, 0x73);
const AMBER: u32 = rgb(0xC2, 0x70, 0x0F);
const AMBER_BG: u32 = rgb(0xFC, 0xF0, 0xD9);
const PILL_READY_BG: u32 = rgb(0xE3, 0xF7, 0xEF);
const TOGGLE_OFF: u32 = rgb(0xF0, 0xF4, 0xFA);
const DANGER: u32 = rgb(0xD9, 0x3B, 0x3B);
const CRIMSON: u32 = rgb(0xDC, 0x26, 0x26);
const BADGE_BG: u32 = rgb(0xE6, 0xF0, 0xFE);

// Text flags
const L: u32 = ffi::DT_LEFT | ffi::DT_SINGLELINE | ffi::DT_VCENTER | ffi::DT_NOPREFIX;
const LE: u32 = L | ffi::DT_END_ELLIPSIS;
const R: u32 = ffi::DT_RIGHT | ffi::DT_SINGLELINE | ffi::DT_VCENTER | ffi::DT_NOPREFIX;
const C: u32 = ffi::DT_CENTER | ffi::DT_SINGLELINE | ffi::DT_VCENTER | ffi::DT_NOPREFIX;
const WRAP: u32 = ffi::DT_LEFT | ffi::DT_WORDBREAK | ffi::DT_NOPREFIX;

pub fn panel_height(ready: bool) -> i32 {
    if ready { PANEL_H_READY } else { PANEL_H_GATE }
}

pub fn footer_y(ready: bool) -> i32 {
    58 + if ready { 166 } else { 248 } + 8
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Disclaimer,
    Gate,
    Dashboard,
}

/// Snapshot of what the panel draws from (texts + state + flags).
pub struct Ctx<'a> {
    pub texts: &'a [String],
    pub st: &'a WbState,
    pub flags: u32,
    pub menu_flags: u32,
    pub update_ver: &'a str,
}

impl<'a> Ctx<'a> {
    /// Old Rattle never calls wb_set_flags: derive the view from state only.
    pub fn legacy(&self) -> bool {
        self.flags == 0
    }

    pub fn view(&self) -> View {
        if self.legacy() {
            if self.st.ready != 0 {
                View::Dashboard
            } else {
                View::Gate
            }
        } else {
            // The view bits live at FLAG_VIEW_SHIFT: shift before comparing with the
            // VIEW_* constants (which are unshifted 0/1/2).
            match (self.flags & FLAG_VIEW_MASK) >> FLAG_VIEW_SHIFT {
                VIEW_GATE => View::Gate,
                VIEW_DASHBOARD => View::Dashboard,
                _ => View::Disclaimer,
            }
        }
    }

    /// Disclaimer re-opened from the menu (accepted already): the close button, no agree/quit.
    pub fn review(&self) -> bool {
        self.view() == View::Disclaimer && (self.flags & FLAG_DISCLAIMER_VISIBLE) == 0
    }

    pub fn height(&self) -> i32 {
        match self.view() {
            View::Disclaimer => PANEL_H_DISCLAIMER,
            View::Gate => PANEL_H_GATE,
            View::Dashboard => PANEL_H_READY,
        }
    }

    pub fn slot(&self, i: usize) -> &'a str {
        self.texts.get(i).map(|s| s.as_str()).unwrap_or("")
    }

    /// First non-empty of a list of slots, else "".
    pub fn slot_any(&self, slots: &[usize]) -> &'a str {
        for &i in slots {
            let s = self.slot(i);
            if !s.is_empty() {
                return s;
            }
        }
        ""
    }

    /// Effective menu flags: explicit bits when Rattle set them, else derived from WbState.
    /// WP-I: a 0 mask is a legitimate explicit value (e.g. gate view with auto-update
    /// unchecked), so "explicit" is judged by `legacy()` (flags == 0) rather than by
    /// `menu_flags != 0`.
    pub fn menu_flags_eff(&self) -> u32 {
        if !self.legacy() {
            return self.menu_flags;
        }
        let mut m = 0;
        if self.st.ready != 0 {
            m |= MENU_FLAG_TOGGLE_ALL_ENABLED;
            if self.st.mirror_on != 0 && self.st.vhid_on != 0 {
                m |= MENU_FLAG_TOGGLE_ALL_CHECKED;
            }
        }
        m | MENU_FLAG_AUTO_UPDATE_CHECKED
    }

    /// Footer status text (left end of the footer bar). Derived from the view/state
    /// first: Rattle fills every slot of its text table, so a non-empty
    /// `SLOT_FOOTER_STATUS` is not a signal that Rattle chose the state text itself.
    pub fn footer_status(&self) -> &'a str {
        let derived = match self.view() {
            View::Disclaimer => SLOT_FOOTER_DISCLAIMER,
            View::Gate => SLOT_FOOTER_SETUP,
            View::Dashboard => match (self.st.mirror_on != 0, self.st.vhid_on != 0) {
                (true, true) => SLOT_FOOTER_RUNNING,
                (true, false) => SLOT_FOOTER_MIRROR_ONLY,
                (false, true) => SLOT_FOOTER_HID_ONLY,
                (false, false) => SLOT_FOOTER_PAUSED,
            },
        };
        let s = self.slot(derived);
        if !s.is_empty() {
            return s;
        }
        let explicit = self.slot(SLOT_FOOTER_STATUS);
        if !explicit.is_empty() {
            return explicit;
        }
        if self.st.ready == 0 {
            self.slot(SLOT_FOOTER_SETUP)
        } else {
            self.slot(SLOT_FOOTER_RUNNING)
        }
    }

    /// The one filled text among `variants`, when Rattle drives the substate by filling
    /// only the matching slot (all-empty or several-filled means "static text table").
    fn single_variant(&self, variants: &[usize]) -> Option<&'a str> {
        let mut found: Option<&'a str> = None;
        for &i in variants {
            let s = self.slot(i);
            if s.is_empty() {
                continue;
            }
            if found.is_some() {
                return None; // more than one filled: a static table, not a state signal
            }
            found = Some(s);
        }
        found
    }

    /// Spinner/ready/missing classification. The four text substates (ready / not
    /// active / version mismatch / missing) travel through `row3_sub()`/`row3_action()`.
    pub fn row3_state(&self) -> Row3 {
        if self.flags & FLAG_DRIVER_BUSY != 0 {
            Row3::Busy
        } else if self.st.vhid_ok != 0 {
            Row3::Ready
        } else {
            Row3::Missing
        }
    }

    /// Subtitle text for the third gate row (driver substate).
    pub fn row3_sub(&self) -> &'a str {
        if self.flags & FLAG_DRIVER_BUSY != 0 {
            let busy = self.slot(SLOT_ROW3_SUB_BUSY);
            if !busy.is_empty() {
                return busy;
            }
        }
        // Rattle-driven substate: exactly one variant slot filled.
        if let Some(v) = self.single_variant(&ROW3_SUB_VARIANTS) {
            return v;
        }
        // Legacy dynamic slot (e.g. "已就绪 (<backend>)"), then static fallbacks.
        let legacy = self.slot(SLOT_ROW3_SUB);
        if !legacy.is_empty() {
            return legacy;
        }
        if self.st.vhid_ok != 0 {
            let r = self.slot(SLOT_ROW3_SUB_READY);
            if !r.is_empty() {
                return r;
            }
        } else {
            let m = self.slot(SLOT_ROW3_SUB_MISSING);
            if !m.is_empty() {
                return m;
            }
        }
        legacy
    }

    /// Action button text for the third gate row, None when the row shows no button.
    pub fn row3_action(&self) -> Option<&'a str> {
        if self.flags & FLAG_DRIVER_BUSY != 0 || self.st.vhid_ok != 0 {
            return None;
        }
        if let Some(v) = self.single_variant(&ROW3_ACTION_VARIANTS) {
            return Some(v);
        }
        let legacy = self.slot(SLOT_ROW3_ACTION);
        if !legacy.is_empty() {
            return Some(legacy);
        }
        match self.row3_state() {
            Row3::Ready | Row3::Busy => None,
            Row3::Restart => non_empty(self.slot(SLOT_ROW3_ACTION_RESTART)),
            Row3::Reinstall => non_empty(self.slot(SLOT_ROW3_ACTION_REINSTALL)),
            Row3::Missing => non_empty(self.slot(SLOT_ROW3_ACTION_INSTALL)),
        }
    }
}

const ROW3_SUB_VARIANTS: [usize; 5] = [
    SLOT_ROW3_SUB_READY,
    SLOT_ROW3_SUB_NOT_ACTIVE,
    SLOT_ROW3_SUB_VERSION_MISMATCH,
    SLOT_ROW3_SUB_MISSING,
    SLOT_ROW3_SUB_BUSY,
];
const ROW3_ACTION_VARIANTS: [usize; 3] = [
    SLOT_ROW3_ACTION_RESTART,
    SLOT_ROW3_ACTION_REINSTALL,
    SLOT_ROW3_ACTION_INSTALL,
];

fn non_empty(s: &str) -> Option<&str> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row3 {
    Busy,
    Ready,
    Restart,
    Reinstall,
    Missing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    None,
    Test,
    CopyLogs,
    More,
    ToggleMirror,
    ToggleVhid,
    Row1Action,
    Row2Action,
    Row3Action,
    DisclaimerAgree,
    DisclaimerQuit,
    ReviewClose,
    DlgConfirm,
    DlgCancel,
}

const DASH_BX: i32 = 14;
const DASH_BY: i32 = 58;
const TOGGLE_X: i32 = DASH_BX + 228;
const TOGGLE_W: i32 = 104;

// A18 confirm-dialog card geometry. 340x226 fits inside every panel view (the
// shortest is the dashboard at 277 px) and leaves room for the macOS-length body
// (intro + three bullets + closing sentence; worst case 10 wrapped lines of 11 px
// Segoe UI = 130 px, measured with DrawTextW DT_CALCRECT).
const DLG_W: i32 = 340;
const DLG_H: i32 = 226;
const DLG_TEXT_X: i32 = 18;
const DLG_TEXT_W: i32 = 304;
const DLG_TITLE_Y: i32 = 14;
const DLG_BODY_Y: i32 = 40;
const DLG_BODY_H: i32 = 132;
const DLG_BTN_X_CANCEL: i32 = 16;
const DLG_BTN_X_CONFIRM: i32 = 178;
const DLG_BTN_Y: i32 = 180;
const DLG_BTN_W: i32 = 146;
const DLG_BTN_H: i32 = 32;

fn in_rect(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool {
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

fn dlg_origin(h: i32) -> (i32, i32) {
    ((PANEL_W - DLG_W) / 2, (h - DLG_H) / 2)
}

pub fn hit_test(ctx: &Ctx, dlg_open: bool, x: i32, y: i32) -> Hit {
    if dlg_open {
        let (dx, dy) = dlg_origin(ctx.height());
        if in_rect(x, y, dx + DLG_BTN_X_CANCEL, dy + DLG_BTN_Y, DLG_BTN_W, DLG_BTN_H) {
            return Hit::DlgCancel;
        }
        if in_rect(x, y, dx + DLG_BTN_X_CONFIRM, dy + DLG_BTN_Y, DLG_BTN_W, DLG_BTN_H) {
            return Hit::DlgConfirm;
        }
        return Hit::None;
    }
    match ctx.view() {
        View::Disclaimer => {
            if ctx.review() {
                if in_rect(x, y, DASH_BX + 72, 356, 200, 32) {
                    return Hit::ReviewClose;
                }
            } else {
                if in_rect(x, y, DASH_BX + 14, 356, 154, 32) {
                    return Hit::DisclaimerAgree;
                }
                if in_rect(x, y, DASH_BX + 172, 356, 154, 32) {
                    return Hit::DisclaimerQuit;
                }
            }
            Hit::None
        }
        View::Gate => {
            let fy = footer_y(false);
            if y >= fy && y < fy + 32 {
                if in_rect(x, y, 126, fy, 104, 32) {
                    return Hit::Test;
                }
                if in_rect(x, y, 236, fy, 82, 32) {
                    return Hit::CopyLogs;
                }
                if in_rect(x, y, 322, fy, 36, 32) {
                    return Hit::More;
                }
            }
            for i in 0..3 {
                let rowtop = DASH_BY + 7 + i * 64;
                if in_rect(x, y, DASH_BX + 260, rowtop + 18, 72, 28) {
                    return match i {
                        0 => {
                            if ctx.st.capture_ok == 0 && !ctx.slot(SLOT_ROW1_ACTION).is_empty() {
                                Hit::Row1Action
                            } else {
                                Hit::None
                            }
                        }
                        1 => {
                            let act = ctx.slot_any(&[SLOT_ROW2_ACTION, SLOT_ROW2_ACTION_GRANT]);
                            if ctx.st.hooks_ok == 0 && !act.is_empty() {
                                Hit::Row2Action
                            } else {
                                Hit::None
                            }
                        }
                        _ => {
                            if ctx.row3_action().is_some() {
                                Hit::Row3Action
                            } else {
                                Hit::None
                            }
                        }
                    };
                }
            }
            Hit::None
        }
        View::Dashboard => {
            let fy = footer_y(true);
            if y >= fy && y < fy + 32 {
                if in_rect(x, y, 126, fy, 104, 32) {
                    return Hit::Test;
                }
                if in_rect(x, y, 236, fy, 82, 32) {
                    return Hit::CopyLogs;
                }
                if in_rect(x, y, 322, fy, 36, 32) {
                    return Hit::More;
                }
            }
            for i in 0..2 {
                let rowtop = DASH_BY + i * 66;
                if in_rect(x, y, TOGGLE_X, rowtop + 10, TOGGLE_W, 46) {
                    return if i == 0 { Hit::ToggleMirror } else { Hit::ToggleVhid };
                }
            }
            Hit::None
        }
    }
}

/// PR17 PanelGeometry.AnchoredFrame: place the panel next to the cursor, on the taskbar's edge.
pub fn anchored_frame(w: i32, h: i32, anchor: ffi::POINT, mon: &ffi::RECT, work: &ffi::RECT) -> (i32, i32) {
    let taskbar_top = work.top > mon.top;
    let taskbar_left = work.left > mon.left;
    let taskbar_right = work.right < mon.right;
    let mut x;
    let mut y;
    if taskbar_top {
        x = anchor.x - w / 2;
        y = work.top + BAR_GAP;
    } else if taskbar_left {
        x = work.left + BAR_GAP;
        y = anchor.y - h / 2;
    } else if taskbar_right {
        x = work.right - w - BAR_GAP;
        y = anchor.y - h / 2;
    } else {
        x = anchor.x - w / 2;
        y = work.bottom - h - BAR_GAP;
    }
    if x > work.right - w - EDGE_MARGIN {
        x = work.right - w - EDGE_MARGIN;
    }
    if x < work.left + EDGE_MARGIN {
        x = work.left + EDGE_MARGIN;
    }
    if y > work.bottom - h - EDGE_MARGIN {
        y = work.bottom - h - EDGE_MARGIN;
    }
    if y < work.top + EDGE_MARGIN {
        y = work.top + EDGE_MARGIN;
    }
    (x, y)
}

/// COLORREF is 0x00BBGGRR; canvas colours are 0x00RRGGBB.
pub(crate) fn colorref(c: u32) -> u32 {
    ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

pub(crate) struct Layer {
    pub(crate) hdc: ffi::HDC,
    fonts: Vec<ffi::HFONT>,
    /// When > 0, text colours are blended towards INK_PRIMARY by this factor so text
    /// matches the dimmed bitmap behind an open confirm dialog.
    pub(crate) dim_a: f32,
}

impl Layer {
    pub(crate) unsafe fn font(&mut self, px: i32, weight: i32, face: &str) -> ffi::HFONT {
        let f = ffi::wide(face);
        let h = ffi::CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, f.as_ptr());
        self.fonts.push(h);
        h
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn text(&self, font: ffi::HFONT, s: &str, color: u32, x: i32, y: i32, w: i32, h: i32, flags: u32) {
        if s.is_empty() || font == 0 {
            return;
        }
        let color = if self.dim_a > 0.0 { dimmed_color(color, self.dim_a) } else { color };
        let prev = ffi::SelectObject(self.hdc, font);
        ffi::SetBkMode(self.hdc, ffi::TRANSPARENT);
        ffi::SetTextColor(self.hdc, colorref(color));
        let mut rc = ffi::RECT { left: x, top: y, right: x + w, bottom: y + h };
        let u = ffi::wide_raw(s);
        ffi::DrawTextW(self.hdc, u.as_ptr(), u.len() as i32, &mut rc, flags);
        ffi::SelectObject(self.hdc, prev);
    }

    pub(crate) unsafe fn destroy(&mut self) {
        for f in self.fonts.drain(..) {
            ffi::DeleteObject(f);
        }
    }
}

/// Blit a canvas into `hwnd`'s paint DC and run GDI text drawing on top.
pub(crate) unsafe fn blit_and_draw(hwnd: ffi::HWND, c: &Canvas, draw: impl FnOnce(&mut Layer)) {
    let w = c.w;
    let h = c.h;
    let mut ps: ffi::PAINTSTRUCT = std::mem::zeroed();
    let hdc = ffi::BeginPaint(hwnd, &mut ps);
    if hdc == 0 {
        return;
    }
    let mem = ffi::CreateCompatibleDC(hdc);
    let hdr = ffi::BITMAPINFOHEADER {
        biSize: 40,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: 0,
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let hbm = ffi::CreateDIBSection(hdc, &hdr, ffi::DIB_RGB_COLORS, &mut bits, 0, 0);
    if hbm != 0 && !bits.is_null() {
        std::ptr::copy_nonoverlapping(c.px.as_ptr() as *const u8, bits as *mut u8, c.px.len() * 4);
        let old = ffi::SelectObject(mem, hbm);
        let mut lay = Layer { hdc: mem, fonts: Vec::new(), dim_a: 0.0 };
        draw(&mut lay);
        lay.destroy();
        ffi::BitBlt(hdc, 0, 0, w, h, mem, 0, 0, ffi::SRCCOPY);
        ffi::SelectObject(mem, old);
        ffi::DeleteObject(hbm);
    }
    ffi::DeleteDC(mem);
    ffi::EndPaint(hwnd, &ps);
}

const ICON_SIZE: i32 = 32;

/// Blend the premultiplied BGRA paper-plane icon onto the canvas (solid + green dot).
fn blit_icon(c: &mut Canvas, ox: i32, oy: i32) {
    let buf = icon::logo_bgra();
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let i = ((y * ICON_SIZE + x) * 4) as usize;
            let a = buf[i + 3] as u32;
            if a == 0 {
                continue;
            }
            let px = ox + x;
            let py = oy + y;
            if px < 0 || py < 0 || px >= c.w || py >= c.h {
                continue;
            }
            let idx = (py * c.w + px) as usize;
            let dst = c.px[idx];
            let inv = 255 - a;
            let mix = |s: u32, d: u32| -> u32 { (s + (d * inv + 127) / 255).min(255) };
            let sb = buf[i] as u32;
            let sg = buf[i + 1] as u32;
            let sr = buf[i + 2] as u32;
            c.px[idx] = rgb(
                mix(sr, (dst >> 16) & 0xFF),
                mix(sg, (dst >> 8) & 0xFF),
                mix(sb, dst & 0xFF),
            );
        }
    }
}

/// Mix a canvas colour towards INK_PRIMARY by `a` (the same blend as `dim`).
fn dimmed_color(color: u32, a: f32) -> u32 {
    let inv = 1.0 - a;
    let m = |c: u32, t: u32| -> u32 { (((c as f32) * inv + (t as f32) * a).round() as u32).min(255) };
    rgb(
        m((color >> 16) & 0xFF, (INK_PRIMARY >> 16) & 0xFF),
        m((color >> 8) & 0xFF, (INK_PRIMARY >> 8) & 0xFF),
        m(color & 0xFF, INK_PRIMARY & 0xFF),
    )
}

fn dim(c: &mut Canvas, a: f32) {
    let inv = 1.0 - a;
    let tr = ((INK_PRIMARY >> 16) & 0xFF) as f32;
    let tg = ((INK_PRIMARY >> 8) & 0xFF) as f32;
    let tb = (INK_PRIMARY & 0xFF) as f32;
    for p in c.px.iter_mut() {
        let d = *p;
        let r = ((((d >> 16) & 0xFF) as f32) * inv + tr * a).round() as u32;
        let g = ((((d >> 8) & 0xFF) as f32) * inv + tg * a).round() as u32;
        let b = (((d & 0xFF) as f32) * inv + tb * a).round() as u32;
        *p = rgb(r.min(255), g.min(255), b.min(255));
    }
}

pub fn paint(hwnd: ffi::HWND, ctx: &Ctx, dlg_open: bool) {
    let view = ctx.view();
    let st = ctx.st;
    let w = PANEL_W;
    let h = ctx.height();
    let mut c = Canvas::new(w, h);
    c.grad_v(CANVAS_TOP, CANVAS_BOTTOM);
    c.fill_rect(0, 0, w, 1, PANEL_BORDER);
    c.fill_rect(0, h - 1, w, 1, PANEL_BORDER);
    c.fill_rect(0, 0, 1, h, PANEL_BORDER);
    c.fill_rect(w - 1, 0, 1, h, PANEL_BORDER);

    // ---------- Header ----------
    c.round_rect(14, 14, 34, 34, 8, SKY_BLUE);
    blit_icon(&mut c, 15, 15);
    let (pill_bg, pill_fg) = if view == View::Disclaimer && !ctx.review() {
        (AMBER_BG, AMBER)
    } else if st.ready != 0 {
        (PILL_READY_BG, EMERALD)
    } else {
        (AMBER_BG, AMBER)
    };
    c.round_rect(284, 19, 74, 24, 12, pill_bg);

    let (bx, by) = (DASH_BX, DASH_BY);
    let mut spy: i32 = -1; // y of the dialog card, -1 = no dialog
    match view {
        View::Disclaimer => {
            // ---------- Disclaimer card ----------
            c.round_rect(bx, by, 344, 336, 12, CARD_FILL);
            c.round_rect_stroke(bx, by, 344, 336, 12, 1.0, CARD_BORDER);
            for i in 0..3 {
                let ptop = by + 106 + i * 62;
                c.circle((bx + 18) as f32, (ptop + 8) as f32, 2.5, SKY_BLUE);
            }
            if ctx.review() {
                c.round_rect(bx + 72, 356, 200, 32, 8, SKY_BLUE);
            } else {
                c.round_rect(bx + 14, 356, 154, 32, 8, SKY_BLUE);
                c.round_rect(bx + 172, 356, 154, 32, 8, CARD_FILL);
                c.round_rect_stroke(bx + 172, 356, 154, 32, 8, 1.0, CARD_BORDER);
            }
        }
        View::Gate => {
            // ---------- Setup gate ----------
            c.round_rect(bx, by, 344, 206, 12, CARD_FILL);
            c.round_rect_stroke(bx, by, 344, 206, 12, 1.0, CARD_BORDER);
            let oks = gate_row_ok(ctx);
            for i in 0..3usize {
                let rowtop = by + 7 + (i as i32) * 64;
                let ok = oks[i];
                c.circle((bx + 17) as f32, (rowtop + 31) as f32, 5.0, if ok { EMERALD } else { AMBER });
                if i < 2 {
                    c.fill_rect(bx + 12, rowtop + 63, 320, 1, CARD_BORDER);
                }
                if !ok && gate_row_action(ctx, i).is_some() {
                    c.round_rect(bx + 260, rowtop + 18, 72, 28, 8, SKY_BLUE);
                }
            }
            if ctx.row3_state() == Row3::Busy {
                draw_spinner(&mut c, (bx + 296) as f32, (by + 7 + 2 * 64 + 32) as f32);
            }
            // Footer buttons
            let fy = footer_y(false);
            let (test_fill, _) = test_button_colors(ctx);
            c.round_rect(126, fy, 104, 32, 8, test_fill);
            c.round_rect(236, fy, 82, 32, 8, CARD_FILL);
            c.round_rect_stroke(236, fy, 82, 32, 8, 1.0, CARD_BORDER);
            c.round_rect(322, fy, 36, 32, 8, CARD_FILL);
            c.round_rect_stroke(322, fy, 36, 32, 8, 1.0, CARD_BORDER);
        }
        View::Dashboard => {
            // ---------- Ready dashboard ----------
            c.round_rect(bx, by, 344, 134, 12, CARD_FILL);
            c.round_rect_stroke(bx, by, 344, 134, 12, 1.0, CARD_BORDER);
            c.fill_rect(bx + 12, by + 65, 320, 1, CARD_BORDER);
            c.round_rect(bx + 168, by + 66 + 14, 46, 16, 8, BADGE_BG); // IOHID badge on row 2
            let toggles = [st.mirror_on != 0, st.vhid_on != 0];
            for i in 0..2usize {
                let rowtop = by + (i as i32) * 66;
                let on = toggles[i];
                let (tx, ty) = (bx + 286, rowtop + 21);
                if on {
                    c.round_rect(tx, ty, 42, 24, 12, EMERALD);
                } else {
                    c.round_rect(tx, ty, 42, 24, 12, TOGGLE_OFF);
                    c.round_rect_stroke(tx, ty, 42, 24, 12, 1.0, CARD_BORDER);
                }
                let kx = tx as f32 + if on { 31.0 } else { 11.0 };
                c.circle(kx, (ty + 12) as f32, 8.5, CARD_FILL);
            }
            // Footer buttons
            let fy = footer_y(true);
            let (test_fill, _) = test_button_colors(ctx);
            c.round_rect(126, fy, 104, 32, 8, test_fill);
            c.round_rect(236, fy, 82, 32, 8, CARD_FILL);
            c.round_rect_stroke(236, fy, 82, 32, 8, 1.0, CARD_BORDER);
            c.round_rect(322, fy, 36, 32, 8, CARD_FILL);
            c.round_rect_stroke(322, fy, 36, 32, 8, 1.0, CARD_BORDER);
        }
    }

    // ---------- Confirm dialog overlay ----------
    if dlg_open {
        dim(&mut c, 0.32);
        let (dx, dy) = dlg_origin(h);
        spy = dy;
        c.round_rect(dx, dy, DLG_W, DLG_H, 12, CARD_FILL);
        c.round_rect_stroke(dx, dy, DLG_W, DLG_H, 12, 1.0, PANEL_BORDER);
        c.round_rect(dx + DLG_BTN_X_CANCEL, dy + DLG_BTN_Y, DLG_BTN_W, DLG_BTN_H, 8, CARD_FILL);
        c.round_rect_stroke(dx + DLG_BTN_X_CANCEL, dy + DLG_BTN_Y, DLG_BTN_W, DLG_BTN_H, 8, 1.0, CARD_BORDER);
        c.round_rect(dx + DLG_BTN_X_CONFIRM, dy + DLG_BTN_Y, DLG_BTN_W, DLG_BTN_H, 8, DANGER);
    }

    // ---------- Text layer ----------
    unsafe {
        blit_and_draw(hwnd, &c, |lay| {
            // Text drawn over the dimmed bitmap must be dimmed the same way as the
            // canvas; the confirm-dialog texts reset this to 0 so they stay crisp.
            if dlg_open {
                lay.dim_a = 0.32;
                // View texts must not bleed through the dialog card: clip them out of
                // the card rectangle until the dialog texts are drawn.
                let (dx, dy) = dlg_origin(h);
                ffi::ExcludeClipRect(lay.hdc, dx, dy, dx + DLG_W, dy + DLG_H);
            }
            let f_title = lay.font(16, ffi::FW_BOLD, "Segoe UI");
            let f_ver = lay.font(11, ffi::FW_BOLD, "Consolas");
            let f_sub = lay.font(11, ffi::FW_NORMAL, "Segoe UI");
            let f_sub_b = lay.font(11, ffi::FW_BOLD, "Segoe UI");
            let f_row = lay.font(13, ffi::FW_BOLD, "Segoe UI");
            let f_btn = lay.font(12, ffi::FW_SEMIBOLD, "Segoe UI");
            let f_stats = lay.font(10, ffi::FW_NORMAL, "Consolas");
            let f_small = lay.font(10, ffi::FW_SEMIBOLD, "Segoe UI");
            let f_dtitle = lay.font(15, ffi::FW_BOLD, "Segoe UI");
            let f_dlg_title = lay.font(13, ffi::FW_BOLD, "Segoe UI");
            let f_badge = lay.font(9, ffi::FW_BOLD, "Segoe UI");

            // Header
            lay.text(f_title, ctx.slot(SLOT_TITLE), INK_PRIMARY, 56, 12, 120, 18, L);
            lay.text(f_ver, ctx.slot(SLOT_VERSION), INK_TERTIARY, 120, 17, 60, 14, L);
            lay.text(f_sub, ctx.slot(SLOT_SUBTITLE), INK_SECONDARY, 56, 33, 212, 18, LE);
            let pill_text = if view == View::Disclaimer && !ctx.review() {
                ctx.slot(SLOT_DISCLAIMER_PILL)
            } else {
                ctx.slot(SLOT_PILL)
            };
            lay.text(f_sub_b, pill_text, pill_fg, 284, 19, 74, 24, C);

            match view {
                View::Disclaimer => {
                    let title = if ctx.review() {
                        ctx.slot_any(&[SLOT_DISCLAIMER_REVIEW_TITLE, SLOT_DISCLAIMER_TITLE])
                    } else {
                        ctx.slot(SLOT_DISCLAIMER_TITLE)
                    };
                    lay.text(f_dtitle, title, INK_PRIMARY, bx + 14, by + 12, 316, 22, LE);
                    lay.text(f_sub, ctx.slot(SLOT_DISCLAIMER_SUB), INK_SECONDARY, bx + 14, by + 36, 316, 16, LE);
                    lay.text(f_sub, ctx.slot(SLOT_DISCLAIMER_BODY), INK_SECONDARY, bx + 14, by + 56, 316, 44, WRAP);
                    for i in 0..3usize {
                        let ptop = by + 106 + (i as i32) * 62;
                        lay.text(f_row, ctx.slot(SLOT_DISCLAIMER_POINT1_TITLE + i * 2), INK_PRIMARY, bx + 26, ptop, 304, 16, LE);
                        lay.text(f_sub, ctx.slot(SLOT_DISCLAIMER_POINT1_DETAIL + i * 2), INK_SECONDARY, bx + 26, ptop + 18, 304, 34, WRAP);
                    }
                    if ctx.review() {
                        lay.text(f_btn, ctx.slot(SLOT_DISCLAIMER_REVIEW_CLOSE), rgb(0xFF, 0xFF, 0xFF), bx + 72, 356, 200, 32, C);
                    } else {
                        let agree = ctx.slot_any(&[SLOT_DISCLAIMER_AGREE, SLOT_FOOTER_AGREE]);
                        lay.text(f_btn, agree, rgb(0xFF, 0xFF, 0xFF), bx + 14, 356, 154, 32, C);
                        lay.text(f_btn, ctx.slot(SLOT_DISCLAIMER_QUIT), INK_SECONDARY, bx + 172, 356, 154, 32, C);
                    }
                    lay.text(f_sub, ctx.footer_status(), INK_SECONDARY, 14, 402, 344, 18, C);
                }
                View::Gate => {
                    let title_slots = [SLOT_ROW1_TITLE, SLOT_ROW2_TITLE, SLOT_ROW3_TITLE];
                    let oks = gate_row_ok(ctx);
                    let sub_slots: [&[usize]; 3] = [
                        &[SLOT_ROW1_SUB, SLOT_ROW1_STATUS],
                        &[SLOT_ROW2_SUB, SLOT_ROW2_STATUS],
                        &[],
                    ];
                    for i in 0..3 {
                        let rowtop = by + 7 + (i as i32) * 64;
                        let ok = oks[i];
                        lay.text(f_row, ctx.slot(title_slots[i]), INK_PRIMARY, bx + 30, rowtop + 10, 226, 20, LE);
                        let sub = if i == 2 {
                            ctx.row3_sub()
                        } else {
                            ctx.slot_any(sub_slots[i])
                        };
                        lay.text(f_sub, sub, if ok { EMERALD } else { INK_SECONDARY }, bx + 30, rowtop + 32, 226, 18, LE);
                        if let Some(act) = gate_row_action(ctx, i) {
                            lay.text(f_btn, act, rgb(0xFF, 0xFF, 0xFF), bx + 260, rowtop + 18, 72, 28, C);
                        }
                    }
                    lay.text(f_sub, ctx.slot(SLOT_NOTE), INK_SECONDARY, bx + 2, by + 212, 340, 34, WRAP);
                    draw_footer_text(lay, ctx, false, f_sub, f_btn, f_small);
                }
                View::Dashboard => {
                    let title_slots = [SLOT_DASH_MIRROR_TITLE, SLOT_DASH_VHID_TITLE];
                    let sub_slots = [SLOT_DASH_MIRROR_SUB, SLOT_DASH_VHID_SUB];
                    let toggles = [st.mirror_on != 0, st.vhid_on != 0];
                    for i in 0..2usize {
                        let rowtop = by + (i as i32) * 66;
                        let on = toggles[i];
                        let title_w = if i == 1 { 150 } else { 226 };
                        lay.text(f_row, ctx.slot(title_slots[i]), INK_PRIMARY, bx + 14, rowtop + 10, title_w, 20, LE);
                        if i == 1 {
                            lay.text(f_badge, "IOHID", SKY_BLUE, bx + 168, rowtop + 14, 46, 16, C);
                        }
                        lay.text(f_sub, ctx.slot(sub_slots[i]), INK_SECONDARY, bx + 14, rowtop + 32, 226, 18, LE);
                        let (lbl_slot, lbl_color) = if on { (SLOT_TOGGLE_ON, EMERALD) } else { (SLOT_TOGGLE_OFF, INK_SECONDARY) };
                        lay.text(f_sub_b, ctx.slot(lbl_slot), lbl_color, bx + 228, rowtop + 21, 52, 24, R);
                    }
                    lay.text(f_stats, ctx.slot(SLOT_STATS), INK_TERTIARY, bx + 4, by + 142, 340, 16, L);
                    draw_footer_text(lay, ctx, true, f_sub, f_btn, f_small);
                }
            }

            if spy >= 0 {
                ffi::SelectClipRgn(lay.hdc, 0);
                lay.dim_a = 0.0;
                let (dx, dy) = (dlg_origin(h).0, spy);
                lay.text(f_dlg_title, ctx.slot(SLOT_DLG_UNINSTALL_TITLE), INK_PRIMARY, dx + DLG_TEXT_X, dy + DLG_TITLE_Y, DLG_TEXT_W, 20, LE);
                lay.text(f_sub, ctx.slot(SLOT_DLG_UNINSTALL_BODY), INK_SECONDARY, dx + DLG_TEXT_X, dy + DLG_BODY_Y, DLG_TEXT_W, DLG_BODY_H, WRAP);
                lay.text(f_btn, ctx.slot(SLOT_DLG_CANCEL), INK_SECONDARY, dx + DLG_BTN_X_CANCEL, dy + DLG_BTN_Y, DLG_BTN_W, DLG_BTN_H, C);
                lay.text(f_btn, ctx.slot(SLOT_DLG_CONFIRM), rgb(0xFF, 0xFF, 0xFF), dx + DLG_BTN_X_CONFIRM, dy + DLG_BTN_Y, DLG_BTN_W, DLG_BTN_H, C);
            }
        });
    }
}

/// Green/amber dot states for the three gate rows (row 3 = vhid_ok && !driver_busy).
fn gate_row_ok(ctx: &Ctx) -> [bool; 3] {
    [
        ctx.st.capture_ok != 0,
        ctx.st.hooks_ok != 0,
        ctx.st.vhid_ok != 0 && ctx.row3_state() != Row3::Busy,
    ]
}

/// Action button label for a gate row, None when the row shows no button.
fn gate_row_action<'a>(ctx: &Ctx<'a>, row: usize) -> Option<&'a str> {
    match row {
        0 => {
            if ctx.st.capture_ok == 0 {
                let s = ctx.slot(SLOT_ROW1_ACTION);
                if !s.is_empty() {
                    return Some(s);
                }
            }
            None
        }
        1 => {
            if ctx.st.hooks_ok == 0 {
                let s = ctx.slot_any(&[SLOT_ROW2_ACTION, SLOT_ROW2_ACTION_GRANT]);
                if !s.is_empty() {
                    return Some(s);
                }
            }
            None
        }
        _ => ctx.row3_action(),
    }
}

fn test_button_colors(ctx: &Ctx) -> (u32, u32) {
    if ctx.st.running_test != 0 {
        (CRIMSON, rgb(0xFF, 0xFF, 0xFF))
    } else {
        (SKY_BLUE, rgb(0xFF, 0xFF, 0xFF))
    }
}

fn draw_footer_text(lay: &Layer, ctx: &Ctx, ready: bool, f_sub: ffi::HFONT, f_btn: ffi::HFONT, f_small: ffi::HFONT) {
    let fy = footer_y(ready);
    unsafe {
        lay.text(f_small, ctx.footer_status(), INK_SECONDARY, 13, fy, 108, 32, LE);
        let (_, test_fg) = test_button_colors(ctx);
        lay.text(f_btn, ctx.slot(SLOT_TEST_BTN), test_fg, 126, fy, 104, 32, C);
        lay.text(f_btn, ctx.slot(SLOT_COPY_LOGS), INK_SECONDARY, 236, fy, 82, 32, C);
        lay.text(f_btn, ctx.slot(SLOT_MORE_BTN), INK_PRIMARY, 322, fy, 36, 32, C);
        let _ = f_sub;
    }
}

/// Static "busy" ring: 8 dots around a circle, brighter on the leading arc.
fn draw_spinner(c: &mut Canvas, cx: f32, cy: f32) {
    let colors = [AMBER, AMBER, rgb(0xE8, 0x9A, 0x2C), rgb(0xD9, 0xC3, 0x8E), rgb(0xEC, 0xE2, 0xC4), rgb(0xEC, 0xE2, 0xC4), rgb(0xEC, 0xE2, 0xC4), rgb(0xEC, 0xE2, 0xC4)];
    for (i, col) in colors.iter().enumerate() {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let px = cx + 6.5 * ang.cos();
        let py = cy + 6.5 * ang.sin();
        c.circle(px, py, 1.9, *col);
    }
}
