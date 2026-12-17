//! Core 2D geometry, spacing edges, and sRGB color primitives with WCAG contrast math.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

/// 2D point in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl std::ops::Add for Point {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

/// 2D size in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    #[must_use]
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// Four-sided spacing insets (padding or margin) in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub const ZERO: Self = Self::all(0.0);

    #[must_use]
    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    #[must_use]
    pub const fn xy(horizontal: f32, vertical: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    #[must_use]
    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }

    #[must_use]
    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }
}

/// Soft analytic drop shadow painted behind a rounded surface.
///
/// The blur is a smooth Gaussian falloff derived from the signed distance to the
/// rounded box, so elevation never costs a full-screen blur pass: one cheap
/// analytic kernel per covered pixel, crisp at every device-pixel ratio.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BoxShadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
    /// Inset shadows shade the inside of the rounded box (a top highlight)
    /// instead of projecting outside it.
    pub inset: bool,
}

impl BoxShadow {
    /// No elevation at all.
    pub const NONE: Self = Self::new(0.0, 0.0, 0.0, 0.0, Color::TRANSPARENT);

    #[must_use]
    pub const fn new(offset_x: f32, offset_y: f32, blur: f32, spread: f32, color: Color) -> Self {
        Self {
            offset_x,
            offset_y,
            blur,
            spread,
            color,
            inset: false,
        }
    }

    /// Inner shadow painted inside the node's rounded clip.
    #[must_use]
    pub const fn inset(offset_x: f32, offset_y: f32, blur: f32, spread: f32, color: Color) -> Self {
        Self {
            inset: true,
            ..Self::new(offset_x, offset_y, blur, spread, color)
        }
    }

    /// True when the shadow would paint at least one pixel.
    #[must_use]
    pub fn is_visible(self) -> bool {
        self.color.a > 0
            && (self.blur > 0.0
                || self.spread > 0.0
                || self.offset_x != 0.0
                || self.offset_y != 0.0)
    }
}

/// One colour stop of a [`LinearGradient`]: `offset` is clamped to `0.0..=1.0`
/// along the gradient axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

impl GradientStop {
    #[must_use]
    pub fn new(offset: f32, color: Color) -> Self {
        Self {
            // `clamp` passes NaN through; a NaN stop offset would poison
            // sampling, so non-finite offsets rest at the gradient start.
            offset: if offset.is_finite() {
                offset.clamp(0.0, 1.0)
            } else {
                0.0
            },
            color,
        }
    }

    #[must_use]
    pub const fn at_start(color: Color) -> Self {
        Self { offset: 0.0, color }
    }

    #[must_use]
    pub const fn at_end(color: Color) -> Self {
        Self { offset: 1.0, color }
    }
}

/// A straight multi-stop colour ramp swept across a rect at `angle_degrees`.
///
/// `0°` runs left → right and `90°` runs top → bottom (clockwise, matching
/// screen coordinates). Stops are sorted by offset and clamped at both ends,
/// so a two-stop gradient needs no special casing in the rasterizer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinearGradient {
    pub angle_degrees: f32,
    pub stops: SmallVec<[GradientStop; 4]>,
}

impl LinearGradient {
    /// A two-stop ramp from `from` to `to` at `angle_degrees`.
    #[must_use]
    pub fn two_stop(angle_degrees: f32, from: Color, to: Color) -> Self {
        Self {
            angle_degrees,
            stops: SmallVec::from_slice(&[GradientStop::at_start(from), GradientStop::at_end(to)]),
        }
    }

    /// The same ramp with one more stop inserted (kept sorted by offset).
    /// Beyond the 32-stop rasterizer budget the ramp is returned
    /// unchanged — the extra stop is ignored rather than evicting the
    /// highest-offset (end) stop (T37b).
    #[must_use]
    pub fn with_stop(mut self, stop: GradientStop) -> Self {
        if self.stops.len() >= 32 {
            return self;
        }
        let stop = GradientStop::new(stop.offset, stop.color);
        let position = self
            .stops
            .iter()
            .position(|existing| stop.offset < existing.offset)
            .unwrap_or(self.stops.len());
        self.stops.insert(position, stop);
        self.stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        self.stops.truncate(32);
        self
    }

    /// True when the ramp would paint at least one pixel.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.stops.len() >= 2 && self.stops.iter().any(|stop| stop.color.a > 0)
    }
}

/// Mouse/trackpad button identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
}

/// Built-in font-independent vector icon shapes rasterized cleanly at any DPR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconKind {
    Check,
    ChevronDown,
    Close,
    Search,
    Plus,
    Minus,
    ChevronRight,
    ChevronUp,
    Info,
    Warning,
    Copy,
    Trash,
    /// Back navigation chevron.
    ChevronLeft,
    /// Leftward arrow for back/undo actions.
    ArrowLeft,
    /// Rightward arrow for forward/redo actions.
    ArrowRight,
    /// Upward arrow for move-to-top actions.
    ArrowUp,
    /// Downward arrow for move-to-bottom actions.
    ArrowDown,
    /// Gear for preferences.
    Settings,
    /// House for the home page.
    Home,
    /// Folder for directory picks.
    Folder,
    /// Document for file picks.
    File,
    /// Sun for a light appearance toggle.
    Sun,
    /// Crescent moon for a dark appearance toggle.
    Moon,
    /// Command-key glyph for shortcuts.
    Command,
    /// Funnel for filtering.
    Filter,
    /// Three horizontal dots for an overflow menu.
    MoreHorizontal,
    /// Three vertical dots for an overflow menu.
    MoreVertical,
    /// Open eye for visibility.
    Eye,
    /// Slashed eye for hidden content.
    EyeOff,
    /// Arrow leaving a box for external links.
    ExternalLink,
    /// Circular arrow for reload.
    Refresh,
    /// Downward arrow into a tray for download.
    Download,
    /// Upward arrow out of a tray for upload.
    Upload,
    /// Check inside a circle for success.
    CheckCircle,
    /// Exclamation inside a circle for errors.
    AlertCircle,
    /// Three slider tracks for filter settings.
    Sliders,
}

