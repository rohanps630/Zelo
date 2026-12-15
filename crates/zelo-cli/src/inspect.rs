//! `zelo inspect <topic>` — small read-only inspection dumps
//! (Phase 10, B4). Every topic mounts one catalog page on the real
//! headless runtime (the same Agent `zelo check` drives), settles
//! it, and prints a JSON object. Nothing is mutated beyond that
//! throwaway session.

use std::collections::BTreeMap;
use std::time::Instant;

use serde_json::{Value, json};
use zelo::app::{ErrorCode, Runtime};
use zelo::catalog::{Catalog, PageId};
use zelo_core::{Color, Rect, Size};
use zelo_harness::{
    Agent, InvariantViolation, check_invariants_located, dump_semantic_json, report_json,
};
use zelo_kit::Theme;

use crate::manifest;

/// Inspection topics (`zelo inspect <topic>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Topic {
    Tree,
    Layout,
    Paint,
    Focus,
    A11y,
    Theme,
    Frame,
    Cache,
    Manifest,
}

const INSPECT_VIEWPORT: Size = Size::new(1280.0, 800.0);
const FRAME_SAMPLES: u32 = 10;

/// Resolves a `--page` title argument (case-insensitive, via
/// `PageId::from_title`); `None` means the Overview page.
fn resolve_page(title: Option<&str>) -> Result<PageId, String> {
    match title {
        None => Ok(PageId::Overview),
        Some(title) => PageId::from_title(title).ok_or_else(|| {
            let valid: Vec<&str> = PageId::ALL.iter().map(|page| page.title()).collect();
            format!(
                "unknown catalog page {title:?}; valid titles: {}",
                valid.join(", ")
            )
        }),
    }
}

fn settle_agent(page: PageId, dpr: f32) -> Result<Agent<Runtime<Catalog>>, String> {
    if !dpr.is_finite() || dpr <= 0.0 {
        return Err(format!(
            "[{}] {} (got {dpr})",
            ErrorCode::BadScaleFactor.code(),
            ErrorCode::BadScaleFactor.message()
        ));
    }
    let mut agent = Agent::new(
        Runtime::new(Catalog::with_page(page, true), INSPECT_VIEWPORT),
        dpr,
    );
    agent
        .wait_until_quiescent(8)
        .map_err(|error| error.to_string())?;
    Ok(agent)
}

fn tree_payload(agent: &Agent<Runtime<Catalog>>, page: PageId) -> Value {
    let arena = agent.arena();
    let mut roles: BTreeMap<String, usize> = BTreeMap::new();
    let mut focusable = 0usize;
    let mut visible = 0usize;
    let mut labels: Vec<String> = Vec::new();
    for (_, node) in arena.iter() {
        *roles.entry(format!("{:?}", node.role)).or_insert(0) += 1;
        if node.focusable {
            focusable += 1;
        }
        if node.visible {
            visible += 1;
        }
        if labels.len() < 20
            && let Some(label) = &node.label
        {
            labels.push(label.clone());
        }
    }
    // Max depth by iterative walk from the root (arena-capped at 512).
    let mut max_depth = 0u32;
    if let Some(root) = arena.root() {
        let mut stack: Vec<(zelo_core::NodeId, u32)> = vec![(root, 0)];
        while let Some((id, depth)) = stack.pop() {
            max_depth = max_depth.max(depth);
            if let Some(node) = arena.get(id) {
                for child in &node.children {
                    stack.push((*child, depth + 1));
                }
            }
        }
    }
    json!({
        "topic": "tree",
        "page": page.title(),
        "nodes": arena.len(),
        "visible_nodes": visible,
        "focusable_nodes": focusable,
        "max_depth": max_depth,
        "roles": roles,
        "labels_sample": labels,
    })
}

fn layout_payload(agent: &Agent<Runtime<Catalog>>, page: PageId) -> Value {
    let viewport = Rect::new(0.0, 0.0, INSPECT_VIEWPORT.width, INSPECT_VIEWPORT.height);
    let located = check_invariants_located(agent.arena(), viewport);
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for entry in &located {
        let kind = match &entry.violation {
            InvariantViolation::ZeroSizedVisible { .. } => "zero_sized_visible",
            InvariantViolation::OffscreenFocus { .. } => "offscreen_focus",
            InvariantViolation::OverlappingInteractiveTargets { .. } => {
                "overlapping_interactive_targets"
            }
            InvariantViolation::ClippedByParent { .. } => "clipped_by_parent",
            InvariantViolation::LowContrast { .. } => "low_contrast",
            InvariantViolation::TextOverflow { .. } => "text_overflow",
        };
        *by_kind.entry(kind.to_owned()).or_insert(0) += 1;
    }
    json!({
        "topic": "layout",
        "page": page.title(),
        "nodes": agent.arena().len(),
        "violations": located.len(),
        "violations_by_kind": by_kind,
        "diagnostics": serde_json::from_str(&report_json(&located, 0)).unwrap_or_default(),
    })
}

