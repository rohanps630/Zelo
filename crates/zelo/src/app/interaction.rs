//! Runtime-owned pointer interaction: hover, press, click counting, and cursor shapes.
//!
//! Targets are tracked by [`NodeKey`] *and* by label, so two sibling steppers
//! whose buttons both read `"+"` never share hover, press, or click state. A
//! disabled control resolves to no target at all: [`hit_interactive_key`] passes
//! through it, so it never takes hover, press, or a pointer activation.

use zelo_core::{Arena, NodeId, NodeKey, Point, SemanticRole, hit_interactive_key, hit_test};
use zelo_platform::CursorIcon;

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use super::AppEvent;

/// Presses inside this distance of the previous one count as repeated clicks.
pub(super) const CLICK_SLOP: f32 = 4.0;
/// Maximum time between consecutive presses to count as a double/triple click.
pub(super) const DOUBLE_CLICK_WINDOW: std::time::Duration = std::time::Duration::from_millis(450);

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
    clicks: u32,
    last_press: Option<(Point, Instant, u32)>,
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
    pub(super) fn sync(&mut self, arena: &Arena, event: &AppEvent) -> bool {
        match event {
            AppEvent::PointerMoved(position) => {
                let hovered = Target::at(arena, *position);
                if same_control(hovered.as_ref(), self.hovered.as_ref()) {
                    return false;
                }
                self.hovered = hovered;
                true
            }
            AppEvent::PointerDown { position, .. } => {
                let hovered = Target::at(arena, *position);
                let now = Instant::now();
                self.clicks = click_count(self.last_press, *position, now);
                self.last_press = Some((*position, now, self.clicks));
                let changed = !same_control(hovered.as_ref(), self.hovered.as_ref())
                    || self.pressed != hovered;
                self.hovered = hovered.clone();
                self.pressed = hovered;
                changed
            }
            AppEvent::PointerUp { .. } => self.pressed.take().is_some(),
            AppEvent::FocusChanged(false) => {
                let pressed = self.pressed.take().is_some();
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
    previous: Option<(Point, Instant, u32)>,
    position: Point,
    now: Instant,
) -> u32 {
    match previous {
        Some((last, at, count))
            if within_slop(last, position) && now.duration_since(at) <= DOUBLE_CLICK_WINDOW =>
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

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Instant {
        Instant::now() + std::time::Duration::from_millis(ms)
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
