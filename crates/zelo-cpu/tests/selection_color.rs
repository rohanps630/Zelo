//! Selection/caret colour overrides and group-opacity interaction
//! (moved from `text::tests` for the per-file LOC ratchet; T34b).

use zelo_core::{Color, Point, Size};
use zelo_cpu::CpuRenderer;
use zelo_paint::{DirtyRegions, PaintArena, Renderer as _, TextRunSpec};

#[test]
fn custom_selection_colour_and_group_opacity_apply() {
    // T34b: an explicit selection colour replaces the hard-coded one,
    // and a 50% group opacity halves the blend strength.
    let render = |color: Color, opacity: f32| {
        let mut renderer = CpuRenderer::new(160, 40);
        let mut paint = PaintArena::new();
        {
            let mut list = paint.begin_frame(1.0);
            list.push_transform(Point::ZERO, opacity);
            list.push_text_run(
                TextRunSpec::new(Point::new(4.0, 4.0), "hello world", 16.0, Color::WHITE)
                    .frame(Size::new(150.0, 24.0))
                    .selection(Some((0, 5)))
                    .selection_color(color),
            );
            list.pop_transform();
            assert_eq!(
                renderer.render(&list, &DirtyRegions::new(), Color::BLACK),
                Ok(())
            );
        }
        // The most selection-red pixel in the first glyphs' band (glyph
        // ink itself is white, so scan for the reddest sample).
        let surface = renderer.surface();
        let mut best = Color::BLACK;
        let mut best_score = -1_i32;
        for y in 4..24_u32 {
            for x in 4..40_u32 {
                let px = surface.pixel_at(x, y).unwrap_or(Color::BLACK);
                let score = i32::from(px.r) - i32::from(px.g);
                if score > best_score {
                    best_score = score;
                    best = px;
                }
            }
        }
        best
    };
    let full = render(Color::rgba(255, 0, 0, 255), 1.0);
    assert!(full.r > 200 && full.g < 80, "red selection: {full:?}");
    let half = render(Color::rgba(255, 0, 0, 255), 0.5);
    assert!(
        half.r < full.r && half.r > 60,
        "50% opacity must weaken the selection blend: half={half:?} full={full:?}"
    );
}