fn paint_payload(agent: &Agent<Runtime<Catalog>>, page: PageId, dpr: f32) -> Value {
    // Re-emit the settled tree into a throwaway PaintArena and count
    // command kinds — the same read-only emission the renderer does.
    let arena = agent.arena();
    let mut paint = zelo::paint::PaintArena::new();
    let mut commands = 0usize;
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(root) = arena.root() {
        let mut list = paint.begin_frame(dpr.max(1.0));
        let mut dirty = zelo::paint::DirtyRegions::new();
        zelo::paint::emit_arena(arena, root, &mut list, &mut dirty);
        for command in list.commands() {
            commands += 1;
            *by_kind
                .entry(
                    format!("{command:?}")
                        .chars()
                        .take_while(|c| *c != '(' && *c != '{')
                        .collect::<String>()
                        .trim()
                        .to_owned(),
                )
                .or_insert(0) += 1;
        }
    }
    json!({
        "topic": "paint",
        "page": page.title(),
        "commands": commands,
        "commands_by_kind": by_kind,
    })
}

fn focus_payload(agent: &Agent<Runtime<Catalog>>, page: PageId) -> Value {
    let arena = agent.arena();
    let focusable = arena.iter().filter(|(_, node)| node.focusable).count();
    let focused = arena.focused().and_then(|id| arena.get(id)).map(|node| {
        json!({
            "label": node.label,
            "role": format!("{:?}", node.role),
            "key": node.key.as_ref().map(|k| format!("{k:?}")),
            "at": node.source().map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column())),
        })
    });
    json!({
        "topic": "focus",
        "page": page.title(),
        "focusable_nodes": focusable,
        "focused": focused,
    })
}

fn a11y_payload(agent: &Agent<Runtime<Catalog>>, page: PageId) -> Value {
    let dumped = dump_semantic_json(agent.arena()).unwrap_or_default();
    let nodes: Vec<Value> = serde_json::from_str(&dumped).unwrap_or_default();
    let count_true = |field: &str| {
        nodes
            .iter()
            .filter(|node| node.get(field) == Some(&Value::Bool(true)))
            .count()
    };
    let mut roles: BTreeMap<String, usize> = BTreeMap::new();
    for node in &nodes {
        if let Some(role) = node.get("role").and_then(Value::as_str) {
            *roles.entry(role.to_owned()).or_insert(0) += 1;
        }
    }
    json!({
        "topic": "a11y",
        "page": page.title(),
        "semantic_nodes": nodes.len(),
        "roles": roles,
        "checked": count_true("checked"),
        "numeric": nodes.iter().filter(|n| !n.get("numeric_value").is_none_or(Value::is_null)).count(),
        "expanded_true": count_true("expanded"),
        "disabled": count_true("disabled"),
        "invalid": count_true("invalid"),
        "required": count_true("required"),
        "focused_nodes": count_true("focused"),
    })
}

fn color_json(color: Color) -> Value {
    json!({ "r": color.r, "g": color.g, "b": color.b, "a": color.a })
}

fn theme_payload() -> Value {
    let dark = Theme::dark();
    let light = Theme::light();
    let one = |theme: &Theme| {
        json!({
            "bg": color_json(theme.bg),
            "surface": color_json(theme.surface),
            "text": color_json(theme.text),
            "accent": color_json(theme.accent),
            "border": color_json(theme.border),
            "focus_ring": color_json(theme.focus_ring),
            "danger": color_json(theme.danger),
            "space_xs": theme.space_xs,
            "space_sm": theme.space_sm,
            "space_md": theme.space_md,
            "space_lg": theme.space_lg,
            "space_xl": theme.space_xl,
            "space_2xl": theme.space_2xl,
            "font_xs": theme.font_xs,
            "font_sm": theme.font_sm,
            "font_md": theme.font_md,
            "font_lg": theme.font_lg,
            "font_title": theme.font_title,
            "font_heading": theme.font_heading,
            "radius_sm": theme.radius_sm,
            "radius_md": theme.radius_md,
            "radius_lg": theme.radius_lg,
            "radius_full": theme.radius_full,
            "border_hairline": theme.border_hairline,
            "border_thick": theme.border_thick,
        })
    };
    json!({
        "topic": "theme",
        "dark": one(&dark),
        "light": one(&light),
    })
}

