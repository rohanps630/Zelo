//! Large-scene scale tests (Phase 6): 100k-row virtual list, nested
//! scrolling, split panes, and a 20k-row table under interaction.
//! The contract everywhere: mounted nodes stay viewport-bounded while
//! scrolling, and release scroll frames stay within budget.
//!
//! Run: `cargo test --release -p zalo --test scale_large_scenes -- --nocapture`
//! (Apple M4, headless, 1.0-2.0 DPR per test below.)

use std::time::Instant;

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo_core::{Overflow, Point, Size};
use zelo_harness::{Agent, HarnessTarget};
use zelo_kit::{El, VirtualList, col, row, text};

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = samples.len() / 2;
    if samples.len() % 2 == 1 {
        samples.get(mid).copied().unwrap_or(0.0)
    } else {
        let lo = samples.get(mid.saturating_sub(1)).copied().unwrap_or(0.0);
        let hi = samples.get(mid).copied().unwrap_or(0.0);
        (lo + hi) / 2.0
    }
}

fn assert_scroll_budget(label: &str, median: f64) {
    println!("scale_scene {label} median_ms={median:.3}");
    if !cfg!(debug_assertions) {
        assert!(
            median <= 6.0,
            "{label} scroll frame median {median:.3} ms exceeds the 6 ms budget"
        );
    }
}

// ---------------------------------------------------------------------------
// 100k-row virtual list (the bench case, with a mounted-node bound).

struct BigList {
    list: VirtualList,
}

impl App for BigList {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.list.set_viewport_height(800.0);
        let range = self.list.visible_range();
        let lead = self.list.lead_offset();
        let trailing = self.list.trailing_height();
        let rows: Vec<El> = range
            .map(|index| text(format!("Row {index}")).h(24.0))
            .collect();
        col().w(1280.0).h(800.0).overflow(Overflow::Hidden).child(
            col()
                .scroll_offset(lead)
                .children(rows)
                .child(col().h(trailing)),
        )
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Scroll { delta_y, .. } = event {
            let before = self.list.offset();
            self.list.wheel(delta_y / 24.0);
            if self.list.offset() != before {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

#[test]
fn virtual_100k_scroll_stays_bounded_and_fast() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(
            BigList {
                list: VirtualList::new(100_000, 24.0).with_overscan(2),
            },
            Size::new(1280.0, 800.0),
        ),
        2.0,
    );
    agent.wait_until_quiescent(8)?;
    let warm_nodes = agent.arena().len();
    println!("scale_scene virtual100k warm_nodes={warm_nodes}");
    agent.target_mut().pointer_move(Point::new(100.0, 100.0));
    let mut samples = Vec::with_capacity(50);
    for _ in 0..50 {
        agent.target_mut().scroll(0.0, 72.0);
        let start = Instant::now();
        let _ = agent.frame();
        samples.push(start.elapsed().as_secs_f64() * 1.0e3);
        assert!(
            agent.arena().len() <= warm_nodes + 16,
            "arena stays viewport-sized: {}",
            agent.arena().len()
        );
    }
    assert_scroll_budget("virtual100k", median_ms(samples));
    Ok(())
}

// ---------------------------------------------------------------------------
// Nested scrolling: an outer virtual list whose rows each host an
// inner-list viewport (one shared inner state for the fixture). Wheel
// routing follows the tracked pointer position, like a real app.

struct NestedLists {
    outer: VirtualList,
    inner: VirtualList,
    pointer: Point,
}

impl NestedLists {
    fn inner_band(&self, point: Point) -> bool {
        // First row: 24 px header, then the 24 px inner viewport.
        point.y >= 24.0 && point.y < 48.0 && self.outer.offset() == 0.0
    }
}

impl App for NestedLists {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.outer.set_viewport_height(800.0);
        self.inner.set_viewport_height(24.0);
        let outer_range = self.outer.visible_range();
        let outer_lead = self.outer.lead_offset();
        let outer_trailing = self.outer.trailing_height();
        let inner_lead = self.inner.lead_offset();
        let rows: Vec<El> = outer_range
            .map(|index| {
                col().h(48.0).children([
                    text(format!("out {index}")).h(24.0),
                    // Clone the shared inner viewport shape per row:
                    // rebuild it from the same ranges each row.
                    col().h(24.0).overflow(Overflow::Hidden).child(
                        col().scroll_offset(inner_lead).children(
                            self.inner
                                .visible_range()
                                .map(|inner_index| text(format!("in {inner_index}")).h(12.0)),
                        ),
                    ),
                ])
            })
            .collect();
        col().w(400.0).h(800.0).overflow(Overflow::Hidden).child(
            col()
                .scroll_offset(outer_lead)
                .children(rows)
                .child(col().h(outer_trailing)),
        )
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::PointerMoved(position) => {
                self.pointer = position;
                Update::None
            }
            AppEvent::Scroll { delta_y, .. } => {
                let before = (self.outer.offset(), self.inner.offset());
                if self.inner_band(self.pointer) {
                    self.inner.wheel(delta_y / 12.0);
                } else {
                    self.outer.wheel(delta_y / 48.0);
                }
                if (self.outer.offset(), self.inner.offset()) != before {
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            _ => Update::None,
        }
    }
}

#[test]
fn nested_scrolling_keeps_mounted_nodes_bounded() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(
            NestedLists {
                outer: VirtualList::new(10_000, 48.0).with_overscan(2),
                inner: VirtualList::new(1_000, 12.0).with_overscan(1),
                pointer: Point::new(10.0, 10.0),
            },
            Size::new(400.0, 800.0),
        ),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    let warm_nodes = agent.arena().len();
    println!("scale_scene nested warm_nodes={warm_nodes}");
    assert!(
        warm_nodes < 400,
        "nested virtualization keeps mounting bounded: {warm_nodes}"
    );

