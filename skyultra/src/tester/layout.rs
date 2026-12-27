//! Pure layout & hit-testing for the SkyUltraTester window (client 920x780).
//! No Win32 calls here so the geometry is unit-testable.

use crate::i18n::TargetKey;

pub const CLIENT_W: i32 = 920;
pub const CLIENT_H: i32 = 780;
pub const LINE_HEIGHT: i32 = 18;
pub const PAD_GRID_STEP: i32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    pub fn center(&self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }
}

pub fn status_rect() -> Rect {
    Rect::new(30, 22, 706, 42)
}
pub fn badge_rect() -> Rect {
    Rect::new(30, 54, 242, 78)
}
pub fn toggle_rect() -> Rect {
    Rect::new(282, 50, 394, 78)
}
pub fn shot_rect() -> Rect {
    Rect::new(402, 50, 548, 78)
}
pub fn sim_rect() -> Rect {
    Rect::new(556, 50, 702, 78)
}
pub fn preview_rect() -> Rect {
    Rect::new(714, 18, 890, 82)
}
pub fn banner_rect() -> Rect {
    Rect::new(16, 98, 904, 162)
}
pub fn banner_title_rect() -> Rect {
    Rect::new(30, 104, 890, 126)
}
pub fn banner_detail_rect() -> Rect {
    Rect::new(30, 128, 890, 152)
}
pub fn mock_rect(kind: usize) -> Rect {
    match kind {
        0 => Rect::new(16, 166, 180, 200),
        1 => Rect::new(192, 166, 356, 200),
        _ => Rect::new(368, 166, 532, 200),
    }
}
pub fn reset_rect() -> Rect {
    Rect::new(544, 166, 668, 200)
}
pub fn stats_rect() -> Rect {
    Rect::new(680, 166, 904, 200)
}
pub fn pad_rect() -> Rect {
    Rect::new(16, 208, 904, 332)
}
pub fn pad_grid_rect() -> Rect {
    Rect::new(16, 208, 904, 308)
}
pub fn pad_summary_rect() -> Rect {
    Rect::new(16, 308, 904, 332)
}
pub fn input_label_rect() -> Rect {
    Rect::new(16, 343, 98, 367)
}
pub fn edit_rect() -> Rect {
    Rect::new(98, 343, 508, 371)
}
pub fn send_rect() -> Rect {
    Rect::new(518, 342, 610, 372)
}
pub fn clear_input_rect() -> Rect {
    Rect::new(618, 342, 710, 372)
}
pub fn recent_rect() -> Rect {
    Rect::new(722, 343, 904, 367)
}
pub fn toolbar_header_rect() -> Rect {
    Rect::new(16, 378, 472, 406)
}
pub fn ignore_rect() -> Rect {
    Rect::new(472, 382, 584, 402)
}
pub fn hide_up_rect() -> Rect {
    Rect::new(590, 382, 702, 402)
}
pub fn copy_rect() -> Rect {
    Rect::new(704, 378, 800, 406)
}
pub fn clear_logs_rect() -> Rect {
    Rect::new(808, 378, 904, 406)
}
pub fn log_rect() -> Rect {
    Rect::new(16, 414, 904, 764)
}
pub fn jump_rect() -> Rect {
    Rect::new(742, 718, 888, 744)
}
pub fn checkbox_box(outer: Rect) -> Rect {
    Rect::new(outer.left, outer.top + 3, outer.left + 14, outer.top + 17)
}

/// Logical target of a pointer hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    ToggleCapture,
    Screenshot,
    SimulateClick,
    Preview,
    Mock(usize),
    Reset,
    IgnoreMoves,
    HideUp,
    CopyLogs,
    ClearLogs,
    SendInput,
    ClearInput,
    Pad(i32, i32),
    Log,
    None,
}

/// Hit-test a client-space point, ignoring stateful overlays (jump pill).
pub fn hit_test(x: i32, y: i32) -> Hit {
    if toggle_rect().contains(x, y) {
        return Hit::ToggleCapture;
    }
    if shot_rect().contains(x, y) {
        return Hit::Screenshot;
    }
    if sim_rect().contains(x, y) {
        return Hit::SimulateClick;
    }
    if preview_rect().contains(x, y) {
        return Hit::Preview;
    }
    for k in 0..3 {
        if mock_rect(k).contains(x, y) {
            return Hit::Mock(k);
        }
    }
    if reset_rect().contains(x, y) {
        return Hit::Reset;
    }
    if ignore_rect().contains(x, y) {
        return Hit::IgnoreMoves;
    }
    if hide_up_rect().contains(x, y) {
        return Hit::HideUp;
    }
    if copy_rect().contains(x, y) {
        return Hit::CopyLogs;
    }
    if clear_logs_rect().contains(x, y) {
        return Hit::ClearLogs;
    }
    if send_rect().contains(x, y) {
        return Hit::SendInput;
    }
    if clear_input_rect().contains(x, y) {
        return Hit::ClearInput;
    }
    if edit_rect().contains(x, y) {
        // The EDIT child covers this rect; treated as "no custom action".
        return Hit::None;
    }
    if pad_grid_rect().contains(x, y) {
        return Hit::Pad(x, y);
    }
    if log_rect().contains(x, y) {
        return Hit::Log;
    }
    Hit::None
}

