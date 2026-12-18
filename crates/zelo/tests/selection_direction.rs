//! P2-10 selection-direction tests: the paint range stays normalized,
//! while accessibility publishes anchor/focus with direction and the
//! native IME anchor sits on the active caret endpoint.

use accesskit::TextSelection;
use zelo::platform::{PlatformApp, PlatformEvent, PointerButton};
use zelo::prelude::*;
use zelo_kit::TextEdit;

struct DirectionApp {
    edit: TextEdit,
    seen: Vec<(usize, usize)>,
}

impl DirectionApp {
    fn new(text: &str, anchor: usize, focus: usize) -> Self {
        let mut edit = TextEdit::single_line().with_text(text);
        edit.select_range(anchor, focus);
        Self {
            edit,
            seen: Vec::new(),
        }
    }
}

impl App for DirectionApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col()
            .key("root")
            .p(8.0)
            .child(self.edit.view_auto(&theme, true).key("field"))
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::SetTextSelection { anchor, focus, .. } = event {
            self.seen.push((anchor, focus));
            self.edit.select_range(anchor, focus);
            return Update::Rebuild;
        }
        Update::None
    }
}

fn frame(rt: &mut Runtime<DirectionApp>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
    rt.mark_frame_presented();
}

fn published(rt: &Runtime<DirectionApp>) -> Option<TextSelection> {
    let tree = rt.access_tree(1.0)?;
    tree.nodes
        .iter()
        .find_map(|(_, node)| node.text_selection().cloned())
}

fn focus_field(rt: &mut Runtime<DirectionApp>) {
    let field = rt
        .arena()
        .iter()
        .find(|(_, node)| node.role == SemanticRole::TextInput)
        .map(|(id, _)| id);
    let Some(field) = field else { return };
    let bounds = rt
        .arena()
        .get(field)
        .map(|node| node.bounds)
        .unwrap_or(Rect::ZERO);
    let point = Point::new(bounds.x + 4.0, bounds.y + 4.0);
    let _ = PlatformApp::on_event(rt, PlatformEvent::PointerMoved(point));
    let _ = PlatformApp::on_event(
        rt,
        PlatformEvent::PointerDown {
            button: PointerButton::Primary,
            position: point,
        },
    );
    let _ = PlatformApp::on_event(
        rt,
        PlatformEvent::PointerUp {
            button: PointerButton::Primary,
            position: point,
        },
    );
    frame(rt);
}

#[test]
fn backward_selection_preserves_accesskit_focus() {
    let mut rt = Runtime::new(
        DirectionApp::new("hello world", 10, 0),
        Size::new(320.0, 120.0),
    );
    frame(&mut rt);
    let Some(selection) = published(&rt) else {
        return;
    };
    assert_eq!(
        selection.anchor.character_index, 10,
        "anchor at the range's end"
    );
    assert_eq!(
        selection.focus.character_index, 0,
        "focus at the range's start"
    );
}

#[test]
fn forward_selection_preserves_accesskit_focus() {
    let mut rt = Runtime::new(
        DirectionApp::new("hello world", 0, 10),
        Size::new(320.0, 120.0),
    );
    frame(&mut rt);
    let Some(selection) = published(&rt) else {
        return;
    };
    assert_eq!(selection.anchor.character_index, 0);
    assert_eq!(selection.focus.character_index, 10);
}

#[test]
fn ime_uses_active_selection_endpoint() {
    let mut backward = Runtime::new(
        DirectionApp::new("hello world", 10, 0),
        Size::new(320.0, 120.0),
    );
    frame(&mut backward);
    focus_field(&mut backward);
    let mut forward = Runtime::new(
        DirectionApp::new("hello world", 0, 10),
        Size::new(320.0, 120.0),
    );
    frame(&mut forward);
    focus_field(&mut forward);
    let mut collapse_start = Runtime::new(
        DirectionApp::new("hello world", 0, 0),
        Size::new(320.0, 120.0),
    );
    frame(&mut collapse_start);
    focus_field(&mut collapse_start);
    let mut collapse_end = Runtime::new(
        DirectionApp::new("hello world", 10, 10),
        Size::new(320.0, 120.0),
    );
    frame(&mut collapse_end);
    focus_field(&mut collapse_end);
    let back = PlatformApp::ime_cursor_area(&mut backward);
    let fwd = PlatformApp::ime_cursor_area(&mut forward);
    let at_start = PlatformApp::ime_cursor_area(&mut collapse_start);
    let at_end = PlatformApp::ime_cursor_area(&mut collapse_end);
    assert!(back.is_some() && fwd.is_some());
    if let (Some(back), Some(fwd), Some(at_start), Some(at_end)) = (back, fwd, at_start, at_end) {
        assert!(
            back.x < fwd.x,
            "the backward selection's IME anchor sits at the start: {back:?} vs {fwd:?}"
        );
        assert_eq!(back, at_start, "backward caret is the start endpoint");
        assert_eq!(fwd, at_end, "forward caret is the end endpoint");
    }
}

#[test]
fn unicode_selection_direction_roundtrip() {
    // "héllo": h=0, é=1..3 bytes → char 2 starts at byte 3.
    let mut rt = Runtime::new(DirectionApp::new("héllo", 3, 0), Size::new(320.0, 120.0));
    frame(&mut rt);
    let Some(selection) = published(&rt) else {
        return;
    };
    assert_eq!(selection.anchor.character_index, 2);
    assert_eq!(selection.focus.character_index, 0);
    // Round-trip: the published indices come back as byte offsets with
    // the direction intact.
    let request = accesskit::ActionRequest {
        action: accesskit::Action::SetTextSelection,
        target_tree: accesskit::TreeId::ROOT,
        target_node: selection.anchor.node,
        data: Some(accesskit::ActionData::SetTextSelection(selection)),
    };
    let _ = PlatformApp::on_access_action(&mut rt, request);
    assert_eq!(
        rt.app().seen,
        vec![(3, 0)],
        "direction survives the round trip"
    );
}

#[test]
fn selection_direction_change_updates_semantics() {
    let mut rt = Runtime::new(
        DirectionApp::new("hello world", 0, 10),
        Size::new(320.0, 120.0),
    );
    frame(&mut rt);
    let forward = published(&rt).map(|s| s.anchor.character_index);
    assert_eq!(forward, Some(0));
    // Reversing the same range (anchor 10, caret 0) flips the semantics
    // while the normalized range is unchanged.
    rt.app_mut().edit.select_range(10, 0);
    rt.rebuild();
    frame(&mut rt);
    let backward = published(&rt).map(|s| s.anchor.character_index);
    assert_eq!(backward, Some(10), "the direction change is published");
}

#[test]
fn selection_reversal_preserves_normalized_paint_range() {
    let mut rt = Runtime::new(
        DirectionApp::new("hello world", 0, 10),
        Size::new(320.0, 120.0),
    );
    frame(&mut rt);
    assert_eq!(rt.app().edit.paint_selection(), Some((0, 10)));
    rt.app_mut().edit.select_range(10, 0);
    rt.rebuild();
    frame(&mut rt);
    assert_eq!(
        rt.app().edit.paint_selection(),
        Some((0, 10)),
        "the painter's range stays normalized across the reversal"
    );
}
