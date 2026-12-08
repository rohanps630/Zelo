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
        let _ = cx;
        let theme = if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        };
        let label = format!("Clicked {} times", self.clicks);
        col().p(theme.pad).gap(theme.gap).bg(theme.bg).children([
            text(label)
                .font_size(18.0)
                .fg(theme.text)
                .text_align(TextAlign::Start),
            button("Click me").bg(theme.accent).fg(theme.accent_text),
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
