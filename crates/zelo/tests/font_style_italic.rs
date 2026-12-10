//! T33d italic: the `font_style` element builder must reach the emitted
//! paint run (and default to `Normal`), and a rich-text span's italic
//! override must ride along in the run's spans.

use zelo_core::{FontStyle, PhaseError, TextSpan};

/// Emits one mounted element and returns `(font_style, spans)` per text run.
fn emit_runs(el: zelo::prelude::El) -> Result<Vec<(FontStyle, Vec<TextSpan>)>, PhaseError> {
    use zelo_core::{FramePhase, Size, compute_layout};
    use zelo_paint::{DirtyRegions, PaintArena, PaintCommand, emit_arena_with_interaction};

    let mut arena = zelo_core::Arena::new();
    let root = el.w(240.0).h(48.0).mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(240.0, 48.0))?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let mut paint = PaintArena::new();
    let mut list = paint.begin_frame(1.0);
    emit_arena_with_interaction(
        &arena,
        root,
        &mut list,
        &mut DirtyRegions::new(),
        Some(root),
        None,
    );
    let runs = list
        .commands()
        .iter()
        .filter_map(|command| match command {
            PaintCommand::TextRun {
                font_style, spans, ..
            } => Some((*font_style, spans.to_vec())),
            _ => None,
        })
        .collect();
    Ok(runs)
}

#[test]
fn font_style_builder_reaches_the_paint_run() -> Result<(), PhaseError> {
    use zelo::prelude::*;

    let italic = emit_runs(text("emphasis").font_style(FontStyle::Italic))?;
    assert_eq!(italic.len(), 1, "one text run emitted");
    assert_eq!(
        italic.first().map(|run| run.0),
        Some(FontStyle::Italic),
        "italic builder lands on the paint run"
    );

    let plain = emit_runs(text("emphasis"))?;
    assert_eq!(
        plain.first().map(|run| run.0),
        Some(FontStyle::Normal),
        "the default style stays Normal"
    );
    Ok(())
}

#[test]
fn italic_span_rides_along_in_the_paint_run() -> Result<(), PhaseError> {
    use zelo::prelude::*;

    let runs = emit_runs(
        text("plain italic tail")
            .span(TextSpan::new(6, 12).italic(true))
            .span(TextSpan::new(0, 5).italic(false)),
    )?;
    let run = runs.first();
    assert!(run.is_some(), "one text run emitted");
    let spans = run.map_or(&[][..], |r| &r.1);
    assert!(
        spans.iter().any(|span| span.italic == Some(true)),
        "the italic span survives emission: {spans:?}"
    );
    assert!(
        spans.iter().any(|span| span.italic == Some(false)),
        "the explicit non-italic span survives emission: {spans:?}"
    );
    assert_eq!(
        run.map(|r| r.0),
        Some(FontStyle::Normal),
        "spans do not change the run's own style"
    );
    Ok(())
}
