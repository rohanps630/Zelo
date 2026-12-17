//! Fractional-DPR placement decision (Phase 5a, docs/TYPOGRAPHY.md):
//! shaped advances carry quarter-pixel phases at every scale, but
//! painting snaps to whole physical pixels at fractional DPR. This
//! test pins that decision so enabling quarter phases at 1.5/2.0 DPR
//! (a deliberate, golden-changing change) cannot happen accidentally:
//! at fractional scales the atlas must hold exactly one mask per
//! distinct glyph (phase 0), while at 1.0 the same text caches more
//! than one mask per glyph on average (phase-keyed, T35c).

use super::*;
use crate::CpuRenderer;
use std::collections::BTreeSet;
use zelo_paint::{DirtyRegions, PaintArena, Renderer, TextRunSpec};

const TEXT: &str = "AVAVAWAZelo";

fn distinct_glyphs(engine: &mut TextEngine, scale: f32) -> (usize, usize) {
    let layout = engine.build_layout(
        TEXT,
        16.0,
        FontWeight::Regular,
        TextFamily::Sans,
        FontStyle::Normal,
        false,
        scale,
        None,
        &[],
        None,
        None,
    );
    let mut ids = BTreeSet::new();
    let mut phased = BTreeSet::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            for glyph in run.positioned_glyphs() {
                let _ = ids.insert(glyph.id);
                let _ = phased.insert((
                    glyph.id,
                    super::atlas::shift::quantize_phase(glyph.x.fract()),
                ));
            }
        }
    }
    (ids.len(), phased.len())
}

fn paint_at(scale: f32) -> CpuRenderer {
    let side = (200.0 * scale) as u32;
    let mut renderer = CpuRenderer::new(side, (80.0 * scale) as u32);
    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(scale);
    list.push_text_run(
        TextRunSpec::new(Point::new(4.0, 4.0), TEXT, 16.0, Color::WHITE)
            .frame(Size::new(190.0, 64.0)),
    );
    let _ = renderer.render(&list, &DirtyRegions::new(), Color::BLACK);
    renderer
}

#[test]
fn fractional_dpr_paints_integer_phases_only() {
    let mut engine = TextEngine::new();
    for scale in [1.5_f32, 2.0] {
        let (distinct, phased) = distinct_glyphs(&mut engine, scale);
        assert!(
            phased > distinct,
            "shaping at {scale}x carries non-zero quarter phases \
             (distinct={distinct}, phased={phased}); the pin below is \
             only meaningful while that is true"
        );
        let renderer = paint_at(scale);
        let cached = renderer.text_engine().atlas().len();
        assert_eq!(
            cached, distinct,
            "at {scale}x painting must snap to whole physical pixels: \
             one phase-0 mask per distinct glyph ({distinct}), got {cached}. \
             Enabling quarter phases at fractional DPR changes the \
             1.5/2.0 goldens and needs the TYPOGRAPHY.md ADR revisited."
        );
    }
}

#[test]
fn unit_dpr_paints_quarter_phases() {
    // Contrast case: at 1.0 DPR the same text caches phase-keyed
    // masks (more entries than distinct glyphs), proving the pin
    // above measures placement rather than a short text.
    let mut engine = TextEngine::new();
    let (distinct, phased) = distinct_glyphs(&mut engine, 1.0);
    assert!(phased > distinct, "1.0x shaping has quarter phases");
    let renderer = paint_at(1.0);
    let cached = renderer.text_engine().atlas().len();
    assert!(
        cached > distinct,
        "1.0x painting caches phase-keyed masks: distinct={distinct}, cached={cached}"
    );
}

#[test]
fn fractional_dpr_exact_boundary_text_does_not_wrap() {
    // Review repro (Phase 5a follow-up): the catalog Overview helper
    // "As it appears on invoices." (11.5px) measures exactly the
    // 143.69 logical column at 1.0x, but at 1.5x its physical width
    // lands ~0.01px over the break width and wraps to two lines,
    // which (with the stale flex-column height) collapsed the
    // "Full name" field. Line breaking at fractional scales gets
    // 0.05 physical px of slack so exact-boundary text stays on
    // one line; genuinely narrower widths still wrap.
    let text = "As it appears on invoices.";
    let mut engine = TextEngine::new();
    let one_line = engine.measure_text_styled(text, 11.5, FontWeight::Regular, None, 1.0);
    assert!(
        (one_line.height - 16.1).abs() < 0.5,
        "unwrapped helper is one 11.5px line: {}",
        one_line.height
    );
    if cfg!(feature = "bundled-font") {
        assert!(
            (one_line.width - 143.69).abs() < 1.0,
            "unwrapped helper width is the 143.69 column: {}",
            one_line.width
        );
    }
    // The catalog column width is exactly this measured width
    // (143.69006...): at 1.0 exact-fit stays one line. The 1.5 case
    // below uses the rounded column width 143.69 from the review
    // repro — at 1.5 the shaped physical width lands over the
    // scaled break width (215.53508 physical vs 215.535 break).
    let column = one_line.width;
    let at_one = engine.measure_text_styled(text, 11.5, FontWeight::Regular, Some(column), 1.0);
    assert!(
        (at_one.height - one_line.height).abs() < 0.5,
        "1.0x at the exact column width stays one line: {}",
        at_one.height
    );
    // Bundled Inter: the literal rounded column 143.69 (the repro).
    // Host fonts measure a different width entirely; there the
    // measured column is the exact-fit width and slack still applies.
    let frac_column = if cfg!(feature = "bundled-font") {
        143.69
    } else {
        column
    };
    let at_frac =
        engine.measure_text_styled(text, 11.5, FontWeight::Regular, Some(frac_column), 1.5);
    assert!(
        (at_frac.height - one_line.height).abs() < 0.5,
        "1.5x at the exact column width must stay one line (slack), \
         got height {} (two lines would be ~{})",
        at_frac.height,
        one_line.height * 2.0
    );
    // Slack is only for sub-pixel boundary noise: a genuinely
    // narrower width still wraps at 1.5x.
    let narrow = engine.measure_text_styled(text, 11.5, FontWeight::Regular, Some(100.0), 1.5);
    assert!(
        narrow.height > one_line.height * 1.5,
        "genuinely narrow width still wraps at 1.5x: {}",
        narrow.height
    );
    // Integer scales are unchanged by the slack rule (2.0 was clean).
    let at_two = engine.measure_text_styled(text, 11.5, FontWeight::Regular, Some(column), 2.0);
    assert!(
        (at_two.height - one_line.height).abs() < 0.5,
        "2.0x at the exact column width stays one line: {}",
        at_two.height
    );
}

#[test]
fn fractional_dpr_measures_the_same_logical_height() {
    // The decision's quality bound: line rhythm is scale-invariant,
    // so integer placement error (<= 0.5 physical px) is the only
    // fractional-DPR text difference — never a layout difference.
    let mut engine = TextEngine::new();
    let at1 = engine.measure_text_styled(TEXT, 16.0, FontWeight::Regular, None, 1.0);
    for scale in [1.5_f32, 2.0] {
        let measured = engine.measure_text_styled(TEXT, 16.0, FontWeight::Regular, None, scale);
        assert!(
            (measured.height - at1.height).abs() < 0.5,
            "logical height agrees at {scale}x: {} vs {}",
            measured.height,
            at1.height
        );
        assert!(
            measured.width > 0.0 && at1.width > 0.0,
            "both scales measure a width"
        );
    }
}
