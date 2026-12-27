//! Tiny software 2D canvas (0x00RRGGBB pixels, matching a 32bpp BI_RGB DIB in memory).
//! Used for the panel background: gradient, rounded cards, pills, toggles, AA edges.
#![allow(dead_code)]

pub const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    ((r & 0xFF) << 16) | ((g & 0xFF) << 8) | (b & 0xFF)
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Canvas { w, h, px: vec![0; (w.max(0) * h.max(0)) as usize] }
    }

    #[inline]
    fn blend(&mut self, x: i32, y: i32, color: u32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let idx = (y * self.w + x) as usize;
        let dst = self.px[idx];
        let c = a.min(1.0);
        if c >= 0.999 {
            self.px[idx] = color;
            return;
        }
        let inv = 1.0 - c;
        let r = ((color >> 16) & 0xFF) as f32;
        let g = ((color >> 8) & 0xFF) as f32;
        let b = (color & 0xFF) as f32;
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let nr = (dr * inv + r * c).round() as u32;
        let ng = (dg * inv + g * c).round() as u32;
        let nb = (db * inv + b * c).round() as u32;
        self.px[idx] = rgb(nr, ng, nb);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w);
        let y1 = (y + h).min(self.h);
        for yy in y0..y1 {
            let row = (yy * self.w) as usize;
            for xx in x0..x1 {
                self.px[row + xx as usize] = color;
            }
        }
    }

    /// Vertical gradient from `top` (row 0) to `bottom` (row h-1).
    pub fn grad_v(&mut self, top: u32, bottom: u32) {
        let denom = (self.h - 1).max(1) as f32;
        for y in 0..self.h {
            let t = y as f32 / denom;
            let r = (((top >> 16) & 0xFF) as f32 * (1.0 - t) + ((bottom >> 16) & 0xFF) as f32 * t).round() as u32;
            let g = (((top >> 8) & 0xFF) as f32 * (1.0 - t) + ((bottom >> 8) & 0xFF) as f32 * t).round() as u32;
            let b = ((top & 0xFF) as f32 * (1.0 - t) + (bottom & 0xFF) as f32 * t).round() as u32;
            let c = rgb(r, g, b);
            let row = (y * self.w) as usize;
            for x in 0..self.w {
                self.px[row + x as usize] = c;
            }
        }
    }

    /// Signed distance to a rounded rect (negative inside).
    fn sd_round_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
        let r = r.min(w / 2.0).min(h / 2.0);
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;
        let qx = (px - cx).abs() - (w / 2.0 - r);
        let qy = (py - cy).abs() - (h / 2.0 - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }

    pub fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        let r = r as f32;
        for yy in y..(y + h) {
            for xx in x..(x + w) {
                let sd = Self::sd_round_rect(xx as f32 + 0.5, yy as f32 + 0.5, x as f32, y as f32, w as f32, h as f32, r);
                self.blend(xx, yy, color, (0.5 - sd).clamp(0.0, 1.0));
            }
        }
    }

    /// Stroke centred on the rounded-rect outline (covers ~`thickness` px inside and outside).
    pub fn round_rect_stroke(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, thickness: f32, color: u32) {
        let half = thickness / 2.0;
        let pad = half.ceil() as i32 + 1;
        let r = r as f32;
        for yy in (y - pad)..(y + h + pad) {
            for xx in (x - pad)..(x + w + pad) {
                let sd = Self::sd_round_rect(xx as f32 + 0.5, yy as f32 + 0.5, x as f32, y as f32, w as f32, h as f32, r);
                let d = sd.abs() - half;
                self.blend(xx, yy, color, (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, color: u32) {
        let x0 = (cx - r - 1.0).floor() as i32;
        let x1 = (cx + r + 1.0).ceil() as i32;
        let y0 = (cy - r - 1.0).floor() as i32;
        let y1 = (cy + r + 1.0).ceil() as i32;
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                let dx = xx as f32 + 0.5 - cx;
                let dy = yy as f32 + 0.5 - cy;
                let sd = (dx * dx + dy * dy).sqrt() - r;
                self.blend(xx, yy, color, (0.5 - sd).clamp(0.0, 1.0));
            }
        }
    }
}
