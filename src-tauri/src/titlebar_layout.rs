//! Pure native title-bar geometry, in physical client pixels.
//! The Windows layer owns DWM caption discovery, rendering, and fallback.

const DEFAULT_DPI: u32 = 96;
const MIN_DPI: u32 = 48;
const MAX_DPI: u32 = 768;
const TARGET_MIN_DIP: i32 = 32;
const LOGO_DIP: i32 = 40;
const DRAG_DIP: i32 = 32;
const TERMINAL_DIP: i32 = 40;
const SERVER_DIP: i32 = 90;
const GAP_DIP: i32 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        self.right.saturating_sub(self.left).max(0)
    }

    pub fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top).max(0)
    }

    pub fn is_empty(self) -> bool {
        self.width() == 0 || self.height() == 0
    }

    /// Half-open physical damage intersection; adjacent rectangles never
    /// trigger a repaint of the neighbouring native caption.
    pub fn intersection(self, other: Rect) -> Option<Rect> {
        let rect = Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (!rect.is_empty()).then_some(rect)
    }

    /// Half-open hit testing: adjoining boxes never share a pixel.
    pub fn contains(self, x: i32, y: i32) -> bool {
        !self.is_empty() && x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub logo: Rect,
    pub terminal: Option<Rect>,
    pub server: Option<Rect>,
    pub header: Rect,
    pub caption_left: i32,
}

/// Cache only successful native moves/hides. Unknown (including failure)
/// never suppresses a later attempt. None is an authoritative hidden control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonPlacement {
    #[default]
    Unknown,
    Hidden,
    Visible(Rect),
}
impl ButtonPlacement {
    pub fn desired(rect: Option<Rect>) -> Self {
        match rect { Some(r) => Self::Visible(r), None => Self::Hidden }
    }
    pub fn after(rect: Option<Rect>, succeeded: bool) -> Self {
        if succeeded { Self::desired(rect) } else { Self::Unknown }
    }
}

/// One physical geometry snapshot for the caption event. Only measured
/// caption controls can expose the right-hand custom terminal. Visibility and
/// DPI are part of the redraw key even if pixel rectangles happen to match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub layout: Layout,
    pub dpi: u32,
    pub measured: bool,
    pub renderable: bool,
}
impl Geometry {
    pub fn logo(self) -> Option<Rect> {
        (!self.layout.logo.is_empty()).then_some(self.layout.logo)
    }
    pub fn terminal(self) -> Option<Rect> {
        if self.measured && self.renderable { self.layout.terminal } else { None }
    }
    pub fn damage(self, damage: Rect) -> Option<Rect> {
        let mut header = self.layout.header;
        header.right = header.right.min(self.layout.caption_left);
        header.intersection(damage)
    }
}