pub fn hit_target_key(hit: Hit) -> TargetKey {
    match hit {
        Hit::ToggleCapture => TargetKey::TitleBar,
        Hit::Screenshot => TargetKey::WindowEdge,
        Hit::SimulateClick => TargetKey::ButtonA,
        Hit::Preview => TargetKey::WindowEdge,
        Hit::Mock(0) => TargetKey::ButtonA,
        Hit::Mock(1) => TargetKey::ButtonB,
        Hit::Mock(_) => TargetKey::ButtonC,
        Hit::Reset => TargetKey::WindowEdge,
        Hit::IgnoreMoves => TargetKey::WindowEdge,
        Hit::HideUp => TargetKey::WindowEdge,
        Hit::CopyLogs => TargetKey::CopyLog,
        Hit::ClearLogs => TargetKey::ClearLog,
        Hit::SendInput => TargetKey::SendButton,
        Hit::ClearInput => TargetKey::ClearInput,
        Hit::Pad(..) => TargetKey::ClickPad,
        Hit::Log => TargetKey::LogView,
        Hit::None => TargetKey::MainWindow,
    }
}

/// Logical target for a point in client space (used for the target column).
pub fn identify_target(cx: i32, cy: i32) -> TargetKey {
    if edit_rect().contains(cx, cy) {
        return TargetKey::InputField;
    }
    let hit = hit_test(cx, cy);
    hit_target_key(hit)
}

/// Minimum size for the resizable window (client area).
pub const MIN_CLIENT_W: i32 = 760;
pub const MIN_CLIENT_H: i32 = 620;

/// Relative position inside the pad grid in 0..1 (clamped).
pub fn pad_rel(x: i32, y: i32) -> (f64, f64) {
    let g = pad_grid_rect();
    let rx = ((x as f64 - g.left as f64) / g.width().max(1) as f64).clamp(0.0, 1.0);
    let ry = ((y as f64 - g.top as f64) / g.height().max(1) as f64).clamp(0.0, 1.0);
    (rx, ry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_contains_is_half_open() {
        let r = Rect::new(10, 20, 30, 40);
        assert!(r.contains(10, 20));
        assert!(r.contains(29, 39));
        assert!(!r.contains(30, 40));
        assert!(!r.contains(9, 25));
        assert_eq!(r.width(), 20);
        assert_eq!(r.height(), 20);
        assert_eq!(r.center(), (20, 30));
    }

    #[test]
    fn hit_test_maps_controls() {
        let c = toggle_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::ToggleCapture);
        let c = shot_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::Screenshot);
        let c = sim_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::SimulateClick);
        let c = preview_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::Preview);
        let c = mock_rect(1).center();
        assert_eq!(hit_test(c.0, c.1), Hit::Mock(1));
        let c = reset_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::Reset);
        let c = copy_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::CopyLogs);
        let c = clear_logs_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::ClearLogs);
        let c = send_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::SendInput);
        let c = clear_input_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::ClearInput);
        let c = ignore_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::IgnoreMoves);
        let c = hide_up_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::HideUp);
        let c = log_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::Log);
        let (px, py) = pad_grid_rect().center();
        assert_eq!(hit_test(px, py), Hit::Pad(px, py));
    }

    #[test]
    fn edit_and_gaps_are_none() {
        let c = edit_rect().center();
        assert_eq!(hit_test(c.0, c.1), Hit::None);
        assert_eq!(hit_test(2, 2), Hit::None);
        assert_eq!(identify_target(c.0, c.1), TargetKey::InputField);
    }

    #[test]
    fn controls_do_not_overlap() {
        let rects = [
            status_rect(),
            toggle_rect(),
            shot_rect(),
            sim_rect(),
            preview_rect(),
            mock_rect(0),
            mock_rect(1),
            mock_rect(2),
            reset_rect(),
            stats_rect(),
            pad_rect(),
            edit_rect(),
            send_rect(),
            clear_input_rect(),
            ignore_rect(),
            hide_up_rect(),
            copy_rect(),
            clear_logs_rect(),
            log_rect(),
        ];
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                let a = rects[i];
                let b = rects[j];
                let overlap = a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
                assert!(!overlap, "rects {} and {} overlap: {:?} {:?}", i, j, a, b);
            }
        }
    }

    #[test]
    fn all_controls_inside_client() {
        for r in [log_rect(), stats_rect(), pad_rect(), clear_logs_rect()] {
            assert!(r.left >= 0 && r.top >= 0 && r.right <= CLIENT_W && r.bottom <= CLIENT_H);
        }
    }

    #[test]
    fn pad_rel_is_clamped() {
        let g = pad_grid_rect();
        assert_eq!(pad_rel(g.left, g.top), (0.0, 0.0));
        let (rx, ry) = pad_rel(g.right + 100, g.bottom + 100);
        assert_eq!((rx, ry), (1.0, 1.0));
        let (rx, ry) = pad_rel(g.left + g.width() / 2, g.top + g.height() / 2);
        assert!((rx - 0.5).abs() < 0.02);
        assert!((ry - 0.5).abs() < 0.02);
    }

    #[test]
    fn jump_pill_overlays_log() {
        let l = log_rect();
        let j = jump_rect();
        assert!(j.left >= l.left && j.right <= l.right && j.top >= l.top && j.bottom <= l.bottom);
    }
}
