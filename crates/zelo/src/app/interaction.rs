//! Runtime-owned pointer interaction: hover, press, click counting, and cursor shapes.
//!
//! Keeping this out of [`super::Runtime`] leaves the frame loop readable and the
//! click-counting rules testable on their own.

use zelo_core::{Arena, NodeId, Point, SemanticRole, hit_interactive, hit_test};
use zelo_platform::CursorIcon;

/// Presses inside this distance of the previous one count as repeated clicks.
pub(super) const CLICK_SLOP: f32 = 4.0;
/// Maximum time between consecutive presses to count as a double/triple click.
pub(super) const DOUBLE_CLICK_WINDOW: std::time::Duration = std::time::Duration::from_millis(450);

/// Label of the interactive control under `point`, if any.
pub(super) fn hover_label(arena: &Arena, point: Point) -> Option<String> {
    hit_interactive(arena, point).map(|(label, _)| label)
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
    previous: Option<(Point, std::time::Instant, u32)>,
    position: Point,
    now: std::time::Instant,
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
        if node.role == SemanticRole::TextInput {
            return CursorIcon::Text;
        }
        if node.focusable {
            return CursorIcon::Pointer;
        }
        cursor = node.parent;
    }
    CursorIcon::Default
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> std::time::Instant {
        std::time::Instant::now() + std::time::Duration::from_millis(ms)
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
}
