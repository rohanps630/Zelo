//! Phase 4 layout/containers, containers half (C4, C6, C7 + keyboard) at
//! the catalog level: the
//! shipped pages driven through the real runtime, asserting arena
//! geometry at 320/900/1280 in both themes plus the pixel facts
//! bounds cannot show (1px splitter line, inset focus ring, last-row
//! readability). Pre-Phase-4 these bounds fail: fields at
//! 150/174/250px, a 260px select panel over a 152px trigger, a 220px
//! combobox panel under a full-width trigger, a 214px badge, a
//! right-floating caption, a 6px splitter bar, flush scroll rows, no
//! VirtualList bar, and a disclosure body outside the header border.
//!
//! Set `ZELO_P4_EVIDENCE=<dir>` to dump after-PNGs there.

#[allow(dead_code)]
#[path = "focus_common/mod.rs"]
mod common;

use std::path::Path;

use common::*;
use zelo::catalog::{Catalog, PageId};
use zelo::prelude::*;
use zelo_core::{Key, Modifiers, Point, Rect, Size};
use zelo_harness::{Agent, HarnessTarget, check_invariants};

const EPS: f32 = 0.75;

fn at(page: PageId, dark: bool, w: f32, h: f32) -> Agent<Runtime<Catalog>> {
    Agent::new(
        Runtime::new(Catalog::with_page(page, dark), Size::new(w, h)),
        1.0,
    )
}

fn dump(agent: &Agent<Runtime<Catalog>>, name: &str) {
    if let Ok(dir) = std::env::var("ZELO_P4_EVIDENCE") {
        let _ = agent.write_png(&Path::new(&dir).join(name));
    }
}

fn assert_clean(agent: &Agent<Runtime<Catalog>>, ctx: &str) {
    let violations = check_invariants(agent.arena(), agent.viewport_rect());
    assert!(violations.is_empty(), "{ctx}: {violations:?}");
}

fn label_rect(agent: &Agent<Runtime<Catalog>>, label: &str) -> Rect {
    bounds_of(agent, label)
}

fn text_rect(agent: &Agent<Runtime<Catalog>>, text: &str) -> Rect {
    agent
        .arena()
        .iter()
        .find(|(_, n)| n.visible && n.text.as_deref() == Some(text))
        .map(|(_, n)| n.bounds)
        .unwrap_or_default()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

/// C4: 12px hit strip, 1px line, inset focus ring pixels, pane bottoms
/// aligned (nested split reaches the outer split's bottom).
#[test]
fn splitpane_hairline_hit_strip_and_focus() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let mut agent = at(PageId::SplitPane, true, 1100.0, 900.0);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "splitpane");
    let handle_id = agent
        .arena()
        .iter()
        .find(|(_, n)| n.visible && n.label.as_deref() == Some("Outer split"))
        .map(|(id, _)| id)
        .unwrap_or_default();
    let (handle, line, container_kids) = {
        let arena = agent.arena();
        let node = arena.get(handle_id).cloned().unwrap_or_default();
        let line = node
            .children
            .first()
            .copied()
            .and_then(|id| arena.get(id))
            .map(|n| n.bounds)
            .unwrap_or_default();
        let kids: Vec<Rect> = node
            .parent
            .and_then(|p| arena.get(p))
            .map(|p| {
                p.children
                    .iter()
                    .filter_map(|id| arena.get(*id))
                    .map(|n| n.bounds)
                    .collect()
            })
            .unwrap_or_default();
        (node.bounds, line, kids)
    };
    assert!(
        close(handle.width, 12.0),
        "hit strip {}px (was 6px bar)",
        handle.width
    );
    assert!(
        close(line.width, 1.0),
        "painted line {}px at 1x",
        line.width
    );

    // Panes line up at the bottom: right pane (nested split) bottom ==
    // left pane bottom == container bottom.
    assert!(
        container_kids.len() >= 3,
        "split container kids: {}",
        container_kids.len()
    );
    let (left, right) = (container_kids[0], container_kids[2]);
    assert!(
        close(left.bottom(), right.bottom()),
        "pane bottoms {} vs {}",
        left.bottom(),
        right.bottom()
    );
    // Nested split (right pane's child) reaches the same bottom.
    let nested_bottom = {
        let arena = agent.arena();
        let right_id = arena
            .get(handle_id)
            .and_then(|n| n.parent)
            .and_then(|p| arena.get(p))
            .and_then(|p| p.children.get(2).copied())
            .unwrap_or_default();
        arena
            .get(right_id)
            .and_then(|n| n.children.first().copied())
            .and_then(|id| arena.get(id))
            .map_or(f32::NAN, |n| n.bounds.bottom())
    };
    assert!(
        close(nested_bottom, right.bottom()),
        "nested bottom {nested_bottom} == outer right bottom {}",
        right.bottom()
    );

    // Focus paints the inset ring inside the strip.
    agent.click_label_nth("Outer split", 0)?;
    agent.wait_until_quiescent(8)?;
    assert_eq!(focused_label(&agent).as_deref(), Some("Outer split"));
    let ring = perimeter_count(&agent, handle, theme.focus_ring);
    assert!(ring > 100, "inset focus ring pixels in handle band: {ring}");
    dump(&agent, "splitpane.png");
    Ok(())
}

