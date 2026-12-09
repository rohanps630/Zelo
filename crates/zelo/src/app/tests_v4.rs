//! Audit-v4 regression tests: scroll-into-view following and the
//! AccessKit one-reducer rule.

use super::*;
use crate::app::tests::access_click;
use zelo_core::{Modifiers, Point, Rect, Size};
use zelo_kit::{ButtonVariant, ScrollState, Theme, button, button_auto, col};

/// App whose view follows Tab focus with the public `Cx` scroll helper.
struct ScrollFocusApp {
    scroll: ScrollState,
}

impl App for ScrollFocusApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let _ = cx.scroll_focused_into_view(&mut self.scroll, Rect::new(0.0, 0.0, 400.0, 200.0));
        let rows = (0..10)
            .map(|index| button(format!("B{index}")).h(40.0))
            .collect::<Vec<_>>();
        // Like `scroll_view_stateful`: layout bounds are screen-space
        // (shifted by -offset), which is what the helper's maths expects.
        col().child(col().children(rows).scroll_offset(-self.scroll.offset()))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn tab(runtime: &mut Runtime<ScrollFocusApp>) {
    let _ = runtime.on_event(PlatformEvent::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
}

#[test]
fn scroll_focused_into_view_follows_tab_focus_both_ways() {
    let mut runtime = Runtime::new(
        ScrollFocusApp {
            scroll: ScrollState::new(400.0).with_viewport(200.0),
        },
        Size::new(400.0, 200.0),
    );
    runtime.frame(400, 200);
    assert_eq!(runtime.app().scroll.offset(), 0.0, "no focus, no scroll");

    // Focus the first (already visible) row: still no scroll.
    tab(&mut runtime);
    runtime.frame(400, 200);
    assert_eq!(runtime.app().scroll.offset(), 0.0);

    // Tab part-way down (row 7): a first scroll lands it at the fold.
    for _ in 0..7 {
        tab(&mut runtime);
    }
    runtime.frame(400, 200);
    let offset_before = runtime.app().scroll.offset();
    assert!(offset_before > 0.0, "row 7 required a downward scroll");

    // Tab to the last row: from a nonzero offset, the helper must convert
    // screen-space bounds back to content space (bounds + offset) — a sign
    // flip here leaves the offset untouched and fails this assertion.
    for _ in 0..2 {
        tab(&mut runtime);
    }
    let focused_bottom_screen = runtime
        .arena()
        .focused()
        .and_then(|id| runtime.arena().get(id))
        .map_or(0.0, |node| node.bounds.bottom());
    let focused_bottom = focused_bottom_screen + offset_before;
    assert!(
        focused_bottom > 200.0 + offset_before,
        "last row starts below the fold, content bottom at {focused_bottom}"
    );
    runtime.frame(400, 200);
    assert_eq!(
        runtime.app().scroll.offset(),
        focused_bottom - 200.0,
        "offset lands the focused row exactly at the viewport bottom"
    );

    // Tab wraps to the first row, above the fold: scrolls back to the top.
    tab(&mut runtime);
    runtime.frame(400, 200);
    assert_eq!(runtime.app().scroll.offset(), 0.0);
}

/// Counts both reducers so the one-reducer rule is observable per input path.
struct OneReducerPage {
    actions: u32,
    activations: u32,
}

const ONE_REDUCER_SAVE: ActionId = ActionId::new("test.one-reducer.save");

fn at_key(part: &str) -> NodeKey {
    NodeKey::path(&["at-page", part])
}

impl App for OneReducerPage {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("at-page").p(8.0).gap(8.0).children([
            button("Save").key("save").action(ONE_REDUCER_SAVE).h(30.0),
            button("Plain").key("plain").h(30.0),
        ])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::Activate { .. } => {
                self.activations = self.activations.saturating_add(1);
                Update::Rebuild
            }
            _ => Update::None,
        }
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == ONE_REDUCER_SAVE {
            self.actions = self.actions.saturating_add(1);
            return Update::Rebuild;
        }
        Update::None
    }
}

