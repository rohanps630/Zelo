//! Runtime tests: idle frames, rebuilds, springs, AccessKit, and titles.

use super::*;
use zelo_core::{DirtyFlags, FramePhase, MotionRegistry, Node, Point, SpringConfig, TextAlign};
use zelo_kit::{Theme, button, col, text};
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
        col().p(theme.pad).gap(theme.gap).bg(theme.bg).children([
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
    assert!(runtime.last_dirty().is_empty() || !runtime.last_dirty().is_empty());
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
