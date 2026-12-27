//! Tray icon: the macOS pilot-plane template icon, software rasterised on a 32x32
//! canvas (22x17 logical design box scaled to 32 px).
//! Three fill states (02 F2 / G-03):
//!   0 = hollow (outline only), 1 = half (solid fills clipped to the left of the
//!   vertical midline), 2 = full (fuselage + lower wing + pilot head filled solid).
//! The stroke is inverted for a dark taskbar (Windows has no template image, so the
//! macOS "isTemplate" tint is done here: near-white on dark, dark ink on light).
//! Geometry is a line-for-line port of `SkyProAppDelegate.swift:223-345`
//! (`drawPilotPlaneIcon(fillState:)`).
//!
//! A separate `logo_bgra()` keeps the PR17 paper-plane drawing that the panel header
//! uses as its app icon.
#![allow(dead_code)]

use crate::ffi;

const SIZE: i32 = 32;

// ---- pilot-plane tray icon -------------------------------------------------
const STROKE_DARK_TASKBAR: (f32, f32, f32) = (245.0, 248.0, 255.0);
const STROKE_LIGHT_TASKBAR: (f32, f32, f32) = (20.0, 28.0, 46.0);

/// Logical (22x17) -> 32x32 canvas scale, and the vertical centring offset (px).
const S: f32 = 32.0 / 22.0;
const YOFF: f32 = (32.0 - 17.0 * S) / 2.0;

const LW: f32 = 1.30; // main line width (logical px)
const THIN: f32 = 1.12;

fn pt(nx: f32, ny: f32) -> (f32, f32) {
    // Swift: ux = (nx - 0.07) / 0.86; uy = (ny - 0.13) / 0.66;
    //        (ox + (1 - ux) * w, oy + uy * h) with inset(0.6) on a 22x17 rect.
    let ux = (nx - 0.07) / 0.86;
    let uy = (ny - 0.13) / 0.66;
    (0.6 + (1.0 - ux) * 20.8, 0.6 + uy * 15.8)
}

fn cubic(out: &mut Vec<(f32, f32)>, a: (f32, f32), c1: (f32, f32), c2: (f32, f32), b: (f32, f32)) {
    const N: usize = 20;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let x = u * u * u * a.0 + 3.0 * u * u * t * c1.0 + 3.0 * u * t * t * c2.0 + t * t * t * b.0;
        let y = u * u * u * a.1 + 3.0 * u * u * t * c1.1 + 3.0 * u * t * t * c2.1 + t * t * t * b.1;
        out.push((x, y));
    }
}

fn quad(out: &mut Vec<(f32, f32)>, a: (f32, f32), c: (f32, f32), b: (f32, f32)) {
    const N: usize = 12;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let x = u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0;
        let y = u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1;
        out.push((x, y));
    }
}

/// Solid fill shapes (fuselage, lower wing) — also the outline polygons.
fn fuselage() -> Vec<(f32, f32)> {
    let mut v = vec![pt(0.60, 0.50), pt(0.74, 0.49)];
    cubic(&mut v, pt(0.74, 0.49), pt(0.845, 0.475), pt(0.845, 0.315), pt(0.75, 0.30));
    cubic(&mut v, pt(0.75, 0.30), pt(0.55, 0.285), pt(0.32, 0.31), pt(0.16, 0.37));
    v.push(pt(0.10, 0.55));
    quad(&mut v, pt(0.10, 0.55), pt(0.125, 0.615), pt(0.20, 0.56));
    v.push(pt(0.27, 0.46));
    v.push(pt(0.37, 0.47));
    v
}

fn lower_wing() -> Vec<(f32, f32)> {
    let mut v = vec![pt(0.56, 0.30), pt(0.41, 0.16)];
    quad(&mut v, pt(0.41, 0.16), pt(0.34, 0.16), pt(0.35, 0.21));
    v.push(pt(0.42, 0.31));
    v
}