/// The AccessKit route obeys the same one-reducer rule as pointer/keyboard:
/// `.action(..)` nodes reach `on_action` only, plain nodes `Activate` only.
#[test]
fn accesskit_activation_never_double_dispatches() {
    let mut runtime = Runtime::new(
        OneReducerPage {
            actions: 0,
            activations: 0,
        },
        Size::new(200.0, 120.0),
    );
    runtime.frame(200, 120);
    assert!(access_click(&mut runtime, at_key("save")));
    assert_eq!(runtime.app().actions, 1);
    assert_eq!(runtime.app().activations, 0);
    assert!(access_click(&mut runtime, at_key("plain")));
    assert_eq!(runtime.app().actions, 1);
    assert_eq!(runtime.app().activations, 1);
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

const PRIMARY_PROBE_ACTION: ActionId = ActionId::new("test.primary-probe");

/// Binds the primary chord in `init`, as real apps do; the firing
/// assertion below only holds if the runtime's keymap primary (set from
/// the platform probe before init) matches the chord the test sends.
struct PrimaryProbe {
    fired: u32,
}

impl App for PrimaryProbe {
    fn init(&mut self, cx: &mut Cx<'_>) {
        use zelo_core::{Key, KeyChord};
        cx.keymap.bind(
            None,
            KeyChord::primary(Key::Character('k')),
            PRIMARY_PROBE_ACTION,
        );
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().child(button("Probe"))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action == PRIMARY_PROBE_ACTION {
            self.fired += 1;
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn init_primary_bindings_fire_on_the_resolved_primary_chord() {
    use zelo_core::{Key, Modifiers};
    use zelo_platform::{PlatformEvent, primary_modifier};
    let mut runtime = Runtime::new(PrimaryProbe { fired: 0 }, Size::new(200.0, 120.0));
    let _ = runtime.on_event(PlatformEvent::KeyDown {
        key: Key::Character('k'),
        modifiers: primary_modifier(),
        repeat: false,
    });
    assert_eq!(runtime.app().fired, 1, "primary-bound action fires");

    // The opposite modifier must not fire it.
    let _ = runtime.on_event(PlatformEvent::KeyDown {
        key: Key::Character('k'),
        modifiers: if primary_modifier().meta {
            Modifiers::CTRL
        } else {
            Modifiers::META
        },
        repeat: false,
    });
    assert_eq!(runtime.app().fired, 1, "non-primary chord stays inert");
}

/// A focus-following view (reads the focus channel via
/// `scroll_focused_into_view`) with only declarative controls: hover
/// must stay paint-only, Tab must rebuild so the follower can scroll.
/// This pins the channel split in `Cx` without the whole catalog.
struct FocusFollowerPara {
    scroll: ScrollState,
    views: u32,
}

impl App for FocusFollowerPara {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        self.views += 1;
        let _ = cx.scroll_focused_into_view(&mut self.scroll, Rect::new(0.0, 0.0, 400.0, 200.0));
        let theme = Theme::dark();
        col()
            .p(8.0)
            .gap(8.0)
            .children([
                button_auto(&theme, "Para", ButtonVariant::Secondary, true),
                button_auto(&theme, "Other", ButtonVariant::Secondary, true),
            ])
            .scroll_offset(-self.scroll.offset())
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

fn para_center(runtime: &Runtime<FocusFollowerPara>, label: &str) -> Point {
    let found = runtime
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))
        .map(|(_, node)| {
            Point::new(
                node.bounds.x + node.bounds.width * 0.5,
                node.bounds.y + node.bounds.height * 0.5,
            )
        });
    assert!(found.is_some(), "{label} mounted");
    found.unwrap_or_default()
}

#[test]
fn focus_following_views_rebuild_on_tab_but_not_on_hover() {
    let mut runtime = Runtime::new(
        FocusFollowerPara {
            scroll: ScrollState::new(400.0).with_viewport(200.0),
            views: 0,
        },
        Size::new(400.0, 200.0),
    );
    runtime.frame(400, 200);
    runtime.clear_dirty();
    runtime.frame(400, 200);
    let settled = runtime.app().views;

    // Hover the declarative button: paint-only, no rebuild — even though
    // the view registered a focus-channel read.
    let center = para_center(&runtime, "Para");
    assert!(
        !runtime.send(AppEvent::PointerMoved(center)),
        "hover takes the paint-only fast path"
    );
    runtime.frame(400, 200);
    assert_eq!(runtime.app().views, settled, "hover does not rebuild");

    // Tab moves focus: the focus follower must re-run, so this rebuilds.
    let _ = runtime.on_event(PlatformEvent::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
    runtime.frame(400, 200);
    assert!(
        runtime.app().views > settled,
        "focus change rebuilds so the follower can scroll"
    );
}
