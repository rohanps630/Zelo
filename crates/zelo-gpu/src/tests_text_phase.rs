//! Regression: a text run whose origin sits on a fractional physical row
//! must land on the same pixel rows as the CPU reference. The CPU snaps each
//! glyph baseline to `round(origin_y + glyph_y)`; the GPU used to rasterize
//! the mask at a zero origin and place the quad at the fractional row, so a
//! `.5` origin (the catalog's "Card & Tabs" body copy) came out one pixel
//! higher. Skips without an adapter, like the other parity tests.

use super::*;
use zelo_core::{Color, Point, Size};
use zelo_cpu::{CpuRenderer, RenderBackend as _};
use zelo_paint::{PaintArena, Renderer as _, TextRunSpec};

/// Rows of `surface` that hold any ink (a channel well below white).
fn ink_rows(surface: &SurfaceBuffer) -> Vec<u32> {
    (0..surface.height())
        .filter(|&y| {
            (0..surface.width()).any(|x| {
                surface
                    .pixel_at(x, y)
                    .is_some_and(|p| p.r < 200 || p.g < 200 || p.b < 200)
            })
        })
        .collect()
}

fn differing_pixels(gpu: &SurfaceBuffer, cpu: &SurfaceBuffer, tol: u8) -> usize {
    gpu.pixels()
        .chunks(4)
        .zip(cpu.pixels().chunks(4))
        .filter(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .take(3)
                .any(|(x, y)| x.abs_diff(*y) > tol)
        })
        .count()
}

fn text_scene<'a>(arena: &'a mut PaintArena, y: f32) -> PaintList<'a> {
    let mut list = arena.begin_frame(1.0);
    list.push_text_run(
        TextRunSpec::new(
            Point::new(10.0, y),
            "The preview lives on an elevated surface",
            14.0,
            Color::BLACK,
        )
        .frame(Size::new(360.0, 18.76)),
    );
    list
}

#[test]
fn text_on_fractional_row_matches_cpu_rows() {
    let Some(mut gpu) = super::tests::try_gpu_or_report() else {
        return;
    };
    for y in [20.0_f32, 20.25, 20.5, 20.75] {
        let mut cpu = CpuRenderer::new(400, 60);
        gpu.resize_surface(400, 60);
        let mut arena = PaintArena::new();
        {
            let list = text_scene(&mut arena, y);
            assert_eq!(
                gpu.render(&list, &DirtyRegions::new(), Color::WHITE),
                Ok(())
            );
        }
        {
            let list = text_scene(&mut arena, y);
            assert_eq!(
                cpu.render(&list, &DirtyRegions::new(), Color::WHITE),
                Ok(())
            );
        }
        let cpu_rows = ink_rows(cpu.surface());
        assert!(!cpu_rows.is_empty(), "origin y {y}: CPU drew no ink");
        assert_eq!(
            ink_rows(gpu.surface()),
            cpu_rows,
            "origin y {y}: GPU text rows differ from the CPU reference"
        );
        let d = differing_pixels(gpu.surface(), cpu.surface(), 64);
        assert!(
            d <= 150,
            "origin y {y}: {d} px differ strongly (glyph edges only)"
        );
    }
}
