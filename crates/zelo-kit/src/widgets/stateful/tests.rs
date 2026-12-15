use super::*;
use crate::{TextEdit, col};
use zelo_core::{Arena, FramePhase, Node, SemanticRole, Size, compute_layout};

fn mount(el: El) -> Result<Arena, zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let root = el.w(400.0).h(400.0).mount(&mut arena)?;
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, Size::new(400.0, 400.0))?;
    Ok(arena)
}

#[test]
fn accordion_state_toggles_and_opens_exclusively() {
    let mut state = AccordionState::new(3);
    assert!(state.is_open(0) && !state.is_open(1));
    assert!(state.toggle(1));
    assert!(state.is_open(1));
    assert!(state.open_exclusive(2));
    assert!(!state.is_open(0) && !state.is_open(1) && state.is_open(2));
    assert!(!state.toggle(99), "out of range is a no-op");
}

#[test]
fn number_and_range_states_clamp_and_snap() {
    let mut number = NumberInputState::new(5.0, 0.0, 10.0, 2.0);
    assert!(number.increment());
    assert_eq!(number.value(), 7.0);
    assert!(number.set_from_text("99"));
    assert_eq!(number.value(), 10.0);
    assert!(!number.increment(), "already at max");
    assert!(!number.set_from_text("abc"));

    let mut range = RangeSliderState::new(0.0, 0.0, 100.0, 5.0);
    assert!(range.set_from_pointer(Rect::new(0.0, 0.0, 200.0, 20.0), Point::new(103.0, 10.0)));
    assert_eq!(range.value(), 50.0);
    assert_eq!(range.normalized(), 0.5);
    assert!(range.step_by(-1));
    assert_eq!(range.value(), 45.0);
}

fn by_label<'a>(arena: &'a Arena, label: &str) -> Option<&'a Node> {
    arena
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))
        .map(|(_, node)| node)
}

fn by_text<'a>(arena: &'a Arena, text: &str) -> Option<&'a Node> {
    arena
        .iter()
        .find(|(_, node)| node.text.as_deref() == Some(text))
        .map(|(_, node)| node)
}

#[test]
fn stateful_widgets_carry_their_accessible_state() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let edit = TextEdit::single_line().with_text("42");
    let arena = mount(col().gap(8.0).children([
        collapsible(
            &theme,
            "Details",
            crate::text("Open body"),
            CollapsibleState::new(true),
            InteractionState::IDLE,
        ),
        collapsible(
            &theme,
            "Closed",
            crate::text("Hidden body"),
            CollapsibleState::new(false),
            InteractionState::IDLE,
        ),
        accordion(
            &theme,
            vec![
                ("One".to_owned(), crate::text("First body")),
                ("Two".to_owned(), crate::text("Second body")),
            ],
            &AccordionState::new(2),
            |_| InteractionState::IDLE,
        ),
        number_input(
            &theme,
            "Amount",
            &NumberInputState::new(42.0, 0.0, 100.0, 1.0),
            &edit,
            InteractionState::IDLE,
        ),
        range_slider(
            &theme,
            "Volume",
            &RangeSliderState::new(50.0, 0.0, 100.0, 5.0),
            200.0,
            InteractionState::IDLE,
        ),
    ]))?;

    let open_header = by_label(&arena, "Section Details").ok_or("open header")?;
    assert_eq!(open_header.expanded, Some(true));
    assert!(by_text(&arena, "Open body").is_some(), "open body mounts");

    let closed_header = by_label(&arena, "Section Closed").ok_or("closed header")?;
    assert_eq!(closed_header.expanded, Some(false));
    assert!(
        by_text(&arena, "Hidden body").is_none(),
        "closed body unmounts"
    );

    assert!(by_text(&arena, "First body").is_some());
    assert!(by_text(&arena, "Second body").is_none());

    let decrease = by_label(&arena, "Amount decrease").ok_or("stepper down")?;
    assert_eq!(
        decrease.numeric.map(|n| (n.value, n.min, n.max)),
        Some((42.0, Some(0.0), Some(100.0)))
    );
    let increase = by_label(&arena, "Amount increase").ok_or("stepper up")?;
    assert_eq!(increase.numeric.map(|n| n.value), Some(42.0));

    let volume = by_label(&arena, "Volume").ok_or("range slider")?;
    assert_eq!(volume.role, SemanticRole::Slider);
    assert_eq!(
        volume.numeric.map(|n| (n.value, n.min, n.max)),
        Some((50.0, Some(0.0), Some(100.0)))
    );
    Ok(())
}

#[test]
fn stateful_widgets_mount_cleanly() -> Result<(), zelo_core::PhaseError> {
    let theme = Theme::dark();
    let edit = TextEdit::single_line().with_text("42");
    let arena = mount(col().gap(8.0).children([
        collapsible(
            &theme,
            "Details",
            crate::text("Body"),
            CollapsibleState::new(true),
            InteractionState::IDLE,
        ),
        accordion(
            &theme,
            vec![
                ("One".to_owned(), crate::text("First")),
                ("Two".to_owned(), crate::text("Second")),
            ],
            &AccordionState::new(2),
            |_| InteractionState::IDLE,
        ),
        number_input(
            &theme,
            "Amount",
            &NumberInputState::new(42.0, 0.0, 100.0, 1.0),
            &edit,
            InteractionState::IDLE,
        ),
        range_slider(
            &theme,
            "Volume",
            &RangeSliderState::new(50.0, 0.0, 100.0, 5.0),
            200.0,
            InteractionState::IDLE,
        ),
    ]))?;
    assert!(arena.len() > 10, "every widget mounted: {}", arena.len());
    Ok(())
}