struct Strokes {
    fuselage: Vec<(f32, f32)>,
    wing: Vec<(f32, f32)>,
    propeller: Vec<(f32, f32)>,
    scarf: Vec<(f32, f32)>,
    scarf_tail: Vec<(f32, f32)>,
    head_c: (f32, f32),
    head_r_stroke: f32,
    head_r_fill: f32,
    split_x: f32,
}

impl Strokes {
    fn new() -> Self {
        // Scarf: two short segments as one polyline pair each (round caps).
        let scarf = vec![pt(0.485, 0.595), pt(0.475, 0.465), pt(0.485, 0.56), pt(0.575, 0.525)];
        let propeller = vec![pt(0.83, 0.395), pt(0.885, 0.395), pt(0.895, 0.235), pt(0.895, 0.555)];
        let mut scarf_tail = vec![pt(0.44, 0.595)];
        cubic(
            &mut scarf_tail,
            pt(0.44, 0.595),
            pt(0.375, 0.63),
            pt(0.32, 0.61),
            pt(0.255, 0.655),
        );
        let head_c = pt(0.49, 0.675);
        let split_x = (pt(0.49, 0.5).0 * 2.0).round() / 2.0;
        Strokes {
            fuselage: fuselage(),
            wing: lower_wing(),
            propeller,
            scarf,
            scarf_tail,
            head_c,
            head_r_stroke: 1.80,
            head_r_fill: 1.95,
            split_x,
        }
    }
}

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let vx = b.0 - a.0;
    let vy = b.1 - a.1;
    let wx = px - a.0;
    let wy = py - a.1;
    let len2 = vx * vx + vy * vy;
    let t = if len2 <= 1e-9 { 0.0 } else { ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0) };
    let cx = a.0 + vx * t;
    let cy = a.1 + vy * t;
    ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt()
}

/// Distance to a polyline. `pairs` lists (start, end) segments; a closed polygon
/// simply includes its closing segment.
fn seg_list_dist(pairs: &[((f32, f32), (f32, f32))], px: f32, py: f32) -> f32 {
    let mut d = f32::MAX;
    for &(a, b) in pairs {
        d = d.min(seg_dist(px, py, a, b));
    }
    d
}

fn edges(poly: &[(f32, f32)], closed: bool) -> Vec<((f32, f32), (f32, f32))> {
    let n = poly.len();
    let mut v = Vec::with_capacity(if closed { n } else { n.saturating_sub(1) });
    for i in 0..n.saturating_sub(1) {
        v.push((poly[i], poly[i + 1]));
    }
    if closed && n > 2 {
        v.push((poly[n - 1], poly[0]));
    }
    v
}