    // Wheel over the inner viewport scrolls only the inner list.
    agent.target_mut().pointer_move(Point::new(10.0, 36.0));
    let _ = agent.frame();
    agent.target_mut().scroll(0.0, 36.0);
    assert!(agent.frame(), "inner scroll repaints");
    let app = agent.target().app();
    assert!(app.inner.offset() > 0.0, "inner list scrolled");
    assert_eq!(app.outer.offset(), 0.0, "outer list untouched");

    // Wheel over the header scrolls only the outer list.
    let inner_before = agent.target().app().inner.offset();
    agent.target_mut().pointer_move(Point::new(10.0, 10.0));
    let _ = agent.frame();
    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        agent.target_mut().scroll(0.0, 48.0);
        let start = Instant::now();
        let _ = agent.frame();
        samples.push(start.elapsed().as_secs_f64() * 1.0e3);
        assert!(
            agent.arena().len() <= warm_nodes + 96 && agent.arena().len() < 400,
            "arena stays bounded while outer-scrolling: {}",
            agent.arena().len()
        );
    }
    let app = agent.target().app();
    assert!(app.outer.offset() > 0.0, "outer list scrolled");
    assert_eq!(app.inner.offset(), inner_before, "inner list untouched");
    assert_scroll_budget("nested_outer", median_ms(samples));
    Ok(())
}

// ---------------------------------------------------------------------------
// Split panes: two virtual lists side by side, scrolled independently.

struct SplitPanes {
    left: VirtualList,
    right: VirtualList,
    pointer: Point,
}

fn pane(list: &VirtualList, label: &str) -> El {
    let range = list.visible_range();
    let lead = list.lead_offset();
    let trailing = list.trailing_height();
    let rows: Vec<El> = range
        .map(|index| text(format!("{label} {index}")).h(24.0))
        .collect();
    col().w(200.0).h(800.0).overflow(Overflow::Hidden).child(
        col()
            .scroll_offset(lead)
            .children(rows)
            .child(col().h(trailing)),
    )
}

impl App for SplitPanes {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.left.set_viewport_height(800.0);
        self.right.set_viewport_height(800.0);
        row().children([pane(&self.left, "L"), pane(&self.right, "R")])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::PointerMoved(position) => {
                self.pointer = position;
                Update::None
            }
            AppEvent::Scroll { delta_y, .. } => {
                let before = (self.left.offset(), self.right.offset());
                if self.pointer.x < 200.0 {
                    self.left.wheel(delta_y / 24.0);
                } else {
                    self.right.wheel(delta_y / 24.0);
                }
                if (self.left.offset(), self.right.offset()) != before {
                    Update::Rebuild
                } else {
                    Update::None
                }
            }
            _ => Update::None,
        }
    }
}

