use super::*;
use zelo_core::{Edges, FlexDirection, FramePhase, LayoutStyle, Node, compute_layout};

#[test]
fn full_three_phase_pipeline_passes_invariants_across_dprs()
-> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(20.0),
            gap: 12.0,
            ..LayoutStyle::default()
        },
        bg_color: Some(Color::rgb(24, 26, 32)),
        radius: 12.0,
        ..Node::default()
    })?;
    let btn = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        focused: true,
        label: Some("SAVE".to_owned()),
        text: Some("SAVE".to_owned()),
        bg_color: Some(Color::rgb(24, 72, 168)),
        fg_color: Some(Color::WHITE),
        radius: 8.0,
        layout: LayoutStyle {
            width: Some(120.0),
            height: Some(40.0),
            padding: Edges::xy(14.0, 12.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, btn)?;

    let viewport = Size::new(320.0, 200.0);
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, viewport)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    for dpr in [1.0_f32, 1.5, 2.0] {
        let mut session = HeadlessSession::new(viewport, dpr);
        let violations = check_invariants(&arena, session.viewport_rect());
        assert!(violations.is_empty());
        session.render_arena(&arena, root, Color::rgb(16, 17, 20));
        let png_bytes = session.encode_png()?;
        assert!(png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
    }

    arena.transition_phase(FramePhase::InputMutation)?;
    Ok(())
}

#[test]
fn inert_ancestors_suppress_zero_size_and_missing_name_findings()
-> Result<(), Box<dyn std::error::Error>> {
    for (visible, disabled) in [(false, false), (true, true)] {
        let mut arena = Arena::new();
        let root = arena.insert(Node {
            bg_color: Some(Color::WHITE),
            ..Node::default()
        })?;
        let wrapper = arena.insert(Node {
            visible,
            disabled,
            ..Node::default()
        })?;
        arena.append_child(root, wrapper)?;
        // An unlabelled, zero-sized focusable button would violate both
        // ZeroSizedVisible and a11y.missing_name if its own flags were all
        // that mattered.
        let button = arena.insert(Node {
            role: SemanticRole::Button,
            focusable: true,
            ..Node::default()
        })?;
        arena.append_child(wrapper, button)?;

        let violations = check_invariants_located(&arena, Rect::new(0.0, 0.0, 300.0, 200.0));
        assert!(
            violations.is_empty(),
            "an inert ancestor must suppress findings: {violations:?}"
        );
        let mut diagnostics = Vec::new();
        crate::verify::check_names(&arena, &mut diagnostics);
        assert!(
            diagnostics.is_empty(),
            "an inert control needs no accessible name: {diagnostics:?}"
        );
    }
    Ok(())
}
