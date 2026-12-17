//! Shared pixel-sampling helpers for the Phase 3 focus/state tests
//! (`focus_states.rs`, `focus_matrix.rs`). Pure extraction for the
//! per-file LOC ratchet; assertions live in the test files.

use std::path::Path;

use zelo::prelude::*;
use zelo_core::effective_bounds;
use zelo_harness::{Agent, HarnessTarget};

pub fn theme(dark: bool) -> Theme {
    if dark { Theme::dark() } else { Theme::light() }
}

pub fn settle<A: App>(agent: &mut Agent<Runtime<A>>) {
    for _ in 0..24 {
        if !agent.frame() {
            return;
        }
    }
}

pub fn bounds_of<A: App>(agent: &Agent<Runtime<A>>, label: &str) -> Rect {
    let arena = agent.arena();
    let found = arena
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .and_then(|(id, _)| effective_bounds(arena, id));
    assert!(found.is_some(), "{label} must be mounted");
    found.unwrap_or_default()
}

pub fn child_bounds<A: App>(agent: &Agent<Runtime<A>>, label: &str, index: usize) -> Rect {
    let arena = agent.arena();
    let found = arena
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
        .and_then(|(id, _)| arena.get(id).and_then(|n| n.children.get(index).copied()))
        .and_then(|child| effective_bounds(arena, child));
    assert!(found.is_some(), "{label} child {index} must be mounted");
    found.unwrap_or_default()
}

pub fn count_color<A: App>(agent: &Agent<Runtime<A>>, rect: Rect, color: Color) -> usize {
    // `rect` is in logical pixels; the surface is physical (DPR-scaled).
    let scale = agent.scale_factor();
    let surface = agent.target().surface();
    let width = surface.width() as i32;
    let height = surface.height() as i32;
    let pixels = surface.pixels();
    let x0 = ((rect.x * scale).floor() as i32).max(0);
    let y0 = ((rect.y * scale).floor() as i32).max(0);
    let x1 = (((rect.x + rect.width) * scale).ceil() as i32).min(width);
    let y1 = (((rect.y + rect.height) * scale).ceil() as i32).min(height);
    let mut count = 0usize;
    for y in y0..y1.max(y0) {
        for x in x0..x1.max(x0) {
            let at = ((y * width + x) * 4) as usize;
            if pixels.get(at) == Some(&color.r)
                && pixels.get(at + 1) == Some(&color.g)
                && pixels.get(at + 2) == Some(&color.b)
            {
                count += 1;
            }
        }
    }
    count
}

/// Pixels within `tolerance` per channel of `color` (for antialiased glyphs
/// whose thinner strokes never land on a fully-opaque pixel).
pub fn count_near_color<A: App>(
    agent: &Agent<Runtime<A>>,
    rect: Rect,
    color: Color,
    tolerance: i32,
) -> usize {
    let scale = agent.scale_factor();
    let surface = agent.target().surface();
    let width = surface.width() as i32;
    let pixels = surface.pixels();
    let x0 = ((rect.x * scale).floor() as i32).max(0);
    let y0 = ((rect.y * scale).floor() as i32).max(0);
    let x1 = (((rect.x + rect.width) * scale).ceil() as i32).min(width);
    let y1 = (((rect.y + rect.height) * scale).ceil() as i32).min(surface.height() as i32);
    let mut count = 0usize;
    for y in y0..y1.max(y0) {
        for x in x0..x1.max(x0) {
            let at = ((y * width + x) * 4) as usize;
            let near = |index: usize, channel: u8| {
                pixels
                    .get(at + index)
                    .is_some_and(|v| (i32::from(*v) - i32::from(channel)).abs() <= tolerance)
            };
            if near(0, color.r) && near(1, color.g) && near(2, color.b) {
                count += 1;
            }
        }
    }
    count
}

/// Colour pixels in the band *outside* `bounds` (the outer-ring band).
pub fn band_count<A: App>(agent: &Agent<Runtime<A>>, bounds: Rect, color: Color) -> usize {
    let grown = Rect::new(
        bounds.x - 6.0,
        bounds.y - 6.0,
        bounds.width + 12.0,
        bounds.height + 12.0,
    );
    count_color(agent, grown, color).saturating_sub(count_color(agent, bounds, color))
}

/// Colour pixels on the inside perimeter band of `bounds` (a border look).
pub fn perimeter_count<A: App>(agent: &Agent<Runtime<A>>, bounds: Rect, color: Color) -> usize {
    let inner = Rect::new(
        bounds.x + 2.0,
        bounds.y + 2.0,
        (bounds.width - 4.0).max(0.0),
        (bounds.height - 4.0).max(0.0),
    );
    count_color(agent, bounds, color).saturating_sub(count_color(agent, inner, color))
}

pub fn pixel<A: App>(agent: &Agent<Runtime<A>>, x: f32, y: f32) -> Color {
    // Logical coordinates in, physical pixel out.
    let scale = agent.scale_factor();
    let surface = agent.target().surface();
    let width = surface.width() as usize;
    let px = (x * scale).floor() as usize;
    let py = (y * scale).floor() as usize;
    let at = (py * width + px) * 4;
    let pixels = surface.pixels();
    Color::rgb(
        pixels.get(at).copied().unwrap_or(0),
        pixels.get(at + 1).copied().unwrap_or(0),
        pixels.get(at + 2).copied().unwrap_or(0),
    )
}

pub fn dump<A: App>(agent: &Agent<Runtime<A>>, name: &str) {
    if let Ok(dir) = std::env::var("ZELO_P3_EVIDENCE") {
        let _ = agent.write_png(&Path::new(&dir).join(name));
    }
}

pub fn focused_label<A: App>(agent: &Agent<Runtime<A>>) -> Option<String> {
    let focused = agent.arena().focused()?;
    agent
        .arena()
        .get(focused)
        .and_then(|node| node.label.clone())
}