#[test]
fn split_panes_scroll_independently() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(
            SplitPanes {
                left: VirtualList::new(5_000, 24.0).with_overscan(2),
                right: VirtualList::new(5_000, 24.0).with_overscan(2),
                pointer: Point::new(10.0, 10.0),
            },
            Size::new(400.0, 800.0),
        ),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    let warm_nodes = agent.arena().len();
    println!("scale_scene split warm_nodes={warm_nodes}");

    agent.target_mut().pointer_move(Point::new(50.0, 100.0));
    let _ = agent.frame();
    agent.target_mut().scroll(0.0, 72.0);
    assert!(agent.frame(), "left scroll repaints");
    let app = agent.target().app();
    assert!(app.left.offset() > 0.0, "left pane scrolled");
    assert_eq!(app.right.offset(), 0.0, "right pane untouched");

    agent.target_mut().pointer_move(Point::new(300.0, 100.0));
    let _ = agent.frame();
    let left_before = agent.target().app().left.offset();
    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        agent.target_mut().scroll(0.0, 72.0);
        let start = Instant::now();
        let _ = agent.frame();
        samples.push(start.elapsed().as_secs_f64() * 1.0e3);
        assert!(
            agent.arena().len() <= warm_nodes + 32,
            "arena stays bounded while split-scrolling: {}",
            agent.arena().len()
        );
    }
    let app = agent.target().app();
    assert!(app.right.offset() > 0.0, "right pane scrolled");
    assert_eq!(app.left.offset(), left_before, "left pane untouched");
    assert_scroll_budget("split_panes", median_ms(samples));
    Ok(())
}

// ---------------------------------------------------------------------------
// Large table: header + virtualized 20k rows × 4 cells.

struct BigTable {
    list: VirtualList,
}

impl App for BigTable {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        self.list.set_viewport_height(776.0);
        let range = self.list.visible_range();
        let lead = self.list.lead_offset();
        let trailing = self.list.trailing_height();
        let rows: Vec<El> = range
            .map(|index| {
                row()
                    .h(24.0)
                    .children((0..4).map(|cell| text(format!("r{index}c{cell}")).w(100.0)))
            })
            .collect();
        col().children([
            row()
                .h(24.0)
                .children(["A", "B", "C", "D"].map(|name| text(name).w(100.0))),
            col().h(776.0).overflow(Overflow::Hidden).child(
                col()
                    .scroll_offset(lead)
                    .children(rows)
                    .child(col().h(trailing)),
            ),
        ])
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Scroll { delta_y, .. } = event {
            let before = self.list.offset();
            self.list.wheel(delta_y / 24.0);
            if self.list.offset() != before {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

#[test]
fn large_table_stays_virtualized_under_scroll() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(
            BigTable {
                list: VirtualList::new(20_000, 24.0).with_overscan(2),
            },
            Size::new(400.0, 800.0),
        ),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    let warm_nodes = agent.arena().len();
    // Visible rows at 776px / 24px ≈ 33 rows × 4 cells + header + chrome.
    println!("scale_scene table warm_nodes={warm_nodes}");
    assert!(
        (100..=220).contains(&warm_nodes),
        "table mounts only the visible window: {warm_nodes}"
    );
    let first_before = agent.target().app().list.visible_range().start;

    agent.target_mut().pointer_move(Point::new(100.0, 100.0));
    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        agent.target_mut().scroll(0.0, 72.0);
        let start = Instant::now();
        let _ = agent.frame();
        samples.push(start.elapsed().as_secs_f64() * 1.0e3);
        assert!(
            agent.arena().len() <= warm_nodes + 24,
            "table arena stays bounded: {}",
            agent.arena().len()
        );
    }
    let first_after = agent.target().app().list.visible_range().start;
    assert!(
        first_after > first_before,
        "table scrolled: {first_before} -> {first_after}"
    );
    assert_scroll_budget("large_table", median_ms(samples));
    Ok(())
}