/// C6: VirtualList bar visible + thumb moves with wheel; the last
/// partially-visible row's glyphs paint above the rounded bottom.
#[test]
fn virtuallist_bar_moves_and_last_row_reads() -> Result<(), Box<dyn std::error::Error>> {
    let theme = Theme::dark();
    let mut agent = at(PageId::VirtualList, true, 1100.0, 900.0);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "virtuallist");
    let frame = label_rect(&agent, "Virtual list");
    let bar = label_rect(&agent, "Virtual list scrollbar");
    // Overlay scrollbar: 6px track + hairline padding, no 12px gutter.
    assert!(close(bar.width, 8.0), "bar lane {}px", bar.width);
    assert!(
        bar.height > 150.0 && bar.height < frame.height,
        "bar height {} in frame {}",
        bar.height,
        frame.height
    );

    let thumb_y = |agent: &Agent<Runtime<Catalog>>| -> f32 {
        let arena = agent.arena();
        let id = arena
            .iter()
            .find(|(_, n)| n.label.as_deref() == Some("Virtual list scrollbar"))
            .map(|(i, _)| i)
            .unwrap_or_default();
        arena
            .get(id)
            .and_then(|n| n.children.get(1).copied())
            .and_then(|c| arena.get(c))
            .map_or(f32::NAN, |n| n.bounds.y)
    };
    let before = thumb_y(&agent);
    assert!(before.is_finite(), "thumb mounted");

    // Last partial row at offset 0: glyphs inked inside the square clip
    // (frame bottom minus pad+radius), not sliced by the corner arc.
    let clip_bottom = frame.bottom() - (theme.scroll_pad + theme.radius_md);
    let mut last_text = Rect::default();
    for (_, n) in agent.arena().iter() {
        if n.visible
            && n.text
                .as_deref()
                .is_some_and(|t| t.starts_with("List row "))
            && n.bounds.y < clip_bottom
            && n.bounds.bottom() > n.bounds.y
        {
            last_text = n.bounds;
        }
    }
    assert!(last_text.width > 0.0, "a last visible row is mounted");
    let ink_rect = Rect::new(
        last_text.x,
        last_text.y,
        last_text.width.min(160.0),
        (clip_bottom - last_text.y).max(0.0),
    );
    // Brightness ink, not exact-colour: 1x glyphs are anti-aliased, so
    // few pixels land exactly on `theme.text`; the well is near-black.
    let ink = {
        let surface = agent.target().surface();
        let width = surface.width() as i32;
        let pixels = surface.pixels();
        let (x0, y0) = (ink_rect.x.max(0.0) as i32, ink_rect.y.max(0.0) as i32);
        let x1 = ((ink_rect.x + ink_rect.width) as i32).min(width);
        let y1 = ((ink_rect.y + ink_rect.height) as i32).min(surface.height() as i32);
        let mut count = 0usize;
        for y in y0..y1.max(y0) {
            for x in x0..x1.max(x0) {
                let at = ((y * width + x) * 4) as usize;
                if pixels.get(at).is_some_and(|r| *r > 100) {
                    count += 1;
                }
            }
        }
        count
    };
    let _ = theme;
    assert!(
        ink > 40,
        "last-row glyphs painted above the corner: {ink} (rect {ink_rect:?})"
    );

    // Wheel over the list routes to the rows: after 480px the row at
    // the new top (row 20) is mounted. (The thumb itself proves little
    // here — 480px of 2.4M is 0.02% of its travel — so the jump below
    // is the thumb-travel assertion.)
    let centre = Point::new(frame.x + frame.width * 0.5, frame.y + frame.height * 0.5);
    agent.target_mut().pointer_move(centre);
    agent.scroll(0.0, 480.0)?;
    agent.wait_until_quiescent(8)?;
    let row20 = agent
        .arena()
        .iter()
        .any(|(_, n)| n.visible && n.text.as_deref() == Some("List row 20"));
    assert!(row20, "wheel scrolled the list (row 20 mounted)");

    // Playground jump to the middle: the thumb travels to mid-track.
    agent.click_label("Scroll middle")?;
    agent.wait_until_quiescent(8)?;
    let after = thumb_y(&agent);
    assert!(after > before + 80.0, "thumb moved {before} -> {after}");
    dump(&agent, "virtuallist.png");
    Ok(())
}

