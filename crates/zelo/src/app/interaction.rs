//! Runtime-owned pointer interaction: hover, press, click counting, and cursor shapes.
//!
//! Targets are tracked by [`NodeKey`] *and* by label, so two sibling steppers
//! whose buttons both read `"+"` never share hover, press, or click state. A
//! disabled control resolves to no target at all: [`hit_interactive_key`] passes
//! through it, so it never takes hover, press, or a pointer activation.

use std::time::Duration;

use zelo_core::{
    Arena, NodeId, NodeKey, Point, PointerButton, SemanticRole, hit_interactive_key, hit_test,
    set_focus,
};
use zelo_platform::CursorIcon;

use zelo_core::{ActionId, DirtyFlags};
use zelo_cpu::RenderBackend;

use super::{App, AppEvent, Cx, Runtime, Update};

/// Presses inside this distance of the previous one count as repeated clicks.
pub(super) const CLICK_SLOP: f32 = 4.0;
/// Maximum time between consecutive presses to count as a double/triple click.
pub(super) const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(450);

/// One interactive control resolved under the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub node: NodeId,
    pub key: NodeKey,
    pub label: Option<String>,
}

impl Target {
    /// Resolves the control under `point`, if one is enabled there.
    fn at(arena: &Arena, point: Point) -> Option<Self> {
        let (key, node) = hit_interactive_key(arena, point)?;
        let label = arena.get(node).and_then(|node| node.label.clone());
        Some(Self { node, key, label })
    }

    /// Identity that survives a rebuild: the handle may change while the key,
    /// which is what the hover and press state really follow, stays.
    fn identity(&self) -> (NodeKey, Option<&str>) {
        (self.key, self.label.as_deref())
    }
}

