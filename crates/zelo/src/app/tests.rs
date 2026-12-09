//! Runtime tests: idle frames, rebuilds, springs, AccessKit, and titles.

use super::*;
use zelo_core::{
    DirtyFlags, FramePhase, Key, MotionRegistry, Node, Point, SpringConfig, TextAlign,
};
use zelo_kit::{Theme, button, col, row, text};
use zelo_platform::{PlatformApp, PlatformEvent, PointerButton};

/// Minimal counter app exercising the public runtime surface.
struct Counter {
    clicks: u32,
    dark: bool,
}

impl App for Counter {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        };
        // The control paints itself from the runtime-owned interaction state.
        let state = cx.state_of("Click me");
        let fill = if state.is_pressed() {
            theme.accent_active
        } else if state.is_hovered() {
            theme.accent_hover
        } else {
            theme.accent
        };
        let label = format!("Clicked {} times", self.clicks);
        col()
            .p(theme.space_lg)
            .gap(theme.space_md)
            .bg(theme.bg)
            .children([
                text(label)
                    .font_size(18.0)
                    .fg(theme.text)
                    .text_align(TextAlign::Start),
                button("Click me").bg(fill).fg(theme.accent_text),
            ])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        let _ = cx;
        match event {
            AppEvent::PointerDown { .. } => {
                self.clicks = self.clicks.saturating_add(1);
                Update::Rebuild
            }
            _ => Update::None,
        }
    }

    fn title(&self) -> Option<String> {
        Some(format!("Zelo — {} clicks", self.clicks))
    }
}

fn runtime() -> Runtime<Counter> {
    Runtime::new(
        Counter {
            clicks: 0,
            dark: true,
        },
        Size::new(420.0, 260.0),
    )
}

#[test]
fn idle_frames_repaint_nothing_and_skip_layout() {
    let mut runtime = runtime();
    runtime.frame(840, 520);
    assert!(!runtime.last_dirty().is_empty(), "first frame paints");
    assert_eq!(runtime.arena().phase(), FramePhase::InputMutation);

    let nodes = runtime.arena().len();
    let layout_epoch = runtime.arena().layout_epoch();
    runtime.frame(840, 520);

    assert!(
        runtime.last_dirty().is_empty(),
        "idle frame repaints nothing"
    );
    assert_eq!(runtime.arena().layout_epoch(), layout_epoch);
    assert_eq!(runtime.arena().len(), nodes);
    assert!(!runtime.wants_animation());
}

#[test]
fn clicking_rebuilds_the_tree_and_keeps_motion_identity() {
    let mut runtime = runtime();
    runtime.frame(840, 520);

    let before = runtime.arena().len();
    let update = runtime.on_event(PlatformEvent::PointerDown {
        button: PointerButton::Primary,
        position: Point::new(24.0, 24.0),
    });
    assert!(update);

    runtime.frame(840, 520);
    assert_eq!(runtime.arena().len(), before);
    assert!(runtime.app().clicks == 1);
    // The click frame itself repaints (press state changed), and the next
    // settled frame dirties nothing — the two halves of the idle invariant.
    assert!(!runtime.last_dirty().is_empty(), "click frame repaints");
    runtime.frame(840, 520);
    assert!(
        runtime.last_dirty().is_empty(),
        "settled frame dirties nothing"
    );
}

#[test]
fn springs_advance_with_transform_only_dirty_flags() -> Result<(), zelo_core::PhaseError> {
    let mut arena = Arena::new();
    let node = arena.insert(Node::default())?;
    arena.clear_all_dirty()?;
    let epoch = arena.layout_epoch();

    let mut motion = MotionRegistry::new();
    motion.set_target(node, 0, 0.0, 120.0, SpringConfig::SNAPPY);
    assert!(motion.tick(&mut arena, 1.0 / 120.0)?);

    let flags = arena.get(node).map(|n| n.dirty).unwrap_or_default();
    assert!(flags.contains(DirtyFlags::TRANSFORM));
    assert!(!flags.contains(DirtyFlags::LAYOUT));
    assert_eq!(arena.layout_epoch(), epoch, "springs never trigger layout");
    Ok(())
}

