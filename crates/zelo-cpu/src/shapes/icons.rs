//! Built-in vector icon masks and their bounded cache
//! (pure-move extraction from `shapes.rs` for the LOC ratchet).

use zelo_core::IconKind;
use zeno::{Cap, Command, Format, Join, Mask, Origin, Stroke, Style, Vector};

/// Normalized point → physical vector.
fn pt(w: f32, h: f32, x: f32, y: f32) -> Vector {
    Vector::new(w * x, h * y)
}

/// Open or closed polyline from normalized points.
fn path(w: f32, h: f32, points: &[(f32, f32)], close: bool) -> Vec<Command> {
    let mut out = Vec::with_capacity(points.len() + usize::from(close));
    for (index, &(x, y)) in points.iter().enumerate() {
        out.push(if index == 0 {
            Command::MoveTo(pt(w, h, x, y))
        } else {
            Command::LineTo(pt(w, h, x, y))
        });
    }
    if close {
        out.push(Command::Close);
    }
    out
}

/// Contiguous arc of the 16-gon (inclusive), for crescents and dials.
fn arc(w: f32, h: f32, cx: f32, cy: f32, r: f32, from: usize, to: usize) -> Vec<Command> {
    let mut out = Vec::with_capacity(to - from + 1);
    for (index, &(cos, sin)) in CIRCLE16[from..=to].iter().enumerate() {
        let point = Vector::new(w * (cx + r * cos), h * (cy + r * sin));
        out.push(if index == 0 {
            Command::MoveTo(point)
        } else {
            Command::LineTo(point)
        });
    }
    out
}

/// Unit-circle 16-gon vertices (T37d), exact on every platform (no libm
/// `sin`/`cos`): sagitta r(1-cos(pi/16)) is ~1.9% of r, well under a pixel
/// at icon sizes. a=cos(pi/8), b=sin(pi/8), c=cos(pi/4).
const CIRCLE16: [(f32, f32); 16] = {
    let (a, b, c) = (
        0.923_879_5_f32,
        0.382_683_4_f32,
        std::f32::consts::FRAC_1_SQRT_2,
    );
    [
        (1.0, 0.0),
        (a, b),
        (c, c),
        (b, a),
        (0.0, 1.0),
        (-b, a),
        (-c, c),
        (-a, b),
        (-1.0, 0.0),
        (-a, -b),
        (-c, -c),
        (-b, -a),
        (0.0, -1.0),
        (b, -a),
        (c, -c),
        (a, -b),
    ]
};