/// True when both snapshots name the same control.
fn same_control(left: Option<&Target>, right: Option<&Target>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => left.identity() == right.identity(),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// Runtime-owned hover, press, and click state, keyed by [`NodeKey`].
#[derive(Debug, Default)]
pub(super) struct Interaction {
    hovered: Option<Target>,
    pressed: Option<Target>,
    /// Button that set `pressed`; only Primary ever does (T7).
    pressed_button: Option<PointerButton>,
    clicks: u32,
    /// Last primary press on the runtime's deterministic clock (T8).
    last_press: Option<(Point, Duration, u32)>,
}

impl Interaction {
    pub(super) fn hovered(&self) -> Option<&Target> {
        self.hovered.as_ref()
    }

    pub(super) fn pressed(&self) -> Option<&Target> {
        self.pressed.as_ref()
    }

    pub(super) fn hovered_label(&self) -> Option<&str> {
        self.hovered
            .as_ref()
            .and_then(|target| target.label.as_deref())
    }

    pub(super) fn pressed_label(&self) -> Option<&str> {
        self.pressed
            .as_ref()
            .and_then(|target| target.label.as_deref())
    }

    pub(super) fn clicks(&self) -> u32 {
        self.clicks
    }

    /// Folds `event` in, returning `true` when the hover or press target changed.
    ///
    /// Moving *inside* the same control changes nothing, so a settled hover
    /// repaints nothing instead of rebuilding on every pixel of pointer travel.
    pub(super) fn pressed_button(&self) -> Option<PointerButton> {
        self.pressed_button
    }

    pub(super) fn sync(&mut self, arena: &Arena, event: &AppEvent, now: Duration) -> bool {
        match event {
            AppEvent::PointerMoved(position) => {
                let hovered = Target::at(arena, *position);
                if same_control(hovered.as_ref(), self.hovered.as_ref()) {
                    return false;
                }
                self.hovered = hovered;
                true
            }
            AppEvent::PointerDown { position, button } => {
                let hovered = Target::at(arena, *position);
                let changed = !same_control(hovered.as_ref(), self.hovered.as_ref())
                    || self.pressed != hovered;
                self.hovered = hovered.clone();
                // Only the primary button presses and counts clicks;
                // secondary/middle presses never activate controls (T7).
                if *button == PointerButton::Primary {
                    self.clicks = click_count(self.last_press, *position, now);
                    self.last_press = Some((*position, now, self.clicks));
                    self.pressed = hovered;
                    self.pressed_button = Some(PointerButton::Primary);
                }
                changed
            }
            AppEvent::PointerUp { button, .. } => {
                if *button == PointerButton::Primary
                    && self.pressed_button == Some(PointerButton::Primary)
                {
                    self.pressed_button = None;
                    self.pressed.take().is_some()
                } else {
                    false
                }
            }
            AppEvent::PointerLeft | AppEvent::FocusChanged(false) => {
                let pressed = self.pressed.take().is_some();
                self.pressed_button = None;
                self.clicks = 0;
                self.last_press = None;
                let hovered = self.hovered.take().is_some();
                pressed || hovered
            }
            _ => false,
        }
    }

    /// Drops stale hover or press targets that became disabled or unmounted.
    pub(super) fn prune(&mut self, arena: &Arena) {
        let is_live = |target: &Target| {
            arena
                .iter()
                .any(|(_, node)| node.visible && !node.disabled && node.key == Some(target.key))
        };
        if self.hovered.as_ref().is_some_and(|target| !is_live(target)) {
            self.hovered = None;
        }
        if self.pressed.as_ref().is_some_and(|target| !is_live(target)) {
            self.pressed = None;
            self.pressed_button = None;
        }
    }
}

/// True when `current` is close enough to `previous` to be a repeated click.
pub(super) fn within_slop(previous: Point, current: Point) -> bool {
    (previous.x - current.x).abs() <= CLICK_SLOP && (previous.y - current.y).abs() <= CLICK_SLOP
}

/// Click count a press at `position` at `now` continues from `previous`.
///
/// A press outside [`CLICK_SLOP`] or later than [`DOUBLE_CLICK_WINDOW`] starts a
/// fresh single click; repeated presses climb to three and stop there.
pub(super) fn click_count(
    previous: Option<(Point, Duration, u32)>,
    position: Point,
    now: Duration,
) -> u32 {
    match previous {
        Some((last, at, count))
            if within_slop(last, position) && now.saturating_sub(at) <= DOUBLE_CLICK_WINDOW =>
        {
            (count + 1).min(3)
        }
        _ => 1,
    }
}

/// Cursor shape implied by the deepest interactive node under `point`.
///
/// A text input asks for an I-beam even when it is also focusable, so clicking
/// text reads as editing text rather than as pressing a button.
pub(super) fn cursor_at(arena: &Arena, root: NodeId, point: Point) -> CursorIcon {
    let mut cursor = hit_test(arena, root, point);
    while let Some(id) = cursor {
        let Some(node) = arena.get(id) else {
            break;
        };
        if node.disabled {
            cursor = node.parent;
            continue;
        }
        if node.role == SemanticRole::TextInput {
            return CursorIcon::Text;
        }
        let interactive =
            node.focusable || node.role.is_control() || node.role == SemanticRole::Dialog;
        if interactive {
            return CursorIcon::Pointer;
        }
        cursor = node.parent;
    }
    CursorIcon::Default
}

impl<A: App, R: RenderBackend> Runtime<A, R> {
    /// Folds a pointer or focus event into the runtime-owned interaction state.
    ///
    /// Returns `true` when the hover or press snapshot changed, so the app is
    /// rebuilt exactly when a control's state actually differs instead of on
    /// every pixel of pointer movement.
    fn sync_interaction(&mut self, event: &AppEvent) -> bool {
        let now = self.virtual_elapsed;
        self.interaction.sync(&self.arena, event, now)
    }

    pub(crate) fn dispatch(&mut self, event: AppEvent) -> Update {
        // Activation requires a primary release of a primary press on the
        // same target (T7); other buttons never reach this path.
        let release_target = match event {
            AppEvent::PointerUp {
                position,
                button: PointerButton::Primary,
            } if self.interaction.pressed_button() == Some(PointerButton::Primary) => self
                .interaction
                .pressed()
                .map(|target| (target.key, position)),
            _ => None,
        };
        let old_hovered_target = self.interaction.hovered().cloned();
        let old_pressed_target = self.interaction.pressed().cloned();
        let old_hovered = old_hovered_target.as_ref().map(|target| target.node);
        let old_pressed = old_pressed_target.as_ref().map(|target| target.node);
        let old_focused = self.arena.focused();
        let changed = self.sync_interaction(&event);
        // A primary press focuses the pressed control (ARCHITECTURE
        // interaction model §2, Phase 7a gap G9): before this, apps had
        // to reimplement click-focus per control (the catalog did).
        // Secondary presses never steal focus, disabled/invisible
        // controls are unreachable via hit_interactive_key, and a press
        // on empty space leaves focus where it is (apps may clear it).
        if let AppEvent::PointerDown {
            button: PointerButton::Primary,
            position,
        } = &event
            && let Some(target) = Target::at(&self.arena, *position)
            && self
                .arena
                .get(target.node)
                .is_some_and(|node| node.visible && node.focusable && !node.disabled)
            && self.arena.focused() != Some(target.node)
        {
            let previous = self.arena.focused();
            let _ = set_focus(&mut self.arena, Some(target.node));
            if let Some(previous) = previous {
                let _ = self.arena.mark_dirty(previous, DirtyFlags::PAINT);
            }
            let _ = self.arena.mark_dirty(target.node, DirtyFlags::PAINT);
        }
        let mut update = self.with_cx(|app, cx| app.on_event(event, cx));
        if let Some((pressed_key, position)) = release_target
            && let Some((key, node)) = hit_interactive_key(&self.arena, position)
            && key == pressed_key
            && let Some(target) = self.arena.get(node)
            && !matches!(
                target.role,
                SemanticRole::TextInput | SemanticRole::Slider | SemanticRole::Dialog
            )
        {
            let label = target.label.clone();
            let act = self.activate_with_action(node, key, label);
            if act {
                update = Update::Rebuild;
            }
        }
        // O(1) interaction fast path: a pure hover/press/focus change whose
        // handler returned `None`, on a control the last view never read
        // interaction state for, repaints only the affected nodes (their
        // declarative styles resolve at emission) instead of rebuilding
        // the whole tree. Changes touching a read control keep the full
        // rebuild below.
        let focus_changed = self.arena.focused() != old_focused;
        let change_was_read = (changed
            && (old_hovered_target
                .as_ref()
                .is_some_and(|t| self.target_was_read(t))
                || old_pressed_target
                    .as_ref()
                    .is_some_and(|t| self.target_was_read(t))
                || self
                    .interaction
                    .hovered()
                    .is_some_and(|t| self.target_was_read(t))
                || self
                    .interaction
                    .pressed()
                    .is_some_and(|t| self.target_was_read(t))))
            || (focus_changed
                && (old_focused.is_some_and(|id| self.node_focus_was_read(id))
                    || self
                        .arena
                        .focused()
                        .is_some_and(|id| self.node_focus_was_read(id))));
        if (changed || focus_changed) && update == Update::None && !change_was_read {
            self.mark_interaction_paint(
                old_hovered,
                self.interaction.hovered().map(|target| target.node),
                old_pressed,
                self.interaction.pressed().map(|target| target.node),
                old_focused,
                self.arena.focused(),
            );
            self.needs_redraw = true;
            return Update::None;
        }
        if changed {
            // The rebuild below re-emits the tree, but a declarative
            // (`hover_*`) node's plan is unchanged by a hover transition,
            // so reconcile alone would leave its old hover fill painted.
            // Mark the before/after nodes PAINT as well; pending dirt
            // survives `Node::reuse`, so the repaint still happens.
            self.mark_interaction_paint(
                old_hovered,
                self.interaction.hovered().map(|target| target.node),
                old_pressed,
                self.interaction.pressed().map(|target| target.node),
                old_focused,
                self.arena.focused(),
            );
            Update::Rebuild
        } else {
            update
        }
    }

    /// True when the last view read interaction state for this target
    /// (by label or key), so a change on it must rebuild to repaint.
    pub(super) fn target_was_read(&self, target: &Target) -> bool {
        self.view_reads
            .covers(Some(&target.key), target.label.as_deref())
    }

    /// Focus-channel variant of [`Self::node_was_read`]: also true when
    /// the view registered a focus-following read.
    pub(super) fn node_focus_was_read(&self, id: NodeId) -> bool {
        self.arena.get(id).is_some_and(|node| {
            self.view_reads
                .covers_focus(node.key.as_ref(), node.label.as_deref())
        })
    }

    /// Marks the before/after nodes of an interaction transition `PAINT`.
    pub(super) fn mark_interaction_paint(
        &mut self,
        old_hovered: Option<NodeId>,
        new_hovered: Option<NodeId>,
        old_pressed: Option<NodeId>,
        new_pressed: Option<NodeId>,
        old_focused: Option<NodeId>,
        new_focused: Option<NodeId>,
    ) {
        for id in [
            old_hovered,
            new_hovered,
            old_pressed,
            new_pressed,
            old_focused,
            new_focused,
        ]
        .into_iter()
        .flatten()
        {
            let marked = self.arena.mark_dirty(id, DirtyFlags::PAINT);
            let _ = self.note("interaction paint", marked);
        }
    }

    /// Dispatches an event and schedules the resulting rebuild.
    #[cfg(any(test, feature = "harness"))]
    pub(crate) fn send(&mut self, event: AppEvent) -> bool {
        let update = self.dispatch(event);
        self.apply(update)
    }

    pub(crate) fn dispatch_action(&mut self, action: ActionId) -> Update {
        self.with_cx(|app, cx| app.on_action(action, cx))
    }

    /// Builds a borrowed [`Cx`] and runs `f` against the app and the context.
    pub(super) fn with_cx<Out>(&mut self, f: impl FnOnce(&mut A, &mut Cx<'_>) -> Out) -> Out {
        let focused_label = self.focused_label();
        let focused_key = self.focused_key();
        let wakeup = self.wakeups.sender();
        let (text, images, paths) = self.renderer.resources().split_mut();
        let mut cx = Cx {
            arena: &mut self.arena,
            keymap: &mut self.keymap,
            clipboard: &mut self.clipboard,
            images,
            paths,
            wakeup,
            text: Some(text),
            focused_label,
            focused_key,
            hovered_label: self.interaction.hovered_label().map(str::to_owned),
            hovered_key: self.interaction.hovered().map(|target| target.key),
            pressed_label: self.interaction.pressed_label().map(str::to_owned),
            pressed_key: self.interaction.pressed().map(|target| target.key),
            clicks: self.interaction.clicks(),
            timers: &mut self.timers,
            close_cancelled: &mut self.close_vetoed,
            motion: &mut self.motion,
            interaction_read: &self.interaction_read,
            viewport: self.viewport,
            scale_factor: self.scale_factor,
        };
        f(&mut self.app, &mut cx)
    }

    pub(super) fn update_cursor(&mut self, position: Point) {
        self.cursor_icon = match self.root {
            Some(root) => cursor_at(&self.arena, root, position),
            None => CursorIcon::Default,
        };
    }

    pub(crate) fn apply(&mut self, update: Update) -> bool {
        if update == Update::Rebuild {
            self.needs_rebuild = true;
            self.needs_redraw = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn repeated_presses_climb_to_a_triple_click_and_then_stop() {
        let origin = at(0);
        let point = Point::new(10.0, 10.0);
        let mut previous = None;
        let mut counts = Vec::new();
        for step in 0..4 {
            let now = origin + std::time::Duration::from_millis(step * 10);
            let count = click_count(previous, point, now);
            previous = Some((point, now, count));
            counts.push(count);
        }
        assert_eq!(counts, vec![1, 2, 3, 3]);
    }

    #[test]
    fn a_press_far_away_or_long_after_starts_a_new_single_click() {
        let origin = at(0);
        let point = Point::new(10.0, 10.0);
        let previous = Some((point, origin, 3));

        let nearby = Point::new(12.0, 12.0);
        let soon = origin + std::time::Duration::from_millis(100);
        assert_eq!(
            click_count(previous, nearby, soon),
            3,
            "still climbs, capped"
        );

        let far = Point::new(40.0, 10.0);
        assert_eq!(click_count(previous, far, soon), 1, "a far press restarts");

        let late = origin + std::time::Duration::from_millis(900);
        assert_eq!(
            click_count(previous, nearby, late),
            1,
            "a late press restarts"
        );
    }

    #[test]
    fn targets_compare_by_key_and_label_not_by_handle() {
        let key = NodeKey::of("plus");
        let first = Target {
            node: NodeId::from_raw(1),
            key,
            label: Some("+".to_owned()),
        };
        let rebuilt = Target {
            node: NodeId::from_raw(2),
            key,
            label: Some("+".to_owned()),
        };
        let other = Target {
            node: NodeId::from_raw(3),
            key: NodeKey::of("minus"),
            label: Some("-".to_owned()),
        };
        assert!(same_control(Some(&first), Some(&rebuilt)));
        assert!(!same_control(Some(&first), Some(&other)));
        assert!(!same_control(Some(&first), None));
        assert!(same_control(None, None));
    }
}