#[test]
fn access_tree_follows_the_retained_arena() {
    let mut runtime = runtime();
    runtime.frame(840, 520);
    let update = runtime.access_tree(2.0);
    assert!(update.is_some());
    let root = runtime.root();
    assert!(root.is_some());
}

#[test]
fn title_updates_only_when_it_changes() {
    let mut runtime = runtime();
    assert_eq!(
        runtime.take_title_update(),
        Some("Zelo — 0 clicks".to_owned())
    );
    assert_eq!(runtime.take_title_update(), None);
}

/// Center of the first visible node carrying `label`, in logical pixels.
fn label_center(runtime: &Runtime<Counter>, label: &str) -> Option<Point> {
    let (_, node) = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))?;
    Some(Point::new(
        node.bounds.x + node.bounds.width * 0.5,
        node.bounds.y + node.bounds.height * 0.5,
    ))
}

/// One state-reading control beside one declarative (`hover_bg`) control:
/// the fast path is per control, so hovering the declarative one repaints
/// without a rebuild even though the view read the other's state.
struct MixedReads {
    views: u32,
}

impl App for MixedReads {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        self.views += 1;
        let theme = Theme::dark();
        let styled_fill = if cx.state_of("Styled").is_hovered() {
            theme.accent_hover
        } else {
            theme.accent
        };
        col()
            .p(theme.space_lg)
            .gap(theme.space_md)
            .bg(theme.bg)
            .children([
                button("Auto").hover_bg(theme.accent_hover),
                button("Styled").bg(styled_fill),
            ])
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn hover_fast_path_is_per_control_not_per_view() -> Result<(), zelo_core::PhaseError> {
    let mut runtime = Runtime::new(MixedReads { views: 0 }, Size::new(420.0, 260.0));
    runtime.frame(840, 520);
    runtime.clear_dirty();
    runtime.frame(840, 520);
    let auto =
        label_center_of(&runtime, "Auto").ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
    let styled =
        label_center_of(&runtime, "Styled").ok_or(zelo_core::PhaseError::MutationDuringPaint)?;
    let settled = runtime.app().views;

    // Hovering the declarative control: repaint only, no rebuild.
    assert!(
        !runtime.send(AppEvent::PointerMoved(auto)),
        "hovering an unread control takes the paint-only fast path"
    );
    runtime.frame(840, 520);
    assert_eq!(
        runtime.app().views,
        settled,
        "no view rebuild on auto hover"
    );
    assert!(!runtime.last_dirty().is_empty(), "the hover fill paints");

    // Hovering the state-reading control still rebuilds (its fill is
    // computed in view from the read it registered).
    runtime.clear_dirty();
    assert!(runtime.send(AppEvent::PointerMoved(styled)));
    runtime.frame(840, 520);
    assert_eq!(runtime.app().views, settled + 1, "styled hover rebuilds");
    assert!(
        !runtime.last_dirty().is_empty(),
        "the styled hover fill paints"
    );

    // Leaving the styled control rebuilds again (its fill must revert);
    // leaving the auto control afterwards does not.
    assert!(runtime.send(AppEvent::PointerMoved(auto)));
    runtime.frame(840, 520);
    assert_eq!(runtime.app().views, settled + 2);
    assert!(!runtime.send(AppEvent::PointerMoved(Point::new(4.0, 4.0))));
    runtime.frame(840, 520);
    assert_eq!(
        runtime.app().views,
        settled + 2,
        "auto unhover is paint-only"
    );
    Ok(())
}

/// Center of the first visible node carrying `label`, for `MixedReads`.
fn label_center_of(runtime: &Runtime<MixedReads>, label: &str) -> Option<Point> {
    let (_, node) = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))?;
    Some(Point::new(
        node.bounds.x + node.bounds.width * 0.5,
        node.bounds.y + node.bounds.height * 0.5,
    ))
}

