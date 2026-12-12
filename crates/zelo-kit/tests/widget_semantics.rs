//! Widget semantics contracts (T28b–T28g): button_auto palette split,
//! scrollbar tab-stop removal, state-aware text helpers, heading
//! titles, progress naming, first-cell table labels, popover role and
//! colour-picker sliders.

use zelo_core::{Node, SemanticRole};
use zelo_kit::PlannedNode;
use zelo_kit::{
    ButtonVariant, ColorPickerState, El, PopoverState, ScrollState, TextEdit, Theme, button_auto,
    card, color_picker, dialog, progress_labeled, scrollbar_interactive, table, text_input,
    textarea,
};

fn walk(plan: &PlannedNode, out: &mut Vec<Node>) {
    out.push(plan.node.clone());
    for child in &plan.children {
        walk(child, out);
    }
}

fn nodes(el: El) -> Vec<Node> {
    let mut out = Vec::new();
    walk(&el.into_plan(), &mut out);
    out
}

#[test]
fn button_auto_hover_and_focus_rings_differ_for_non_primary() {
    // Phase 3 (B2): hover is fill-only on every variant — the thick
    // strong border that used to read as focus/pressed is gone — and
    // focus is the single outer ring in every variant, primary included.
    let theme = Theme::dark();
    for variant in [
        ButtonVariant::Primary,
        ButtonVariant::Secondary,
        ButtonVariant::Ghost,
    ] {
        let plan = button_auto(&theme, "Save", variant, true).into_plan();
        let styles = plan
            .node
            .interaction_styles
            .as_deref()
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            styles.hover_border_color, None,
            "hover carries no border colour"
        );
        assert_eq!(
            styles.hover_border_width, None,
            "hover carries no border width"
        );
        assert_eq!(
            styles.active_border_color, None,
            "press carries no border colour"
        );
        assert_eq!(
            styles.focus_ring_color,
            Some(theme.focus_ring),
            "focus is the outer ring in focus_ring"
        );
        assert_eq!(styles.focus_ring_width, Some(theme.border_thick));
        assert_eq!(styles.focus_ring_gap, Some(theme.focus_gap));
    }
}

#[test]
fn scrollbar_is_not_a_tab_stop() {
    let theme = Theme::dark();
    let mut state = ScrollState::new(400.0);
    state.set_viewport_height(100.0);
    state.set_content_height(400.0);
    let el = scrollbar_interactive(&theme, 100.0, &state, Default::default(), "Scroll");
    let plan = el.into_plan();
    assert!(!plan.node.focusable, "scrollbar must not be a Tab stop");
}

#[test]
fn text_helpers_are_state_aware() {
    let theme = Theme::light();
    let edit = TextEdit::single_line().with_text("hi");
    let plan = text_input(&edit, &theme).into_plan();
    assert!(plan.node.focusable);
    let styles = plan
        .node
        .interaction_styles
        .as_deref()
        .cloned()
        .unwrap_or_default();
    assert_eq!(styles.focus_ring_width, Some(theme.border_thick));
    assert_eq!(styles.focus_ring_color, Some(theme.focus_ring));

    let area = TextEdit::multiline().with_text("body");
    let plan = textarea(&area, &theme).into_plan();
    assert!(plan.node.focusable);
    assert!(plan.node.interaction_styles.is_some());
}

