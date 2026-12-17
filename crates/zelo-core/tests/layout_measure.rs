//! Text-measure forwarding and differential layout oracle (T5c, T5d, T5e):
//! a recording fake `TextMeasure` proves spans/family reach the measure,
//! a call counter proves scale changes re-measure, and incremental layout
//! after mutation must equal a fresh layout of the same tree.

use zelo_core::{
    Arena, DirtyFlags, FontFamily, FontWeight, LayoutEngine, Node, PhaseError, Size, TextMeasure,
    TextSpan,
};

/// Deterministic fake whose size depends on every measured property.
#[derive(Debug)]
struct FakeMeasure {
    calls: usize,
    last_spans: Vec<TextSpan>,
    last_family: Option<FontFamily>,
    /// Simulates fractional-DPR shaping drift: advances grow by this
    /// factor when a test flips the device pixel ratio.
    width_scale: f32,
}

impl Default for FakeMeasure {
    fn default() -> Self {
        Self {
            calls: 0,
            last_spans: Vec::new(),
            last_family: None,
            width_scale: 1.0,
        }
    }
}

impl FakeMeasure {
    fn size_for(
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: FontFamily,
        spans: &[TextSpan],
        max_width: Option<f32>,
        width_scale: f32,
    ) -> Size {
        let unit = font_size
            * 0.5
            * width_scale
            * weight.advance_scale()
            * if family == FontFamily::Monospace {
                1.7
            } else {
                1.0
            };
        let bold_bonus: usize = spans
            .iter()
            .filter(|s| s.weight == Some(FontWeight::Bold))
            .map(|s| s.end.saturating_sub(s.start))
            .sum();
        let width = text.chars().count() as f32 * unit + bold_bonus as f32 * font_size * 0.05;
        let line_height = font_size * 1.25;
        match max_width {
            Some(max) if max > 0.0 && width > max => {
                let lines = (width / max).ceil().max(1.0);
                Size::new(max, lines * line_height)
            }
            _ => Size::new(width, line_height),
        }
    }
}

impl TextMeasure for FakeMeasure {
    fn measure_text(&mut self, text: &str, font_size: f32, max_width: Option<f32>) -> Size {
        self.calls += 1;
        Self::size_for(
            text,
            font_size,
            FontWeight::Regular,
            FontFamily::Sans,
            &[],
            max_width,
            self.width_scale,
        )
    }

    fn measure_text_spanned(
        &mut self,
        text: &str,
        font_size: f32,
        weight: FontWeight,
        family: FontFamily,
        spans: &[TextSpan],
        max_width: Option<f32>,
    ) -> Size {
        self.calls += 1;
        self.last_spans = spans.to_vec();
        self.last_family = Some(family);
        Self::size_for(
            text,
            font_size,
            weight,
            family,
            spans,
            max_width,
            self.width_scale,
        )
    }
}

fn text_node(text: Option<&str>) -> Node {
    Node {
        text: text.map(str::to_owned),
        font_size: 16.0,
        wrap: false,
        ..Node::default()
    }
}

fn root_with(child: Node) -> Result<(Arena, zelo_core::NodeId, zelo_core::NodeId), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: zelo_core::LayoutStyle {
            width: Some(400.0),
            height: Some(200.0),
            ..zelo_core::LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let leaf = arena.insert(child)?;
    arena.append_child(root, leaf)?;
    Ok((arena, root, leaf))
}

fn compute(
    arena: &mut Arena,
    root: zelo_core::NodeId,
    engine: &mut LayoutEngine,
    measure: &mut FakeMeasure,
    scale: f32,
) -> Result<(), PhaseError> {
    arena.transition_phase(zelo_core::FramePhase::LayoutFlush)?;
    engine.set_measure_scale(scale);
    engine.compute_with_measure(arena, root, Size::new(400.0, 200.0), measure)?;
    arena.transition_phase(zelo_core::FramePhase::PaintReadOnly)?;
    arena.transition_phase(zelo_core::FramePhase::InputMutation)?;
    Ok(())
}