/// Cached rasterized icon mask (T37d): alpha bytes + placement.
#[derive(Debug)]
pub(crate) struct IconPaint {
    pub(crate) alpha: Vec<u8>,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Bounded icon-mask cache keyed by (kind, pixel size); a second repaint
/// of the same icon at the same size builds no mask (T37d).
#[derive(Debug, Default)]
pub(crate) struct IconCache {
    map: std::collections::HashMap<(IconKind, u32, u32), IconPaint>,
    /// Masks built so far (test observability).
    pub(crate) builds: usize,
}

const MAX_ICON_MASKS: usize = 64;

static EMPTY_ICON_PAINT: IconPaint = IconPaint {
    alpha: Vec::new(),
    left: 0,
    top: 0,
    width: 0,
    height: 0,
};

impl IconCache {
    pub(crate) fn get(&mut self, kind: IconKind, w: f32, h: f32, stroke_w: f32) -> &IconPaint {
        // Quantise to whole pixels + decide which bits matter: stroke_w is
        // a pure function of (w,h) in draw_icon, so (kind,w,h) suffices.
        let key = (kind, w.round().max(1.0) as u32, h.round().max(1.0) as u32);
        if !self.map.contains_key(&key) {
            if self.map.len() >= MAX_ICON_MASKS {
                self.map.clear();
            }
            self.builds += 1;
            let paint = build_icon_paint(kind, w, h, stroke_w);
            self.map.insert(key, paint);
        }
        match self.map.get(&key) {
            Some(paint) => paint,
            // Unreachable by construction (inserted above); an empty
            // paint keeps this total without unwrap/panic lints tripping.
            None => &EMPTY_ICON_PAINT,
        }
    }
}

/// 16-gon approximating a circle, used by the ring-shaped icons.
pub(super) fn ring(w: f32, h: f32, cx: f32, cy: f32, r: f32) -> Vec<Command> {
    let mut commands = Vec::with_capacity(17);
    for (step, (cos, sin)) in CIRCLE16.into_iter().enumerate() {
        let point = Vector::new(w * (cx + r * cos), h * (cy + r * sin));
        commands.push(if step == 0 {
            Command::MoveTo(point)
        } else {
            Command::LineTo(point)
        });
    }
    commands.push(Command::Close);
    commands
}

/// Builds (and rasterizes) one icon mask; called only on cache misses.
pub(crate) fn build_icon_paint(kind: IconKind, w: f32, h: f32, stroke_w: f32) -> IconPaint {
    let commands = match kind {
        IconKind::Check => vec![
            Command::MoveTo(Vector::new(w * 0.24, h * 0.53)),
            Command::LineTo(Vector::new(w * 0.43, h * 0.72)),
            Command::LineTo(Vector::new(w * 0.77, h * 0.30)),
        ],
        IconKind::ChevronDown => vec![
            Command::MoveTo(Vector::new(w * 0.22, h * 0.36)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.64)),
            Command::LineTo(Vector::new(w * 0.78, h * 0.36)),
        ],
        IconKind::Close => vec![
            Command::MoveTo(Vector::new(w * 0.28, h * 0.28)),
            Command::LineTo(Vector::new(w * 0.72, h * 0.72)),
            Command::MoveTo(Vector::new(w * 0.72, h * 0.28)),
            Command::LineTo(Vector::new(w * 0.28, h * 0.72)),
        ],
        IconKind::Search => {
            let mut commands = ring(w, h, 0.42, 0.42, 0.20);
            commands.push(Command::MoveTo(Vector::new(w * 0.57, h * 0.57)));
            commands.push(Command::LineTo(Vector::new(w * 0.78, h * 0.78)));
            commands
        }
        IconKind::Plus => vec![
            Command::MoveTo(Vector::new(w * 0.50, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.76)),
            Command::MoveTo(Vector::new(w * 0.24, h * 0.50)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.50)),
        ],
        IconKind::Minus => vec![
            Command::MoveTo(Vector::new(w * 0.24, h * 0.50)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.50)),
        ],
        IconKind::ChevronRight => vec![
            Command::MoveTo(Vector::new(w * 0.36, h * 0.22)),
            Command::LineTo(Vector::new(w * 0.64, h * 0.50)),
            Command::LineTo(Vector::new(w * 0.36, h * 0.78)),
        ],
        IconKind::ChevronUp => vec![
            Command::MoveTo(Vector::new(w * 0.22, h * 0.64)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.36)),
            Command::LineTo(Vector::new(w * 0.78, h * 0.64)),
        ],
        IconKind::Info => {
            let mut commands = ring(w, h, 0.50, 0.50, 0.28);
            commands.push(Command::MoveTo(Vector::new(w * 0.50, h * 0.38)));
            commands.push(Command::LineTo(Vector::new(w * 0.50, h * 0.42)));
            commands.push(Command::MoveTo(Vector::new(w * 0.50, h * 0.54)));
            commands.push(Command::LineTo(Vector::new(w * 0.50, h * 0.68)));
            commands
        }
        IconKind::Warning => vec![
            Command::MoveTo(Vector::new(w * 0.50, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.79, h * 0.75)),
            Command::LineTo(Vector::new(w * 0.21, h * 0.75)),
            Command::Close,
            Command::MoveTo(Vector::new(w * 0.50, h * 0.46)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.60)),
            Command::MoveTo(Vector::new(w * 0.50, h * 0.67)),
            Command::LineTo(Vector::new(w * 0.50, h * 0.70)),
        ],
        IconKind::Copy => vec![
            Command::MoveTo(Vector::new(w * 0.36, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.24)),
            Command::LineTo(Vector::new(w * 0.76, h * 0.64)),
            Command::LineTo(Vector::new(w * 0.36, h * 0.64)),
            Command::Close,
            Command::MoveTo(Vector::new(w * 0.24, h * 0.36)),
            Command::LineTo(Vector::new(w * 0.24, h * 0.76)),
            Command::LineTo(Vector::new(w * 0.64, h * 0.76)),
        ],
        IconKind::Trash => vec![
            Command::MoveTo(Vector::new(w * 0.22, h * 0.30)),
            Command::LineTo(Vector::new(w * 0.78, h * 0.30)),
            Command::MoveTo(Vector::new(w * 0.42, h * 0.30)),
            Command::LineTo(Vector::new(w * 0.42, h * 0.22)),
            Command::LineTo(Vector::new(w * 0.58, h * 0.22)),
            Command::LineTo(Vector::new(w * 0.58, h * 0.30)),
            Command::MoveTo(Vector::new(w * 0.30, h * 0.30)),
            Command::LineTo(Vector::new(w * 0.35, h * 0.78)),
            Command::LineTo(Vector::new(w * 0.65, h * 0.78)),
            Command::LineTo(Vector::new(w * 0.70, h * 0.30)),
        ],
        IconKind::ChevronLeft => path(w, h, &[(0.64, 0.22), (0.36, 0.50), (0.64, 0.78)], false),
        IconKind::ArrowLeft => {
            let mut c = path(w, h, &[(0.78, 0.50), (0.22, 0.50)], false);
            c.extend(path(
                w,
                h,
                &[(0.44, 0.30), (0.22, 0.50), (0.44, 0.70)],
                false,
            ));
            c
        }
        IconKind::ArrowRight => {
            let mut c = path(w, h, &[(0.22, 0.50), (0.78, 0.50)], false);
            c.extend(path(
                w,
                h,
                &[(0.56, 0.30), (0.78, 0.50), (0.56, 0.70)],
                false,
            ));
            c
        }
        IconKind::ArrowUp => {
            let mut c = path(w, h, &[(0.50, 0.78), (0.50, 0.22)], false);
            c.extend(path(
                w,
                h,
                &[(0.30, 0.44), (0.50, 0.22), (0.70, 0.44)],
                false,
            ));
            c
        }
        IconKind::ArrowDown => {
            let mut c = path(w, h, &[(0.50, 0.22), (0.50, 0.78)], false);
            c.extend(path(
                w,
                h,
                &[(0.30, 0.56), (0.50, 0.78), (0.70, 0.56)],
                false,
            ));
            c
        }
        IconKind::Settings => {
            let mut c = ring(w, h, 0.50, 0.50, 0.20);
            for &(x, y) in &[(0.50, 0.18), (0.50, 0.82), (0.18, 0.50), (0.82, 0.50)] {
                c.extend(path(
                    w,
                    h,
                    &[(x, y), (x + (x - 0.50) * 0.14, y + (y - 0.50) * 0.14)],
                    false,
                ));
            }
            c
        }
        IconKind::Home => {
            let mut c = path(w, h, &[(0.18, 0.48), (0.50, 0.20), (0.82, 0.48)], false);
            c.extend(path(
                w,
                h,
                &[(0.28, 0.44), (0.28, 0.80), (0.72, 0.80), (0.72, 0.44)],
                false,
            ));
            c
        }
        IconKind::Folder => path(
            w,
            h,
            &[
                (0.18, 0.30),
                (0.44, 0.30),
                (0.52, 0.42),
                (0.82, 0.42),
                (0.82, 0.76),
                (0.18, 0.76),
            ],
            true,
        ),
        IconKind::File => {
            let mut c = path(
                w,
                h,
                &[
                    (0.28, 0.18),
                    (0.60, 0.18),
                    (0.74, 0.32),
                    (0.74, 0.82),
                    (0.28, 0.82),
                ],
                true,
            );
            c.extend(path(
                w,
                h,
                &[(0.60, 0.18), (0.60, 0.32), (0.74, 0.32)],
                false,
            ));
            c
        }
        IconKind::Sun => {
            let mut c = ring(w, h, 0.50, 0.50, 0.18);
            for &(x0, y0, x1, y1) in &[
                (0.50, 0.14, 0.50, 0.06),
                (0.50, 0.86, 0.50, 0.94),
                (0.14, 0.50, 0.06, 0.50),
                (0.86, 0.50, 0.94, 0.50),
            ] {
                c.extend(path(w, h, &[(x0, y0), (x1, y1)], false));
            }
            c
        }
        IconKind::Moon => arc(w, h, 0.50, 0.50, 0.30, 2, 14),
        IconKind::Command => {
            let mut c = path(
                w,
                h,
                &[(0.36, 0.34), (0.36, 0.66), (0.64, 0.66), (0.64, 0.34)],
                false,
            );
            c.extend(path(w, h, &[(0.50, 0.20), (0.50, 0.80)], false));
            c.extend(path(w, h, &[(0.20, 0.50), (0.80, 0.50)], false));
            c
        }
        IconKind::Filter => {
            let mut c = path(w, h, &[(0.20, 0.30), (0.80, 0.30)], false);
            c.extend(path(w, h, &[(0.32, 0.50), (0.68, 0.50)], false));
            c.extend(path(w, h, &[(0.44, 0.70), (0.56, 0.70)], false));
            c
        }
        IconKind::MoreHorizontal => path(
            w,
            h,
            &[
                (0.25, 0.50),
                (0.28, 0.50),
                (0.49, 0.50),
                (0.52, 0.50),
                (0.73, 0.50),
                (0.76, 0.50),
            ],
            false,
        ),
        IconKind::MoreVertical => path(
            w,
            h,
            &[
                (0.50, 0.25),
                (0.50, 0.28),
                (0.50, 0.49),
                (0.50, 0.52),
                (0.50, 0.73),
                (0.50, 0.76),
            ],
            false,
        ),
        IconKind::Eye => {
            let mut c = path(
                w,
                h,
                &[(0.16, 0.50), (0.50, 0.26), (0.84, 0.50), (0.50, 0.74)],
                true,
            );
            c.extend(ring(w, h, 0.50, 0.50, 0.11));
            c
        }
        IconKind::EyeOff => {
            let mut c = path(
                w,
                h,
                &[(0.16, 0.50), (0.50, 0.26), (0.84, 0.50), (0.50, 0.74)],
                true,
            );
            c.extend(path(w, h, &[(0.20, 0.80), (0.80, 0.20)], false));
            c
        }
        IconKind::ExternalLink => {
            let mut c = path(w, h, &[(0.68, 0.20), (0.80, 0.20), (0.80, 0.32)], false);
            c.extend(path(w, h, &[(0.80, 0.20), (0.42, 0.58)], false));
            c.extend(path(
                w,
                h,
                &[
                    (0.72, 0.48),
                    (0.72, 0.80),
                    (0.20, 0.80),
                    (0.20, 0.28),
                    (0.52, 0.28),
                ],
                false,
            ));
            c
        }
        IconKind::Refresh => {
            let mut c = arc(w, h, 0.50, 0.50, 0.28, 0, 11);
            c.extend(path(
                w,
                h,
                &[(0.68, 0.16), (0.78, 0.28), (0.64, 0.32)],
                false,
            ));
            c
        }
        IconKind::Download => {
            let mut c = path(w, h, &[(0.50, 0.20), (0.50, 0.68)], false);
            c.extend(path(
                w,
                h,
                &[(0.32, 0.50), (0.50, 0.68), (0.68, 0.50)],
                false,
            ));
            c.extend(path(w, h, &[(0.22, 0.80), (0.78, 0.80)], false));
            c
        }
        IconKind::Upload => {
            let mut c = path(w, h, &[(0.50, 0.68), (0.50, 0.20)], false);
            c.extend(path(
                w,
                h,
                &[(0.32, 0.38), (0.50, 0.20), (0.68, 0.38)],
                false,
            ));
            c.extend(path(w, h, &[(0.22, 0.80), (0.78, 0.80)], false));
            c
        }
        IconKind::CheckCircle => {
            let mut c = ring(w, h, 0.50, 0.50, 0.30);
            c.extend(path(
                w,
                h,
                &[(0.36, 0.50), (0.46, 0.60), (0.66, 0.38)],
                false,
            ));
            c
        }
        IconKind::AlertCircle => {
            let mut c = ring(w, h, 0.50, 0.50, 0.30);
            c.extend(path(w, h, &[(0.50, 0.34), (0.50, 0.56)], false));
            c.extend(path(w, h, &[(0.50, 0.66), (0.52, 0.66)], false));
            c
        }
        IconKind::Sliders => {
            let mut c = path(w, h, &[(0.20, 0.32), (0.80, 0.32)], false);
            c.extend(path(w, h, &[(0.20, 0.50), (0.80, 0.50)], false));
            c.extend(path(w, h, &[(0.20, 0.68), (0.80, 0.68)], false));
            c.extend(path(w, h, &[(0.38, 0.24), (0.38, 0.40)], false));
            c.extend(path(w, h, &[(0.62, 0.42), (0.62, 0.58)], false));
            c.extend(path(w, h, &[(0.34, 0.60), (0.34, 0.76)], false));
            c
        }
    };

    let mut stroke = Stroke::new(stroke_w);
    stroke.cap(Cap::Round).join(Join::Round);
    let (mask, placement) = Mask::new(&commands)
        .style(Style::Stroke(stroke))
        .format(Format::Alpha)
        .origin(Origin::TopLeft)
        .render();
    IconPaint {
        alpha: mask.to_vec(),
        left: placement.left,
        top: placement.top,
        width: placement.width,
        height: placement.height,
    }
}