impl IconKind {
    /// Every built-in icon, for catalogs and exhaustive sweeps.
    pub const ALL: [Self; 36] = [
        Self::Check,
        Self::ChevronDown,
        Self::Close,
        Self::Search,
        Self::Plus,
        Self::Minus,
        Self::ChevronRight,
        Self::ChevronUp,
        Self::Info,
        Self::Warning,
        Self::Copy,
        Self::Trash,
        Self::ChevronLeft,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::Settings,
        Self::Home,
        Self::Folder,
        Self::File,
        Self::Sun,
        Self::Moon,
        Self::Command,
        Self::Filter,
        Self::MoreHorizontal,
        Self::MoreVertical,
        Self::Eye,
        Self::EyeOff,
        Self::ExternalLink,
        Self::Refresh,
        Self::Download,
        Self::Upload,
        Self::CheckCircle,
        Self::AlertCircle,
        Self::Sliders,
    ];
}

/// Axis-aligned rectangle in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };

    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    #[must_use]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    #[must_use]
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.x < other.right()
            && self.right() > other.x
            && self.y < other.bottom()
            && self.bottom() > other.y
    }

    /// Grows the rect by `amount` on every side (negative values shrink it).
    /// The same rect shifted by `delta` (transform-only paint movement).
    #[must_use]
    pub fn translated(self, delta: Point) -> Self {
        Self::new(self.x + delta.x, self.y + delta.y, self.width, self.height)
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = self.right().max(other.right());
        let max_y = self.bottom().max(other.bottom());
        Self::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    /// Overlap of two rects, empty when they do not touch.
    ///
    /// Dirty-region tracking intersects a node's region with the clip of its
    /// ancestors, so content scrolled out of a viewport never forces the window
    /// behind it to repaint.
    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        Self::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
}

/// sRGB RGBA8 color with WCAG 2.1 relative luminance and contrast helpers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[must_use]
    pub const fn is_opaque(self) -> bool {
        self.a == 255
    }

    /// Source-over alpha compositing: `self` painted over `background`.
    #[must_use]
    pub fn over(self, background: Self) -> Self {
        let af = f32::from(self.a) / 255.0;
        let ab = f32::from(background.a) / 255.0;
        let ao = af + ab * (1.0 - af);
        if ao <= 0.0 {
            return Self::TRANSPARENT;
        }
        let channel = |front: u8, back: u8| -> u8 {
            let blended = (f32::from(front) * af + f32::from(back) * ab * (1.0 - af)) / ao;
            blended.round().clamp(0.0, 255.0) as u8
        };
        Self::rgba(
            channel(self.r, background.r),
            channel(self.g, background.g),
            channel(self.b, background.b),
            (ao * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }

    /// Computes WCAG 2.1 relative luminance in `[0.0, 1.0]`.
    #[must_use]
    pub fn relative_luminance(self) -> f32 {
        fn linearize(channel: u8) -> f32 {
            let s = f32::from(channel) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(self.r) + 0.7152 * linearize(self.g) + 0.0722 * linearize(self.b)
    }

    /// Computes WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// APCA-W3 perceptual contrast, as a polarity-aware `Lc` value.
    ///
    /// Positive for dark ink on a light backdrop, negative for light ink
    /// on a dark backdrop, and zero for a dead zone or identical colours.
    /// The result is soft-clamped to `[-108.0, 108.0]`. Unlike WCAG's
    /// ratio, `Lc` is sensitive to which surface carries the text, so it
    /// catches low-emphasis greys that a symmetric ratio can hide.
    #[must_use]
    pub fn apca_lc(self, bg: Self) -> f32 {
        let mut txt_y = self.relative_luminance();
        let mut bg_y = bg.relative_luminance();
        // Soft-clamp near-black levels so the curve stays smooth through zero.
        if txt_y < 0.022 {
            txt_y += (0.022 - txt_y).powf(1.414);
        }
        if bg_y < 0.022 {
            bg_y += (0.022 - bg_y).powf(1.414);
        }
        let lc = if bg_y > txt_y {
            // Normal polarity: dark ink on a light surface.
            let sapc = bg_y.powf(0.56) - txt_y.powf(0.57);
            if sapc < 0.027 {
                0.0
            } else {
                (sapc - 0.027) * 1.14
            }
        } else {
            // Reverse polarity: light ink on a dark surface.
            let sapc = bg_y.powf(0.65) - txt_y.powf(0.62);
            if sapc > -0.027 {
                0.0
            } else {
                (sapc + 0.027) * 1.14
            }
        };
        (lc * 100.0).clamp(-108.0, 108.0)
    }
}

#[cfg(test)]
mod apca_tests {
    use super::*;

    #[test]
    fn apca_lc_is_polarity_aware_and_bounded() {
        assert!(
            Color::BLACK.apca_lc(Color::WHITE) > 75.0,
            "dark ink on a light surface is strongly positive"
        );
        assert!(
            Color::WHITE.apca_lc(Color::BLACK) < -75.0,
            "light ink on a dark surface is strongly negative"
        );
        assert_eq!(
            Color::rgb(120, 120, 120).apca_lc(Color::rgb(120, 120, 120)),
            0.0
        );
        assert_eq!(Color::BLACK.apca_lc(Color::BLACK), 0.0);
    }
}