fn mutate(
    arena: &mut Arena,
    id: zelo_core::NodeId,
    mutate: impl Fn(&mut Node),
) -> Result<(), PhaseError> {
    let next = {
        let mut node = arena
            .get(id)
            .cloned()
            .ok_or(PhaseError::MutationDuringPaint)?;
        mutate(&mut node);
        node
    };
    let flags = arena
        .get_mut(id)?
        .map_or(DirtyFlags::NONE, |node| node.reuse(next));
    if !flags.is_empty() {
        arena.mark_dirty(id, flags)?;
    }
    Ok(())
}

fn bounds_of(arena: &Arena, id: zelo_core::NodeId) -> zelo_core::Rect {
    arena.get(id).map_or(zelo_core::Rect::ZERO, |n| n.bounds)
}

#[test]
fn spans_and_family_reach_the_measure() -> Result<(), PhaseError> {
    let (mut arena, root, leaf) = root_with(text_node(Some("hello world")))?;
    mutate(&mut arena, leaf, |n| {
        n.text_spans
            .push(TextSpan::new(0, 5).weight(FontWeight::Bold));
        n.font_family = FontFamily::Monospace;
    })?;
    let mut engine = LayoutEngine::new();
    let mut measure = FakeMeasure::default();
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    assert_eq!(measure.last_family, Some(FontFamily::Monospace));
    assert_eq!(measure.last_spans.len(), 1, "spans must reach the measure");
    assert_eq!(measure.last_spans[0].weight, Some(FontWeight::Bold));

    // Changing only the spans re-invokes the measure (T5a + T5c).
    let calls_before = measure.calls;
    mutate(&mut arena, leaf, |n| {
        n.text_spans.clear();
    })?;
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    assert!(
        measure.calls > calls_before,
        "span-only change must re-measure"
    );
    assert!(measure.last_spans.is_empty());
    Ok(())
}

#[test]
fn scale_change_remeasures_text() -> Result<(), PhaseError> {
    let (mut arena, root, _leaf) = root_with(text_node(Some("measure me")))?;
    let mut engine = LayoutEngine::new();
    let mut measure = FakeMeasure::default();
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    let calls = measure.calls;
    assert!(calls > 0);
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    assert_eq!(measure.calls, calls, "unchanged scale must not re-measure");
    compute(&mut arena, root, &mut engine, &mut measure, 2.0)?;
    assert!(
        measure.calls > calls,
        "DPR-only change must re-measure (engine shapes at the DPR)"
    );
    Ok(())
}

/// Fractional-DPR stale-height repro (LIMITATIONS, "Sub-pixel text"):
/// text that fits one line at 1.0x wraps at 1.5x when shaped advances
/// drift over the break width. Every auto-height ancestor column must
/// grow with the leaf on a scale-only change — no rebuild, no style
/// edit in between.
#[test]
fn scale_change_regrows_nested_flex_columns() -> Result<(), PhaseError> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: zelo_core::LayoutStyle {
            width: Some(400.0),
            height: Some(200.0),
            ..zelo_core::LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let outer = arena.insert(Node::default())?;
    let inner = arena.insert(Node {
        layout: zelo_core::LayoutStyle {
            width: Some(100.0),
            ..zelo_core::LayoutStyle::default()
        },
        ..Node::default()
    })?;
    let leaf = arena.insert(Node {
        text: Some("aaaa bbbb cccc dddd".to_owned()),
        font_size: 10.0,
        wrap: true,
        ..Node::default()
    })?;
    arena.append_child(root, outer)?;
    arena.append_child(outer, inner)?;
    arena.append_child(inner, leaf)?;

    let mut engine = LayoutEngine::new();
    let mut measure = FakeMeasure::default();
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    // 19 chars x 5px = 95px fits the 100px column: one 12.5px line.
    assert!(
        (bounds_of(&arena, leaf).height - 12.5).abs() < 0.01,
        "one line at 1.0x: {:?}",
        bounds_of(&arena, leaf)
    );
    assert!(
        (bounds_of(&arena, outer).height - 12.5).abs() < 0.01,
        "outer column wraps the leaf at 1.0x: {:?}",
        bounds_of(&arena, outer)
    );

    // Fractional-DPR drift: advances grow 20%, the text wraps.
    measure.width_scale = 1.2;
    compute(&mut arena, root, &mut engine, &mut measure, 1.5)?;
    let leaf_bounds = bounds_of(&arena, leaf);
    assert!(
        (leaf_bounds.height - 25.0).abs() < 0.01,
        "leaf must re-wrap to two lines at 1.5x: {leaf_bounds:?}"
    );
    assert!(
        (bounds_of(&arena, inner).height - 25.0).abs() < 0.01,
        "inner column must grow with the wrapped leaf: {:?}",
        bounds_of(&arena, inner)
    );
    assert!(
        (bounds_of(&arena, outer).height - 25.0).abs() < 0.01,
        "outer column must grow with the wrapped leaf: {:?}",
        bounds_of(&arena, outer)
    );
    Ok(())
}