/// Scale device-independent pixels to physical pixels exactly once, rounding
/// to the nearest integer. An absent DPI uses 96; nonsensical extremes are
/// bounded before arithmetic. The signed result saturates safely.
pub fn scale(dips: i32, dpi: u32) -> i32 {
    let dpi = if dpi == 0 {
        DEFAULT_DPI
    } else {
        dpi.clamp(MIN_DPI, MAX_DPI)
    };
    let product = i64::from(dips) * i64::from(dpi);
    let rounded = if product < 0 {
        (product - i64::from(DEFAULT_DPI / 2)) / i64::from(DEFAULT_DPI)
    } else {
        (product + i64::from(DEFAULT_DPI / 2)) / i64::from(DEFAULT_DPI)
    };
    rounded.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `width` and `height` are physical client/header dimensions, not DIPs.
/// `caption_left` is the actual DWM caption-control boundary mapped into the
/// same physical client coordinate system. Native controls occupy everything
/// at and to its right; the custom layout never touches those pixels.
///
/// Preserve a draggable interval; hide the optional terminal first if space
/// is tight, then the status. A missing/malformed caption bound should cause
/// the Windows layer to use its native-frame fallback; this pure policy also
/// refuses right-hand controls for out-of-range bounds.
pub fn layout(width: i32, height: i32, dpi: u32, caption_left: i32) -> Layout {
    let width = width.max(0);
    let height = height.max(0);
    let known_caption = (0..=width).contains(&caption_left);
    let caption_left = caption_left.clamp(0, width);
    let header = Rect {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    let mut result = Layout {
        logo: Rect::default(),
        terminal: None,
        server: None,
        header,
        caption_left,
    };
    let minimum = scale(TARGET_MIN_DIP, dpi);
    if header.is_empty() || height < minimum {
        return result;
    }
    let logo_width = scale(LOGO_DIP, dpi).min(caption_left);
    if logo_width < minimum {
        return result;
    }
    result.logo = Rect {
        left: 0,
        top: 0,
        right: logo_width,
        bottom: height,
    };
    if !known_caption {
        return result;
    }

    let gap = scale(GAP_DIP, dpi);
    let draggable_end = result.logo.right.saturating_add(scale(DRAG_DIP, dpi));
    let server_right = caption_left.saturating_sub(gap);
    let server_left = server_right.saturating_sub(scale(SERVER_DIP, dpi));
    if server_left < draggable_end {
        return result;
    }
    result.server = Some(Rect {
        left: server_left,
        top: 0,
        right: server_right,
        bottom: height,
    });

    let terminal_right = server_left.saturating_sub(gap);
    let terminal_left = terminal_right.saturating_sub(scale(TERMINAL_DIP, dpi));
    if terminal_left >= draggable_end {
        result.terminal = Some(Rect {
            left: terminal_left,
            top: 0,
            right: terminal_right,
            bottom: height,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intersects(a: Rect, b: Rect) -> bool {
        !a.is_empty()
            && !b.is_empty()
            && a.left < b.right
            && b.left < a.right
            && a.top < b.bottom
            && b.top < a.bottom
    }

    fn assert_inside(result: Layout, dpi: u32) {
        let rects = [
            Some(result.logo),
            result.terminal,
            result.server,
        ];
        for r in rects.into_iter().flatten() {
            if r.is_empty() {
                continue;
            }
            assert!(r.left >= result.header.left);
            assert!(r.top >= result.header.top);
            assert!(r.right <= result.header.right);
            assert!(r.bottom <= result.header.bottom);
            assert!(r.right <= result.caption_left);
            assert!(r.width() >= scale(TARGET_MIN_DIP, dpi));
            assert!(r.height() >= scale(TARGET_MIN_DIP, dpi));
            assert!(!r.contains(result.caption_left, r.top));
        }
        for (idx, a) in rects.iter().enumerate() {
            for b in rects.iter().skip(idx + 1) {
                if let (Some(a), Some(b)) = (a, b) {
                    assert!(!intersects(*a, *b), "{result:?}");
                }
            }
        }
        if let Some(s) = result.server {
            assert!(s.left >= result.logo.right + scale(DRAG_DIP, dpi));
            if let Some(t) = result.terminal {
                assert!(t.left >= result.logo.right + scale(DRAG_DIP, dpi));
                assert!(t.right <= s.left);
            }
        } else {
            assert!(result.terminal.is_none());
        }
    }

    #[test]
    fn dimensions_and_rounding_are_physical_once() {
        assert_eq!(scale(32, 96), 32);
        assert_eq!(scale(32, 120), 40);
        assert_eq!(scale(32, 144), 48);
        assert_eq!(scale(32, 192), 64);
        assert_eq!(scale(1, 144), 2);
        assert_eq!(scale(-1, 144), -2);
        assert_eq!(scale(10, 0), 10);
        assert_eq!(scale(i32::MAX, u32::MAX), i32::MAX);
        assert_eq!(scale(i32::MIN, u32::MAX), i32::MIN);
    }

    #[test]
    fn standard_geometry_keeps_native_buttons_and_drag_space() {
        let l = layout(1280, 36, 96, 1140);
        assert_eq!(l.logo, Rect { left: 0, top: 0, right: 40, bottom: 36 });
        assert_eq!(l.server, Some(Rect { left: 1046, top: 0, right: 1136, bottom: 36 }));
        assert_eq!(l.terminal, Some(Rect { left: 1002, top: 0, right: 1042, bottom: 36 }));
        assert_inside(l, 96);
    }

    #[test]
    fn mixed_dpi_preserves_effective_sizes_and_caption_boundary() {
        for dpi in [96, 120, 144, 168, 192, 240, 288, 384] {
            let l = layout(scale(1280, dpi), scale(36, dpi), dpi, scale(1140, dpi));
            assert_eq!(l.logo.width(), scale(LOGO_DIP, dpi));
            assert_eq!(l.server.unwrap().width(), scale(SERVER_DIP, dpi));
            assert_eq!(l.terminal.unwrap().width(), scale(TERMINAL_DIP, dpi));
            assert_eq!(l.caption_left - l.server.unwrap().right, scale(GAP_DIP, dpi));
            assert_inside(l, dpi);
        }
    }

    #[test]
    fn narrow_window_hides_terminal_before_server() {
        for dpi in [96, 120, 144, 192] {
            let logo = scale(LOGO_DIP, dpi);
            let drag = scale(DRAG_DIP, dpi);
            let gap = scale(GAP_DIP, dpi);
            let status_width = scale(SERVER_DIP, dpi);
            let terminal_width = scale(TERMINAL_DIP, dpi);
            let status_boundary = logo + drag + gap + status_width;
            let both_boundary = status_boundary + gap + terminal_width;
            let width = both_boundary + scale(140, dpi);
            let height = scale(36, dpi);
            let both = layout(width, height, dpi, both_boundary);
            assert!(both.terminal.is_some() && both.server.is_some());
            let status_only = layout(width, height, dpi, both_boundary - 1);
            assert!(status_only.terminal.is_none() && status_only.server.is_some());
            let last_status = layout(width, height, dpi, status_boundary);
            assert!(last_status.terminal.is_none() && last_status.server.is_some());
            let logo_only = layout(width, height, dpi, status_boundary - 1);
            assert!(logo_only.terminal.is_none() && logo_only.server.is_none());
            for l in [both, status_only, last_status, logo_only] {
                assert_inside(l, dpi);
            }
        }
    }

    #[test]
    fn malformed_bounds_empty_dimensions_and_short_header_fail_closed() {
        let negative = layout(800, 36, 96, -1);
        assert_eq!(negative.caption_left, 0);
        assert!(negative.logo.is_empty() && negative.terminal.is_none() && negative.server.is_none());
        let outside = layout(800, 36, 96, 801);
        assert_eq!(outside.caption_left, 800);
        assert!(outside.terminal.is_none() && outside.server.is_none());
        for l in [layout(-1, 36, 96, 0), layout(0, 0, 96, 0), layout(1280, -1, 96, 1140), layout(1280, 31, 96, 1140)] {
            assert!(l.logo.is_empty() && l.terminal.is_none() && l.server.is_none());
        }
    }

    #[test]
    fn terminal_hit_testing_uses_exact_half_open_target() {
        let l = layout(1280, 36, 96, 1140);
        let t = l.terminal.unwrap();
        let s = l.server.unwrap();
        assert!(t.contains(t.left, t.top));
        assert!(t.contains(t.right - 1, t.bottom - 1));
        assert!(!t.contains(t.right, t.top));
        assert!(!t.contains(t.left, t.bottom));
        assert!(!t.contains(t.left - 1, t.top));
        assert!(!t.contains(s.left, s.top));
        assert!(!t.contains(l.caption_left, 0));
        assert!(!Rect::default().contains(0, 0));
    }

    #[test]
    fn sweep_never_overlaps_caption_or_other_elements() {
        for dpi in [0, 48, 96, 120, 144, 192, 288, 768, u32::MAX] {
            for width in (0..=1400).step_by(17) {
                for height in [0, scale(31, dpi), scale(36, dpi)] {
                    for caption in [-1, 0, width / 2, width, width + 1] {
                        assert_inside(layout(width, height, dpi, caption), dpi);
                    }
                }
            }
        }
        assert_inside(layout(i32::MAX, i32::MAX, u32::MAX, i32::MAX), u32::MAX);
    }
}


#[cfg(test)]
mod quality_tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect { Rect {left,top,right,bottom} }

    #[test]
    fn successful_placement_deduplicates_and_failure_is_never_cached() {
        let desired=Some(r(10,0,42,36));
        assert_ne!(ButtonPlacement::Unknown,ButtonPlacement::desired(desired));
        assert_eq!(ButtonPlacement::after(desired,true),ButtonPlacement::desired(desired));
        assert_eq!(ButtonPlacement::after(None,true),ButtonPlacement::Hidden);
        assert_eq!(ButtonPlacement::after(desired,false),ButtonPlacement::Unknown);
        assert_eq!(ButtonPlacement::after(None,false),ButtonPlacement::Unknown);
    }

    #[test]
    fn one_snapshot_gates_terminal_and_preserves_fresh_dpi_visibility() {
        let visible=Geometry{layout:layout(1280,36,96,1140),dpi:96,renderable:true,measured:true};
        assert!(visible.terminal().is_some());
        let hidden=Geometry{renderable:false,..visible};
        assert!(hidden.terminal().is_none());
        let unknown=Geometry{measured:false,..visible};
        assert!(unknown.terminal().is_none());
        assert_ne!(visible,hidden);
        assert_ne!(visible,Geometry{dpi:120,..visible});
    }

    #[test]
    fn repaint_damage_is_bounded_to_custom_header_not_webview_or_native_buttons() {
        let g=Geometry{layout:layout(1280,36,96,1140),dpi:96,renderable:true,measured:true};
        assert_eq!(g.damage(r(1120,20,1200,80)),Some(r(1120,20,1140,36)));
        assert_eq!(g.damage(r(1140,0,1280,36)),None);
        assert_eq!(g.damage(r(0,36,1200,90)),None);
        assert_eq!(g.damage(r(130,2,140,12)),Some(r(130,2,140,12)));
    }
}