fn frame_payload(agent: &mut Agent<Runtime<Catalog>>, page: PageId, dpr: f32) -> Value {
    let start = Instant::now();
    for _ in 0..FRAME_SAMPLES {
        let _ = agent.frame();
    }
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    json!({
        "topic": "frame",
        "page": page.title(),
        "dpr": dpr,
        "frames_timed": FRAME_SAMPLES,
        "total_ms": elapsed_ms,
        "avg_ms_per_frame": elapsed_ms / f64::from(FRAME_SAMPLES),
    })
}

fn cache_payload(agent: &Agent<Runtime<Catalog>>, page: PageId) -> Value {
    let resources = agent.target().renderer().resources();
    json!({
        "topic": "cache",
        "page": page.title(),
        "arena_nodes": agent.arena().len(),
        "cached_path_masks": resources.cached_path_masks(),
        "images_uploaded": resources.images().len(),
        "paths_registered": resources.paths().len(),
    })
}

/// Runs one inspection topic and prints its JSON payload.
pub fn run_inspect(
    topic: Topic,
    page_title: Option<&str>,
    dpr: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    if topic == Topic::Manifest {
        // Same document as `zelo manifest` (validated there).
        return manifest::run_manifest();
    }
    if topic == Topic::Theme {
        println!("{}", theme_payload());
        return Ok(());
    }
    let page = resolve_page(page_title).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let mut agent =
        settle_agent(page, dpr).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let payload = match topic {
        Topic::Tree => tree_payload(&agent, page),
        Topic::Layout => layout_payload(&agent, page),
        Topic::Paint => paint_payload(&agent, page, dpr),
        Topic::Focus => focus_payload(&agent, page),
        Topic::A11y => a11y_payload(&agent, page),
        Topic::Frame => frame_payload(&mut agent, page, dpr),
        Topic::Cache => cache_payload(&agent, page),
        // Handled above (early return); kept total without panicking.
        Topic::Theme | Topic::Manifest => theme_payload(),
    };
    println!("{payload}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_resolution_accepts_titles_and_rejects_unknown() {
        assert_eq!(resolve_page(None), Ok(PageId::Overview));
        assert_eq!(resolve_page(Some("Button")), Ok(PageId::Button));
        assert_eq!(resolve_page(Some("button")), Ok(PageId::Button));
        let err = resolve_page(Some("No Such Page"));
        assert!(err.is_err(), "unknown pages must be rejected");
        let text = match err {
            Ok(_) => String::new(),
            Err(message) => message,
        };
        assert!(text.contains("unknown catalog page"));
        assert!(text.contains("Button"), "error lists valid titles");
    }

    #[test]
    fn bad_dpr_is_rejected_with_its_code() {
        let err = settle_agent(PageId::Overview, 0.0);
        assert!(err.is_err());
        let text = err.err().unwrap_or_default();
        assert!(text.contains("ZELO-007"), "got {text}");
    }

    #[test]
    fn tree_and_focus_payloads_describe_the_overview_page() {
        let agent = settle_agent(PageId::Overview, 1.5);
        assert!(agent.is_ok(), "overview settles: {agent:?}");
        let Ok(agent) = agent else { return };
        let tree = tree_payload(&agent, PageId::Overview);
        assert_eq!(tree.get("topic"), Some(&json!("tree")));
        let nodes = tree.get("nodes").and_then(Value::as_u64).unwrap_or(0);
        assert!(nodes > 10, "overview mounts nodes, got {nodes}");
        let roles = tree.get("roles");
        assert!(
            roles.is_some_and(|r| r.get("Container").is_some()),
            "roles histogram carries Container: {roles:?}"
        );
        let focus = focus_payload(&agent, PageId::Overview);
        let focusable = focus
            .get("focusable_nodes")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        assert!(focusable > 0, "overview has focusable controls");
    }

    #[test]
    fn theme_payload_carries_both_schemes() {
        let payload = theme_payload();
        assert_eq!(payload.get("topic"), Some(&json!("theme")));
        for scheme in ["dark", "light"] {
            let theme = payload.get(scheme);
            assert!(theme.is_some_and(|t| t.get("accent").is_some()), "{scheme}");
            assert!(
                theme.is_some_and(|t| t.get("space_md").is_some()),
                "{scheme}"
            );
            assert!(
                theme.is_some_and(|t| t.get("bg").is_some_and(|c| c.get("r").is_some())),
                "{scheme}"
            );
        }
    }
}