#[test]
fn hover_press_and_focus_are_tracked_by_the_runtime() -> Result<(), zelo_core::PhaseError> {
    let mut runtime = runtime();
    runtime.frame(840, 520);
    runtime.clear_dirty();
    runtime.frame(840, 520);
    assert!(runtime.last_dirty().is_empty());
    let button =
        label_center(&runtime, "Click me").ok_or(zelo_core::PhaseError::MutationDuringPaint)?;

    // Hovering the control rebuilds once, and only because the target changed.
    assert!(runtime.send(AppEvent::PointerMoved(button)));
    assert_eq!(runtime.hovered_label(), Some("Click me"));
    runtime.frame(840, 520);
    assert!(!runtime.last_dirty().is_empty(), "the hover paint lands");
    runtime.clear_dirty();
    runtime.frame(840, 520);
    assert!(
        runtime.last_dirty().is_empty(),
        "a settled hover repaints nothing"
    );
    assert!(
        runtime
            .arena()
            .iter()
            .all(|(_, node)| node.dirty.is_empty())
    );

    // Moving inside the very same control rebuilds nothing at all.
    let nudged = Point::new(button.x + 1.0, button.y);
    assert!(!runtime.send(AppEvent::PointerMoved(nudged)));
    runtime.frame(840, 520);
    assert!(
        runtime.last_dirty().is_empty(),
        "the same hovered control repaints nothing"
    );

    // Pressing captures the pressed label; releasing clears it again.
    let press = AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: button,
    };
    assert!(runtime.send(press));
    assert_eq!(runtime.pressed_label(), Some("Click me"));
    runtime.frame(840, 520);
    assert!(!runtime.last_dirty().is_empty(), "the pressed fill paints");
    assert!(runtime.send(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: button,
    }));
    assert_eq!(runtime.pressed_label(), None);
    runtime.frame(840, 520);

    // Losing window focus clears both hover and press, and rebuilds once.
    assert!(runtime.send(AppEvent::PointerMoved(Point::new(4.0, 4.0))));
    assert_eq!(runtime.hovered_label(), None);
    assert!(runtime.send(AppEvent::PointerMoved(button)));
    assert!(runtime.send(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: button,
    }));
    assert!(runtime.send(AppEvent::FocusChanged(false)));
    assert_eq!(runtime.hovered_label(), None);
    assert_eq!(runtime.pressed_label(), None);
    assert!(
        !runtime.send(AppEvent::FocusChanged(false)),
        "a second focus loss changes nothing"
    );
    runtime.frame(840, 520);
    runtime.clear_dirty();
    runtime.frame(840, 520);
    assert!(
        runtime.last_dirty().is_empty(),
        "the frame returns to zero dirty rects at idle"
    );
    Ok(())
}

/// App that focuses the "Second" control, then rebuilds.
struct Focuser;

impl App for Focuser {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().p(12.0).children([button("First"), button("Second")])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if event != AppEvent::Text("focus".to_owned()) {
            return Update::None;
        }
        let Some(bounds) = cx.bounds_of("Second") else {
            return Update::None;
        };
        let centre = Point::new(
            bounds.x + bounds.width * 0.5,
            bounds.y + bounds.height * 0.5,
        );
        if let Some((_, node)) = cx.hit_label(centre) {
            cx.focus_node(Some(node));
        }
        Update::Rebuild
    }
}

/// Focus must follow the same labelled control across a full rebuild.
///
/// Without the restore step, every state update drops the caret and a screen
/// reader loses its place, so typing into a field stops working on the first
/// keystroke that rebuilds the view.
#[test]
fn focus_survives_a_rebuild() {
    let mut runtime = Runtime::new(Focuser, Size::new(320.0, 200.0));
    runtime.frame(320, 200);
    assert_eq!(runtime.focused_label(), None);

    runtime.send(AppEvent::Text("focus".to_owned()));
    runtime.frame(320, 200);
    let focused = runtime.arena().focused();
    assert!(focused.is_some(), "the control took focus");
    assert_eq!(runtime.focused_label().as_deref(), Some("Second"));

    // Every later rebuild remounts the tree and must put focus back.
    for _ in 0..3 {
        runtime.send(AppEvent::Text("focus".to_owned()));
        runtime.frame(320, 200);
        assert_eq!(
            runtime.focused_label().as_deref(),
            Some("Second"),
            "focus follows the labelled control across a rebuild"
        );
    }
}

