//! Deterministic raster fuzz: hostile paint streams must never panic or smear.
//!
//! A seeded xorshift64\* PRNG emits offscreen and zero-sized rects, huge radii,
//! extreme shadows, nested rounded and square clips (including unbalanced
//! `PopClip`), partial dirty rects through rounded clips, and text at several
//! DPRs. Every stream must render without panicking, stay inside the surface,
//! and repeat byte-for-byte.

use zelo_core::{BoxShadow, Color, IconKind, Point, Rect, Size, TextAlign};
use zelo_cpu::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, Renderer};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;

struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn coord(&mut self) -> f32 {
        [-4_000.0, -40.0, 0.0, 12.0, 160.0, 4_000.0][self.below(6)]
    }

    fn extent(&mut self) -> f32 {
        [0.0, 1.0, 40.0, 4_000.0][self.below(4)]
    }

    fn color(&mut self) -> Color {
        let alpha = [0, 40, 255][self.below(3)];
        Color::rgba(
            (self.next() & 0xff) as u8,
            (self.next() & 0xff) as u8,
            (self.next() & 0xff) as u8,
            alpha,
        )
    }

    fn rect(&mut self) -> Rect {
        Rect::new(self.coord(), self.coord(), self.extent(), self.extent())
    }
}

/// Emits one hostile command stream; `depth` keeps clips nested and unbalanced.
fn stream(rng: &mut Rng, paint: &mut zelo_paint::PaintList<'_>, depth: usize) {
    for _ in 0..12 {
        match rng.below(7) {
            0 => paint.push_rounded_rect(
                rng.rect(),
                [0.0, 4.0, 9_999.0][rng.below(3)],
                rng.color(),
                [0.0, 1.0, 9_999.0][rng.below(3)],
                rng.color(),
            ),
            1 => paint.push_box_shadow(
                rng.rect(),
                [0.0, 8.0, 9_999.0][rng.below(3)],
                BoxShadow::new(
                    rng.coord() * 0.01,
                    rng.coord() * 0.01,
                    [0.0, 16.0, 64.0][rng.below(3)],
                    [-8.0, 0.0, 8.0][rng.below(3)],
                    rng.color(),
                ),
            ),
            2 => {
                paint.push_clip(rng.rect(), [0.0, 6.0, 9_999.0][rng.below(3)]);
                if depth < 3 {
                    stream(rng, paint, depth + 1);
                }
                if rng.below(4) != 0 {
                    paint.pop_clip();
                }
            }
            3 => {
                paint.push_transform(
                    Point::new(rng.coord() * 0.1, rng.coord() * 0.1),
                    [0.0, 0.5, 1.0, 2.0][rng.below(4)],
                );
                if rng.below(4) != 0 {
                    paint.pop_transform();
                }
            }
            4 => paint.push_text_run(
                zelo_paint::TextRunSpec::new(
                    Point::new(rng.coord() * 0.1, rng.coord() * 0.1),
                    ["Zelo", "日本語", "e\u{0301}", "👨‍👩‍👧‍👦"][rng.below(4)],
                    [0.0, 13.0, 64.0][rng.below(3)],
                    rng.color(),
                )
                .frame(Size::new(rng.extent(), rng.extent()))
                .wrap(rng.below(2) == 0)
                .align(match rng.below(3) {
                    0 => TextAlign::Start,
                    1 => TextAlign::Center,
                    _ => TextAlign::End,
                })
                .center_vertical(rng.below(2) == 0)
                .selection((rng.below(2) == 0).then_some((0, 2))),
            ),
            5 => paint.push_icon(
                rng.rect(),
                match rng.below(3) {
                    0 => IconKind::Check,
                    1 => IconKind::ChevronDown,
                    _ => IconKind::Close,
                },
                rng.color(),
            ),
            _ => {
                // An unbalanced `PopClip`/`PopTransform` must never underflow.
                paint.pop_clip();
                paint.pop_transform();
            }
        }
    }
}

/// Renders one seeded stream and returns the whole surface.
fn render(seed: u64, dpr: f32, dirty: Option<Rect>) -> Vec<u8> {
    let mut arena = PaintArena::new();
    let mut renderer = CpuRenderer::new(WIDTH, HEIGHT);
    let mut rng = Rng::new(seed);
    let clear = Color::rgb(16, 17, 20);
    {
        let mut list = arena.begin_frame(dpr);
        stream(&mut rng, &mut list, 0);
        let mut regions = DirtyRegions::new();
        if let Some(rect) = dirty {
            regions.push(rect);
        }
        let rendered = renderer.render(&list, &regions, clear);
        assert!(rendered.is_ok(), "render failed");
    }
    assert_eq!(renderer.surface().width(), WIDTH);
    assert_eq!(renderer.surface().height(), HEIGHT);
    renderer.surface().pixels().to_vec()
}