#[test]
fn text_removed_measures_zero() -> Result<(), PhaseError> {
    let (mut arena, root, leaf) = root_with(text_node(Some("hello world")))?;
    let mut engine = LayoutEngine::new();
    let mut measure = FakeMeasure::default();
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    let with_text = bounds_of(&arena, leaf);
    assert!(with_text.width > 0.0 && with_text.height > 0.0);

    mutate(&mut arena, leaf, |n| {
        n.text = None;
    })?;
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    let without = bounds_of(&arena, leaf);
    assert_eq!(
        without.height, 0.0,
        "losing text must measure zero height (width is parent stretch), got {without:?}"
    );
    Ok(())
}

/// T5e oracle: mutate an existing tree through every measured property;
/// incremental bounds must equal a fresh engine over the same final tree.
#[test]
fn incremental_layout_equals_fresh_layout_after_mutations() -> Result<(), PhaseError> {
    let (mut arena, root, leaf) = root_with(text_node(None))?;
    let mut engine = LayoutEngine::new();
    let mut measure = FakeMeasure::default();
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;

    // Gain text, then change every measured property in turn.
    mutate(&mut arena, leaf, |n| {
        n.text = Some("hello world wrap me please".to_owned());
    })?;
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    mutate(&mut arena, leaf, |n| {
        n.font_family = FontFamily::Monospace;
        n.font_weight = FontWeight::Bold;
        n.font_size = 20.0;
        n.wrap = true;
        n.text_spans
            .push(TextSpan::new(0, 5).weight(FontWeight::Regular));
    })?;
    compute(&mut arena, root, &mut engine, &mut measure, 1.0)?;
    mutate(&mut arena, leaf, |n| {
        n.text = Some("hi".to_owned());
        n.font_family = FontFamily::Sans;
    })?;
    compute(&mut arena, root, &mut engine, &mut measure, 2.0)?;
    let incremental: Vec<_> = arena
        .iter()
        .map(|(id, n)| (id, n.bounds))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(_, b)| b)
        .collect();

    // Fresh arena + engine with the final node states.
    let final_leaf = {
        let mut n = text_node(Some("hi"));
        n.font_size = 20.0;
        n.font_weight = FontWeight::Bold;
        n.wrap = true;
        n.text_spans
            .push(TextSpan::new(0, 5).weight(FontWeight::Regular));
        n
    };
    let (mut fresh_arena, fresh_root, _fresh_leaf) = root_with(final_leaf)?;
    let mut fresh_engine = LayoutEngine::new();
    let mut fresh_measure = FakeMeasure::default();
    compute(
        &mut fresh_arena,
        fresh_root,
        &mut fresh_engine,
        &mut fresh_measure,
        2.0,
    )?;
    let fresh: Vec<_> = fresh_arena.iter().map(|(_, n)| n.bounds).collect();
    assert_eq!(
        incremental.len(),
        fresh.len(),
        "node counts differ: incremental {incremental:?} fresh {fresh:?}"
    );
    for (i, (a, b)) in incremental.iter().zip(fresh.iter()).enumerate() {
        assert_eq!(a, b, "node {i} bounds differ: incremental vs fresh");
    }
    Ok(())
}