/// Center of the visible node carrying `key`, in logical pixels.
fn node_center(arena: &Arena, key: NodeKey) -> Option<Point> {
    let (_, node) = arena
        .iter()
        .find(|(_, node)| node.visible && node.key == Some(key))?;
    Some(Point::new(
        node.bounds.x + node.bounds.width * 0.5,
        node.bounds.y + node.bounds.height * 0.5,
    ))
}

/// Painted fill of the visible node carrying `key`.
fn bg_of(arena: &Arena, key: NodeKey) -> Option<Color> {
    arena
        .iter()
        .find(|(_, node)| node.key == Some(key))
        .and_then(|(_, node)| node.bg_color)
}

/// Two sibling steppers whose `"+"` and `"-"` labels are identical.
struct Steppers {
    values: [u32; 2],
}

/// Stable key of one part of a stepper, addressed as the view declares it.
fn stepper_key(index: usize, part: &str) -> NodeKey {
    let row = if index == 0 { "width" } else { "height" };
    NodeKey::path(&["steppers", row, part])
}

/// One stepper row: `"-"`, the value, and `"+"`, both buttons labelled the same.
fn stepper_row(cx: &Cx<'_>, row_key: &str, value: u32, index: usize) -> El {
    let hovered = cx.is_hovered(stepper_key(index, "plus"));
    row().key(row_key).gap(4.0).children([
        button("-").key("minus").w(26.0).h(26.0),
        text(format!("{value}")).w(26.0),
        button("+").key("plus").w(26.0).h(26.0).bg(if hovered {
            Color::rgb(120, 120, 120)
        } else {
            Color::rgb(40, 40, 40)
        }),
    ])
}

impl App for Steppers {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        col().key("steppers").p(8.0).gap(8.0).children([
            stepper_row(cx, "width", self.values[0], 0),
            stepper_row(cx, "height", self.values[1], 1),
        ])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::PointerDown { position, .. } => {
                if let Some((_, node)) = cx.hit_key(position) {
                    cx.focus_node(Some(node));
                }
                Update::None
            }
            AppEvent::Activate { key, .. } => {
                for (index, value) in self.values.iter_mut().enumerate() {
                    if key == stepper_key(index, "plus") {
                        *value = value.saturating_add(1);
                        return Update::Rebuild;
                    }
                    if key == stepper_key(index, "minus") {
                        *value = value.saturating_sub(1);
                        return Update::Rebuild;
                    }
                }
                Update::None
            }
            _ => Update::None,
        }
    }
}

/// Hovering, focusing, and clicking one stepper never reaches its sibling.
///
/// Both `"+"` buttons are labelled `"+"` and both `"-"` buttons `"-"`, so only
/// their parent-scoped keys keep the two steppers apart.
#[test]
fn identical_labels_under_distinct_parents_keep_separate_state() {
    let mut runtime = Runtime::new(Steppers { values: [0, 0] }, Size::new(240.0, 120.0));
    runtime.frame(240, 120);
    let plus = [stepper_key(0, "plus"), stepper_key(1, "plus")];
    let first = node_center(runtime.arena(), plus[0]);
    let second = node_center(runtime.arena(), plus[1]);
    assert!(
        first.is_some() && second.is_some(),
        "both steppers are mounted"
    );
    let (Some(first), Some(second)) = (first, second) else {
        return;
    };
    assert_ne!(first, second);

    // Hovering one tints only that stepper's `"+"`.
    assert!(runtime.send(AppEvent::PointerMoved(first)));
    assert_eq!(runtime.hovered_key(), Some(plus[0]));
    runtime.frame(240, 120);
    assert_ne!(
        bg_of(runtime.arena(), plus[0]),
        bg_of(runtime.arena(), plus[1])
    );

    // Pressing it focuses only it, and clicking it only increments its value.
    assert!(runtime.send(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: first,
    }));
    assert_eq!(runtime.pressed_key(), Some(plus[0]));
    assert_eq!(runtime.focused_key(), Some(plus[0]));
    assert!(runtime.send(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: first,
    }));
    runtime.frame(240, 120);
    assert_eq!(
        runtime.app().values,
        [1, 0],
        "only the clicked stepper moves"
    );

    // Space on the focused control activates that one, and only that one.
    assert!(runtime.handle_key(KeyChord::new(Key::Space), true));
    runtime.frame(240, 120);
    assert_eq!(runtime.app().values, [2, 0]);
    assert_eq!(runtime.focused_key(), Some(plus[0]));
}