#[test]
fn card_and_dialog_titles_are_headings() {
    let theme = Theme::dark();
    let card_nodes = nodes(card(&theme, "My Title", El::new().w(10.0).h(10.0)));
    let title = card_nodes
        .iter()
        .find(|n| n.label.as_deref() == Some("My Title"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(title.role, SemanticRole::Heading);

    let dialog_nodes = nodes(dialog(
        &theme,
        "Confirm?",
        El::new().w(10.0).h(10.0),
        El::new().w(10.0).h(10.0),
    ));
    let title = dialog_nodes
        .iter()
        .find(|n| n.text.as_deref() == Some("Confirm?"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(title.role, SemanticRole::Heading);
}

#[test]
fn progress_labeled_names_the_bar() {
    let theme = Theme::dark();
    let found = nodes(progress_labeled(&theme, "Uploading", 0.5, 120.0));
    let bar = found
        .iter()
        .find(|n| n.role == SemanticRole::ProgressBar)
        .cloned()
        .unwrap_or_default();
    assert_eq!(bar.label.as_deref(), Some("Uploading"));
    assert_eq!(bar.numeric.map(|n| n.value), Some(0.5));
}

#[test]
fn table_rows_are_labelled_from_the_first_cell() {
    let theme = Theme::dark();
    let columns = [zelo_kit::TableColumn::new("File", 120.0)];
    let rows = vec![
        vec!["alpha.rs".to_owned()],
        vec!["".to_owned()],
        vec!["gamma.rs".to_owned()],
    ];
    let mut state = Default::default();
    let found = nodes(table(&theme, &columns, &rows, &mut state, 120.0, |_| {
        Default::default()
    }));
    let labels: Vec<&str> = found
        .iter()
        .filter(|n| n.role == SemanticRole::TableRow)
        .filter_map(|n| n.label.as_deref())
        .collect();
    assert_eq!(labels, ["alpha.rs", "Table row 1", "gamma.rs"]);
}

#[test]
fn popover_uses_non_dialog_role_and_label_override() {
    let theme = Theme::dark();
    let mut state = PopoverState::new();
    state.toggle();
    let anchor = zelo_core::Rect::new(0.0, 0.0, 50.0, 20.0);
    let plan = zelo_kit::popover_with_label(
        &theme,
        anchor,
        &state,
        "Share options",
        El::new().w(80.0).h(40.0),
    )
    .into_plan();
    assert_eq!(plan.node.role, SemanticRole::Popover);
    assert_eq!(plan.node.label.as_deref(), Some("Share options"));
}

#[test]
fn color_picker_has_saturation_and_value_sliders() {
    let theme = Theme::dark();
    let state = ColorPickerState::new(zelo_core::Color::rgb(200, 30, 30));
    let found = nodes(color_picker(
        &theme,
        "Color",
        &state,
        160.0,
        Default::default(),
    ));
    let slider_labels: Vec<&str> = found
        .iter()
        .filter(|n| n.role == SemanticRole::Slider)
        .filter_map(|n| n.label.as_deref())
        .collect();
    assert_eq!(slider_labels, ["Hue", "Saturation", "Value"]);
    // The setters the sliders drive actually move the colour.
    let mut moved = state;
    assert!(moved.set_saturation(0.25) || moved.set_value(0.75));
    assert_ne!(moved.color(), state.color());
}

#[test]
fn field_helper_text_is_linked_as_description() {
    let theme = Theme::dark();
    let found = nodes(zelo_kit::field_with(
        &theme,
        "Email",
        false,
        TextEdit::single_line().view_auto(&theme, true),
        Some("We never share your address."),
        None,
    ));
    let control = found
        .iter()
        .find(|n| n.label.as_deref() == Some("Email") && n.role == SemanticRole::TextInput)
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        control.description.as_deref(),
        Some("We never share your address."),
        "helper text links as the control description, like error text"
    );
}

#[test]
fn virtual_list_mount_keys_rows_and_adds_trailing_spacer() -> Result<(), Box<dyn std::error::Error>>
{
    use zelo_core::Arena;
    use zelo_kit::VirtualList;

    let mut list = VirtualList::new(100, 20.0);
    list.set_viewport_height(100.0);
    list.scroll_to_offset(200.0);
    let mut arena = Arena::new();
    let root = El::col().mount(&mut arena)?;
    let mounted = list.mount_into(&mut arena, root, |index| {
        El::new()
            .label(format!("row {index}"))
            .p(3.0)
            .child(El::text(format!("{index}")))
    })?;
    assert_eq!(mounted, list.mounted_count());
    assert!(mounted > 0);
    // Container is a List; its rows container holds keyed ListItems plus
    // one trailing spacer.
    let container = arena
        .get(root)
        .and_then(|n| n.children.first().copied())
        .ok_or("container missing")?;
    assert_eq!(
        arena.get(container).map(|n| n.role),
        Some(SemanticRole::List)
    );
    let rows_container = arena
        .get(container)
        .and_then(|n| n.children.first().copied())
        .ok_or("rows container missing")?;
    let children = arena
        .get(rows_container)
        .map(|n| n.children.clone())
        .unwrap_or_default();
    assert_eq!(children.len(), mounted + 1, "rows plus trailing spacer");
    // Identity follows the data row: a second mount (different scroll
    // offset, fresh arena) assigns the same key to the same index.
    let keys_first: Vec<(String, Option<zelo_core::NodeKey>)> = children[..mounted]
        .iter()
        .map(|child| {
            let node = arena.get(*child).cloned().unwrap_or_default();
            (node.label.clone().unwrap_or_default(), node.key)
        })
        .collect();
    let mut again = VirtualList::new(100, 20.0);
    again.set_viewport_height(100.0);
    again.scroll_to_offset(220.0);
    let mut arena2 = Arena::new();
    let root2 = El::col().mount(&mut arena2)?;
    let _ = again.mount_into(&mut arena2, root2, |index| {
        El::new()
            .label(format!("row {index}"))
            .p(3.0)
            .child(El::text(format!("{index}")))
    })?;
    let container2 = arena2
        .get(root2)
        .and_then(|n| n.children.first().copied())
        .ok_or("container2 missing")?;
    let rows2 = arena2
        .get(container2)
        .and_then(|n| n.children.first().copied())
        .ok_or("rows2 missing")?;
    let children2 = arena2
        .get(rows2)
        .map(|n| n.children.clone())
        .unwrap_or_default();
    for child in &children2 {
        let node = arena2.get(*child).cloned().unwrap_or_default();
        if let Some(label) = &node.label
            && let Some((_, key)) = keys_first.iter().find(|(l, _)| l == label)
        {
            assert_eq!(
                node.key, *key,
                "key for {label} stable across scroll mounts"
            );
        }
    }
    // Distinct rows never share a key.
    let mut uniq = keys_first.clone();
    uniq.sort_by_key(|(_, key)| format!("{key:?}"));
    uniq.dedup();
    assert_eq!(
        uniq.len(),
        keys_first.len(),
        "row keys are unique per index"
    );
    Ok(())
}

#[test]
fn text_roles_resolve_and_override() {
    use zelo_core::{FontFamily, FontWeight};
    use zelo_kit::{TextRole, TextStyle};

    let theme = Theme::dark();
    let heading = theme.text_style(TextRole::Heading);
    assert_eq!(heading.font_size, theme.font_title);
    assert_eq!(heading.weight, FontWeight::SemiBold);
    let mono = theme.text_style(TextRole::Mono);
    assert_eq!(mono.family, FontFamily::Monospace);
    assert!(theme.text_style(TextRole::Display).font_size > heading.font_size);

    // Override wins over the derived default.
    let custom = TextStyle {
        family: FontFamily::Monospace,
        font_size: 19.0,
        weight: FontWeight::Bold,
        font_style: zelo_core::FontStyle::Italic,
        line_height: Some(1.6),
        letter_spacing: Some(0.5),
    };
    let themed = theme.with_text_role(TextRole::Body, custom);
    assert_eq!(themed.text_style(TextRole::Body), custom);
    assert_eq!(
        themed.text_style(TextRole::Label),
        theme.text_style(TextRole::Label)
    );

    // Applying a role sets the element's text style fields.
    let plan = El::text("roled")
        .text_role(TextRole::Heading, &themed)
        .into_plan();
    assert_eq!(plan.node.font_size, theme.font_title);
    assert_eq!(plan.node.font_weight, FontWeight::SemiBold);
    let body = El::text("b").text_role(TextRole::Body, &themed).into_plan();
    assert_eq!(body.node.font_size, 19.0);
    assert_eq!(body.node.line_height, Some(1.6));
}

#[test]
fn nan_inputs_never_reach_layout() {
    // opacity(NaN) reads as 0, progress(NaN) fills nothing, slider(NaN)
    // parks the thumb at the start — all finite (T37g).
    let el = El::new().opacity(f32::NAN).w(10.0).h(10.0);
    assert_eq!(el.into_plan().node.opacity, 0.0);

    let theme = Theme::dark();
    let found = nodes(zelo_kit::progress(&theme, f32::NAN, 120.0));
    for node in &found {
        if let Some(w) = node.layout.width {
            assert!(w.is_finite(), "progress width must be finite, got {w}");
        }
    }
    let bar = found
        .iter()
        .find(|n| n.role == SemanticRole::ProgressBar)
        .cloned()
        .unwrap_or_default();
    assert_eq!(bar.numeric.map(|n| n.value), Some(0.0));

    let slider_nodes = nodes(zelo_kit::slider(
        &theme,
        "Vol",
        f32::NAN,
        100.0,
        Default::default(),
    ));
    for node in &slider_nodes {
        if let Some(w) = node.layout.width {
            assert!(w.is_finite(), "slider width must be finite, got {w}");
        }
    }
}