fn point_in_poly(poly: &[(f32, f32)], px: f32, py: f32) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > py) != (yj > py) {
            let x_cross = xi + (py - yi) * (xj - xi) / (yj - yi);
            if px < x_cross {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn cov(sd: f32) -> f32 {
    (0.5 - sd).clamp(0.0, 1.0)
}

fn over(dst: &mut [f32; 4], color: (f32, f32, f32), c: f32) {
    if c <= 0.0 {
        return;
    }
    let inv = 1.0 - c;
    dst[0] = dst[0] * inv + color.0 * c;
    dst[1] = dst[1] * inv + color.1 * c;
    dst[2] = dst[2] * inv + color.2 * c;
    dst[3] = dst[3] * inv + c;
}

/// Straight-alpha RGBA pixels (one per point), 32x32, pilot-plane icon.
fn pilot_rgba(active: u8, dark_taskbar: bool) -> Vec<[f32; 4]> {
    let stroke = if dark_taskbar { STROKE_DARK_TASKBAR } else { STROKE_LIGHT_TASKBAR };
    let g = Strokes::new();
    let fill_fus = edges(&g.fuselage, true);
    let fill_wing = edges(&g.wing, true);
    let stroke_fus = edges(&g.fuselage, true);
    let stroke_wing = edges(&g.wing, true);
    // propeller & scarf: two separate segments each -> round caps at each end.
    let prop_a = ((g.propeller[0], g.propeller[1]), (g.propeller[2], g.propeller[3]));
    let prop_pairs = [prop_a.0, prop_a.1];
    let scarf_a = (g.scarf[0], g.scarf[1]);
    let scarf_b = (g.scarf[2], g.scarf[3]);
    let scarf_pairs = [scarf_a, scarf_b];
    let tail_pairs = edges(&g.scarf_tail, false);
    let half_lw = LW / 2.0;
    let half_thin = THIN / 2.0;
    let half_head = (LW * 0.92) / 2.0;
    let half_scarf = (LW * 0.92) / 2.0;
    let half_tail = (THIN * 0.95) / 2.0;

    let mut out = vec![[0.0f32; 4]; (SIZE * SIZE) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let psx = x as f32 + 0.5;
            let psy = y as f32 + 0.5;
            // canvas pixel -> logical (x right, y up from the bottom of the 22x17 box)
            let lx = psx / S;
            let ly = (32.0 - psy - YOFF) / S;
            let mut acc = [0.0f32; 4];

            // ---- solid fills (state 1 clipped to the left of the midline) ----
            if active >= 1 {
                let clip_cov = if active == 1 {
                    (0.5 - (lx - g.split_x) * S).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if clip_cov > 0.0 {
                    for (pairs, poly) in [(&fill_fus, &g.fuselage), (&fill_wing, &g.wing)] {
                        let d = seg_list_dist(pairs, lx, ly);
                        let inside = point_in_poly(poly, lx, ly);
                        let sd = if inside { -d } else { d } * S;
                        over(&mut acc, stroke, cov(sd) * clip_cov);
                    }
                    let hd = ((lx - g.head_c.0).powi(2) + (ly - g.head_c.1).powi(2)).sqrt()
                        - g.head_r_fill;
                    over(&mut acc, stroke, cov(hd * S) * clip_cov);
                }
            }

            // ---- line-art strokes (always drawn, on top of the fills) ----
            for pairs in [&stroke_fus, &stroke_wing] {
                let d = seg_list_dist(pairs, lx, ly) - half_lw;
                over(&mut acc, stroke, cov(d * S));
            }
            let d_prop = seg_list_dist(&prop_pairs, lx, ly) - half_thin;
            let d_scarf = seg_list_dist(&scarf_pairs, lx, ly) - half_scarf;
            let d_tail = seg_list_dist(&tail_pairs, lx, ly) - half_tail;
            over(&mut acc, stroke, cov(d_prop * S));
            over(&mut acc, stroke, cov(d_scarf * S));
            over(&mut acc, stroke, cov(d_tail * S));
            // pilot head ring
            let hd = ((lx - g.head_c.0).powi(2) + (ly - g.head_c.1).powi(2)).sqrt() - g.head_r_stroke;
            let d = hd - half_head;
            over(&mut acc, stroke, cov(d * S));

            out[(y * SIZE + x) as usize] = acc;
        }
    }
    out
}

// ---- PR17 paper-plane header logo -----------------------------------------
const SKY_BLUE: (f32, f32, f32) = (26.0, 117.0, 252.0);
const EMERALD: (f32, f32, f32) = (13.0, 173.0, 115.0);

// Wing polygon from TrayIconRenderer.cs
const WING: [(f32, f32); 4] = [(4.0, 15.5), (28.0, 5.0), (21.0, 27.0), (14.5, 18.5)];
const HALF_UPPER: [(f32, f32); 3] = [(4.0, 15.5), (28.0, 5.0), (14.5, 18.5)];
const FOLD_A: (f32, f32) = (28.0, 5.0);
const FOLD_B: (f32, f32) = (14.5, 18.5);

fn poly_edge_dist(p: &[(f32, f32)], px: f32, py: f32) -> f32 {
    let mut d = f32::MAX;
    for i in 0..p.len() {
        let a = p[i];
        let b = p[(i + 1) % p.len()];
        d = d.min(seg_dist(px, py, a, b));
    }
    d
}

/// Signed distance: negative inside, positive outside.
fn poly_fill_sd(p: &[(f32, f32)], px: f32, py: f32) -> f32 {
    let d = poly_edge_dist(p, px, py);
    if point_in_poly(p, px, py) {
        -d
    } else {
        d
    }
}

/// Straight-alpha RGBA pixels, 32x32: the PR17 paper plane used as the panel header
/// logo (solid + green dot, white on the blue rounded square).
fn logo_rgba() -> Vec<[f32; 4]> {
    let stroke = STROKE_DARK_TASKBAR;
    let half_pen = 2.2 / 2.0;
    let mut out = vec![[0.0f32; 4]; (SIZE * SIZE) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let mut acc = [0.0f32; 4];
            over(&mut acc, stroke, cov(poly_fill_sd(&WING, px, py)));
            let d_outline = poly_edge_dist(&WING, px, py) - half_pen;
            let d_fold = seg_dist(px, py, FOLD_A, FOLD_B) - half_pen;
            let d_stroke = d_outline.min(d_fold);
            over(&mut acc, stroke, cov(d_stroke));
            let dx = px - 25.0;
            let dy = py - 24.0;
            let d_dot = (dx * dx + dy * dy).sqrt() - 4.0;
            over(&mut acc, EMERALD, cov(d_dot));
            out[(y * SIZE + x) as usize] = acc;
        }
    }
    let _ = (SKY_BLUE, HALF_UPPER);
    out
}

fn premultiply_bgra(rgba: &[[f32; 4]]) -> Vec<u8> {
    let mut out = vec![0u8; rgba.len() * 4];
    for (i, p) in rgba.iter().enumerate() {
        let a = (p[3] * 255.0).clamp(0.0, 255.0).round();
        let r = (p[0] * a / 255.0).clamp(0.0, 255.0).round() as u8;
        let g = (p[1] * a / 255.0).clamp(0.0, 255.0).round() as u8;
        let b = (p[2] * a / 255.0).clamp(0.0, 255.0).round() as u8;
        out[i * 4] = b;
        out[i * 4 + 1] = g;
        out[i * 4 + 2] = r;
        out[i * 4 + 3] = a as u8;
    }
    out
}

/// BGRA byte buffer (straight alpha) for CreateDIBSection / direct inspection.
pub fn render_bgra(active: u8, dark_taskbar: bool) -> Vec<u8> {
    premultiply_bgra(&pilot_rgba(active, dark_taskbar))
}

/// BGRA buffer for the panel header's app logo (paper plane on the blue square).
pub fn logo_bgra() -> Vec<u8> {
    premultiply_bgra(&logo_rgba())
}

/// Build an HICON (caller owns it; DestroyIcon when done).
pub fn make_hicon(active: u8, dark_taskbar: bool) -> ffi::HICON {
    let px = render_bgra(active, dark_taskbar);
    let hdr = ffi::BITMAPINFOHEADER {
        biSize: 40,
        biWidth: SIZE,
        biHeight: -SIZE, // top-down
        biPlanes: 1,
        biBitCount: 32,
        biCompression: 0, // BI_RGB
        ..Default::default()
    };
    unsafe {
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbm_color = ffi::CreateDIBSection(
            0,
            &hdr,
            ffi::DIB_RGB_COLORS,
            &mut bits,
            0,
            0,
        );
        if hbm_color == 0 || bits.is_null() {
            return 0;
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());

        // 1bpp mask, all zeros (alpha channel of the color bitmap decides transparency).
        let mask_bits = [0u8; 128];
        let hbm_mask = ffi::CreateBitmap(SIZE, SIZE, 1, 1, mask_bits.as_ptr() as *const _);

        let ii = ffi::ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = ffi::CreateIconIndirect(&ii);
        ffi::DeleteObject(hbm_color);
        if hbm_mask != 0 {
            ffi::DeleteObject(hbm_mask);
        }
        hicon
    }
}