/// A page with one enabled action and one disabled control.
struct DisabledPage {
    activations: u32,
}

/// Stable key of one part of the disabled page, addressed as the view declares it.
fn page_key(part: &str) -> NodeKey {
    NodeKey::path(&["page", part])
}

impl App for DisabledPage {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let hovered = cx.is_hovered(page_key("action"));
        col().key("page").p(8.0).gap(8.0).children([
            button("Action").key("action").h(30.0).bg(if hovered {
                Color::rgb(0, 120, 0)
            } else {
                Color::rgb(0, 40, 0)
            }),
            button("Blocked").key("blocked").h(30.0).disabled(true),
        ])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::Activate { .. } => {
                self.activations = self.activations.saturating_add(1);
                Update::Rebuild
            }
            AppEvent::PointerDown { position, .. } => {
                let Some((_, node)) = cx.hit_key(position) else {
                    return Update::None;
                };
                cx.focus_node(Some(node));
                Update::None
            }
            _ => Update::None,
        }
    }
}

/// An AccessKit click request aimed at the node carrying `key`.
fn access_click<A: App>(runtime: &mut Runtime<A>, key: NodeKey) -> bool {
    let Some(id) = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.key == Some(key))
        .map(|(id, _)| id)
    else {
        return false;
    };
    runtime.on_access_action(accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: accesskit::NodeId(id.raw()),
        data: None,
    })
}

/// A disabled control never hovers, focuses, or activates from any input source.
#[test]
fn disabled_controls_never_hover_focus_or_activate() {
    let mut runtime = Runtime::new(DisabledPage { activations: 0 }, Size::new(200.0, 120.0));
    runtime.frame(200, 120);
    let blocked = node_center(runtime.arena(), page_key("blocked"));
    let action = node_center(runtime.arena(), page_key("action"));
    assert!(
        blocked.is_some() && action.is_some(),
        "both controls are mounted"
    );
    let (Some(blocked), Some(action)) = (blocked, action) else {
        return;
    };

    // Hover and press pass straight through the disabled control.
    runtime.send(AppEvent::PointerMoved(blocked));
    assert_eq!(runtime.hovered_key(), None);
    runtime.send(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: blocked,
    });
    assert_eq!(runtime.pressed_key(), None);
    assert_eq!(runtime.focused_key(), None);
    runtime.send(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: blocked,
    });
    runtime.frame(200, 120);
    assert_eq!(runtime.app().activations, 0);

    // The enabled control still hovers, so the page itself is unaffected.
    runtime.send(AppEvent::PointerMoved(action));
    assert_eq!(runtime.hovered_key(), Some(page_key("action")));

    // Tab never stops on the disabled control, and Enter cannot reach it.
    assert!(runtime.handle_key(KeyChord::new(Key::Tab), true));
    runtime.frame(200, 120);
    assert_eq!(runtime.focused_key(), Some(page_key("action")));
    assert!(runtime.handle_key(KeyChord::new(Key::Tab), true));
    runtime.frame(200, 120);
    assert_eq!(
        runtime.focused_key(),
        Some(page_key("action")),
        "the disabled control is not a Tab stop"
    );

    // Assistive technology is ignored, while the enabled control responds.
    assert!(!access_click(&mut runtime, page_key("blocked")));
    assert_eq!(runtime.app().activations, 0);
    assert!(access_click(&mut runtime, page_key("action")));
    assert_eq!(runtime.app().activations, 1);

    // Enter on the focused, enabled control activates it too.
    assert!(runtime.handle_key(KeyChord::new(Key::Enter), true));
    assert_eq!(runtime.app().activations, 2);
}

#[path = "tests_v4.rs"]
mod v4;