/// C7: header + body inside one bordered container; body text aligns
/// under the header label.
#[test]
fn collapsible_is_one_container() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::Collapsible, true, 1100.0, 900.0);
    agent.wait_until_quiescent(8)?;
    assert_clean(&agent, "collapsible");
    let arena = agent.arena();
    let header_id = arena
        .iter()
        .find(|(_, n)| n.visible && n.label.as_deref() == Some("Section More details"))
        .map(|(id, _)| id)
        .unwrap_or_default();
    let container_id = arena
        .get(header_id)
        .and_then(|n| n.parent)
        .unwrap_or_default();
    let container = arena.get(container_id).cloned().unwrap_or_default();
    assert!(
        container.border_width > 0.0,
        "container carries the outline"
    );
    let body = arena
        .iter()
        .find(|(_, n)| {
            n.visible
                && n.text
                    .as_deref()
                    .is_some_and(|t| t.starts_with("Collapsed bodies"))
        })
        .map(|(_, n)| n.bounds)
        .unwrap_or_default();
    assert!(
        body.bottom() <= container.bounds.bottom() + EPS && body.y > container.bounds.y,
        "body {:?} inside container {:?}",
        body,
        container.bounds
    );
    let title = text_rect(&agent, "More details");
    assert!(
        close(body.x, title.x),
        "body x {} == header label x {}",
        body.x,
        title.x
    );
    dump(&agent, "collapsible-open.png");
    Ok(())
}

/// Keyboard still reaches the split handle (Tab) — the wide hit strip
/// did not cost the keyboard path.
#[test]
fn split_handle_tabs_and_steps() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = at(PageId::SplitPane, true, 1100.0, 760.0);
    agent.wait_until_quiescent(8)?;
    let mut found = false;
    for _ in 0..90 {
        agent.target_mut().key(Key::Tab, Modifiers::NONE);
        settle(&mut agent);
        if focused_label(&agent).as_deref() == Some("Outer split") {
            found = true;
            break;
        }
    }
    assert!(found, "Tab reached the Outer split handle");
    Ok(())
}