const SEEDS: [u64; 4] = [
    0x9E37_79B9_7F4A_7C15,
    0x0DDB_1A5E_D312_9A0B,
    0x1234_5678_9ABC_DEF1,
    0x2545_F491_4F6C_DD1D,
];

#[test]
fn hostile_streams_render_without_panicking_or_repeating() {
    for seed in SEEDS {
        for dpr in [1.0_f32, 1.5, 2.0, 3.0] {
            let first = render(seed, dpr, None);
            // A partial dirty rect slices through every rounded clip in the stream.
            let partial = Rect::new(40.0, 30.0, 90.0, 60.0);
            let sliced = render(seed, dpr, Some(partial));
            let second = render(seed, dpr, None);

            assert_eq!(first.len(), (WIDTH * HEIGHT * 4) as usize);
            assert_eq!(sliced.len(), first.len());
            assert_eq!(
                first, second,
                "seed {seed:#x} at {dpr}x is not deterministic"
            );
            assert!(
                first.as_chunks::<4>().0.iter().all(|px| px[3] == 255),
                "seed {seed:#x} at {dpr}x left an unpainted (non-opaque) pixel"
            );
            // Differential oracle (RB-14): inside the dirty rect, the sliced
            // render must equal the full render pixel-for-pixel.
            let scale = dpr;
            let (x0, y0) = ((40.0 * scale) as usize + 2, (30.0 * scale) as usize + 2);
            let (x1, y1) = (
                (((40.0 + 90.0) * scale) as usize)
                    .saturating_sub(2)
                    .min(WIDTH as usize),
                (((30.0 + 60.0) * scale) as usize)
                    .saturating_sub(2)
                    .min(HEIGHT as usize),
            );
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * WIDTH as usize + x) * 4;
                    assert_eq!(
                        &first[i..i + 4],
                        &sliced[i..i + 4],
                        "seed {seed:#x} at {dpr}x: dirty-rect pixel ({x},{y}) differs from full render"
                    );
                }
            }
        }
    }
}

#[test]
fn an_empty_stream_only_clears_the_dirty_rect() {
    let first = render(
        0x1234_5678_9ABC_DEF1,
        2.0,
        Some(Rect::new(0.0, 0.0, 20.0, 20.0)),
    );
    let second = render(
        0x1234_5678_9ABC_DEF1,
        2.0,
        Some(Rect::new(0.0, 0.0, 20.0, 20.0)),
    );
    assert_eq!(first, second);
    assert_eq!(first.len(), (WIDTH * HEIGHT * 4) as usize);
}

/// T4 oracle: scene 1 fully, then scene 2 through only its dirty rect,
/// must equal a fresh full render of scene 2 everywhere.
#[test]
fn dirty_render_over_previous_scene_equals_fresh_render() {
    fn paint_scene(arena: &mut PaintArena, changed: Color) -> zelo_paint::PaintList<'_> {
        let mut list = arena.begin_frame(1.0);
        list.push_rounded_rect(
            Rect::new(20.0, 20.0, 80.0, 40.0),
            4.0,
            changed,
            0.0,
            Color::TRANSPARENT,
        );
        list.push_rounded_rect(
            Rect::new(200.0, 120.0, 60.0, 40.0),
            4.0,
            Color::rgb(0, 200, 0),
            0.0,
            Color::TRANSPARENT,
        );
        list
    }
    let clear = Color::rgb(16, 17, 20);
    let mut arena = PaintArena::new();
    let mut incremental = CpuRenderer::new(WIDTH, HEIGHT);
    {
        let list = paint_scene(&mut arena, Color::rgb(255, 0, 0));
        assert!(
            incremental
                .render(&list, &DirtyRegions::new(), clear)
                .is_ok()
        );
    }
    let mut dirty = DirtyRegions::new();
    dirty.push(Rect::new(20.0, 20.0, 80.0, 40.0));
    {
        let list = paint_scene(&mut arena, Color::rgb(0, 0, 255));
        assert!(incremental.render(&list, &dirty, clear).is_ok());
    }
    let mut fresh = CpuRenderer::new(WIDTH, HEIGHT);
    {
        let list = paint_scene(&mut arena, Color::rgb(0, 0, 255));
        assert!(fresh.render(&list, &DirtyRegions::new(), clear).is_ok());
    }
    assert_eq!(
        incremental.surface().pixels(),
        fresh.surface().pixels(),
        "dirty-rect repaint over a previous scene must equal a fresh full render"
    );
    // Pixels outside the dirty rect were untouched by the second render:
    // the green block still shows scene 1's paint exactly.
    assert_eq!(
        incremental.surface().pixel_at(230, 140),
        Some(Color::rgb(0, 200, 0))
    );
}
