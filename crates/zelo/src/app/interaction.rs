//! Runtime-owned pointer interaction: hover, press, click counting, and cursor shapes.
//!
//! Targets are tracked by [`NodeKey`] *and* by label, so two sibling steppers
//! whose buttons both read `"+"` never share hover, press, or click state. A
//! disabled control resolves to no target at all: [`hit_interactive_key`] passes
//! through it, so it never takes hover, press, or a pointer activation.

use std::time::Duration;

use zelo_core::{
    Arena, NodeId, NodeKey, Point, PointerButton, SemanticRole, hit_interactive_key, hit_test,
    is_effectively_visible, set_focus,
};
use zelo_platform::CursorIcon;

use zelo_core::{ActionId, DirtyFlags};
use zelo_cpu::RenderBackend;

use super::{App, AppEvent, Cx, Runtime, Update};

mod pointer;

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
    /// Last primary press: target key, point, deterministic clock, count (T8).
    /// The key stops empty-space and cross-control presses inflating clicks.
    last_press: Option<(NodeKey, Point, Duration, u32)>,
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
                // A non-primary press updates hover, but never presses a
                // control, so it must not report a press change (T7).
                let mut changed = !same_control(hovered.as_ref(), self.hovered.as_ref());
                self.hovered = hovered.clone();
                // Only the primary button presses and counts clicks;
                // secondary/middle presses never activate controls (T7).
                if *button == PointerButton::Primary {
                    changed |= self.pressed != hovered;
                    let same_target = self.last_press.is_some_and(|(key, _, _, _)| {
                        hovered.as_ref().is_some_and(|t| t.key == key)
                    });
                    let previous = if same_target {
                        self.last_press
                            .map(|(_, point, at, count)| (point, at, count))
                    } else {
                        None
                    };
                    self.clicks = click_count(previous, *position, now);
                    self.pressed = hovered.clone();
                    // Empty-space presses never start a click sequence.
                    self.last_press =
                        hovered.map(|target| (target.key, *position, now, self.clicks));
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
            AppEvent::PointerCancel { position } => self.cancel(arena, *position),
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

    /// Drops stale hover or press targets that became inert (by key) and
    /// refreshes the surviving node handle and label from the live arena.
    pub(super) fn prune(&mut self, arena: &Arena) {
        let resolve = |target: &Target| {
            arena.iter().find_map(|(id, node)| {
                if node.key != Some(target.key) {
                    return None;
                }
                let interactive =
                    node.focusable || node.role.is_control() || node.role == SemanticRole::Dialog;
                // Ancestor-aware: a hidden/disabled wrapper makes the whole
                // subtree inert, just as hit-testing and focus do.
                (interactive && is_effectively_visible(arena, id)).then(|| (id, node.label.clone()))
            })
        };
        let refresh = |target: &mut Target| {
            if let Some((id, label)) = resolve(target) {
                target.node = id;
                target.label = label;
                true
            } else {
                false
            }
        };
        if self.hovered.as_mut().is_some_and(|target| !refresh(target)) {
            self.hovered = None;
        }
        if self.pressed.as_mut().is_some_and(|target| !refresh(target)) {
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
            // A hovered disabled control must not look pressable.
            return CursorIcon::NotAllowed;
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
        // J8: typing/caret-moving events restart the blink visible on
        // every entry path (platform, harness `send`, web frontend).
        let caret_reset = matches!(
            event,
            AppEvent::Text(_)
                | AppEvent::ImePreedit { .. }
                | AppEvent::KeyDown { .. }
                | AppEvent::KeyRepeat { .. }
        );
        // J8: window (de)activation pauses/restarts the caret blink on
        // every entry path (platform event, harness `send`, web).
        if let AppEvent::ThemeChanged(dark) = event {
            self.os_dark = dark;
        }
        if let AppEvent::FocusChanged(focused) = event {
            self.window_focused = focused;
            if focused {
                self.reset_caret_blink();
            } else {
                self.hide_caret_for_blur();
            }
        }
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
            self.mark_interaction_paint(None, None, None, None, previous, Some(target.node));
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
            self.rearm_render_retry_for_new_work();
            return Update::None;
        }
        if caret_reset {
            self.reset_caret_blink();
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
            self.mark_subtree_paint(id);
        }
    }

    /// Marks `root` and its descendants `PAINT`. A control's declarative
    /// styles often ride on a part (a checkbox's box, a slider's thumb)
    /// that inherits the control's target state at emission; marking the
    /// part too gives it its own dirty region — which the outer focus
    /// ring needs, since the ring reaches past the part's bounds and a
    /// sliver outside the control's bounds would otherwise never
    /// repaint (or erase). Interaction targets are controls, so their
    /// subtrees are the small part trees, never the page.
    pub(super) fn mark_subtree_paint(&mut self, root: NodeId) {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if let Some(children) = self.arena.get(id).map(|node| node.children.clone()) {
                stack.extend(children);
            }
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
        let theme = self.app.theme();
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
            display: self.display,
            prefers_dark: self.os_dark,
            theme,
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

    /// Cursor shape from the last pointer position (Phase 8/G2): the
    /// web frontend applies it to `canvas.style.cursor`; the native
    /// runner reads the same field through `PlatformApp::cursor_icon`.
    #[must_use]
    pub fn cursor(&self) -> CursorIcon {
        self.cursor_icon
    }

    pub(crate) fn apply(&mut self, update: Update) -> bool {
        if update == Update::Rebuild {
            self.needs_rebuild = true;
            self.needs_redraw = true;
            self.rearm_render_retry_for_new_work();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
