//! Deep-tree layout on a large-stack worker (T10c): taffy's own layout
//! recursion overflows a 2 MiB debug stack well before the planner's
//! depth cap, and `TaffyTree` is not `Send`, so the tree cannot move to
//! a worker thread. Instead the arena is snapshotted into owned `Send`
//! data, the worker rebuilds an equivalent taffy tree and computes
//! there, and the resulting bounds are written back by the caller.

use rustc_hash::FxHashMap;
use taffy::geometry::Size as TaffySize;
use taffy::{AvailableSpace, LayoutInput, LayoutOutput, TaffyTree, compute_leaf_layout};

use super::Direction;
use super::convert::{leaf_output, resolve_direction, root_style, to_taffy_style};
use super::engine::{finite_coordinate, finite_length};
use crate::arena::{Arena, Node, NodeId};
use crate::geometry::{Rect, Size};
use crate::text::{
    FontFamily, FontStyle, FontWeight, MeasureSpec, TextMeasure, TextOverflow, TextSpan, TextStyle,
};

/// Owned per-node snapshot crossing to the worker thread. Every field that
/// affects text measurement must be carried here: the worker cannot read the
/// arena, so a dropped field silently changes geometry past the depth cap.
struct Snapshot {
    id: NodeId,
    direction: Direction,
    layout: crate::layout::LayoutStyle,
    visible: bool,
    text: Option<String>,
    font_size: f32,
    font_weight: FontWeight,
    font_family: FontFamily,
    font_style: FontStyle,
    tabular_nums: bool,
    line_height: Option<f32>,
    letter_spacing: Option<f32>,
    text_overflow: Option<TextOverflow>,
    spans: Vec<TextSpan>,
    wrap: bool,
    children: Vec<NodeId>,
}

/// Runs one full layout of the (deep) tree under `root` on a scoped
/// worker thread with a large stack, returning `(id, bounds, measured)`
/// per node in walk order. Errors are strings for `record_error`.
pub(super) fn run_deep_layout(
    arena: &Arena,
    root: NodeId,
    viewport: Size,
    measure: &mut dyn TextMeasure,
) -> Result<Vec<(NodeId, Rect, Option<Size>)>, String> {
    let mut nodes: Vec<Snapshot> = Vec::new();
    let mut stack = vec![(root, resolve_direction(arena, root))];
    while let Some((id, direction)) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        let effective = if node.layout.text_direction == Direction::Inherit {
            direction
        } else {
            node.layout.text_direction
        };
        nodes.push(Snapshot {
            id,
            direction: effective,
            layout: node.layout.clone(),
            visible: node.visible,
            text: node.text.clone(),
            font_size: node.font_size,
            font_weight: node.font_weight,
            font_family: node.font_family,
            font_style: node.font_style,
            tabular_nums: node.tabular_nums,
            line_height: node.line_height,
            letter_spacing: node.letter_spacing,
            text_overflow: node.text_overflow,
            spans: node.text_spans.iter().copied().collect(),
            wrap: node.wrap,
            children: node.children.iter().copied().collect(),
        });
        for &child in node.children.iter().rev() {
            stack.push((child, effective));
        }
    }
    if nodes.is_empty() {
        return Err("deep layout: empty snapshot".to_owned());
    }
    std::thread::scope(|scope| {
        let spawned = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(scope, move || {
                compute_snapshot(nodes, root, viewport, measure)
            });
        match spawned {
            Ok(handle) => match handle.join() {
                Ok(result) => result,
                Err(_) => Err("deep layout worker panicked".to_owned()),
            },
            Err(error) => Err(format!("deep layout spawn failed: {error}")),
        }
    })
}

fn compute_snapshot(
    nodes: Vec<Snapshot>,
    root: NodeId,
    viewport: Size,
    measure: &mut dyn TextMeasure,
) -> Result<Vec<(NodeId, Rect, Option<Size>)>, String> {
    let by_id: FxHashMap<NodeId, usize> = nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id, index))
        .collect();
    let mut tree: TaffyTree<NodeId> = TaffyTree::new();
    tree.disable_rounding();
    let mut handles: FxHashMap<NodeId, taffy::NodeId> = FxHashMap::default();

    // Post-order build, mirroring `LayoutEngine::rebuild`.
    let root_index = *by_id
        .get(&root)
        .ok_or_else(|| "deep layout: root missing from snapshot".to_owned())?;
    let mut stack = vec![(root_index, false)];
    while let Some((index, expanded)) = stack.pop() {
        let node = &nodes[index];
        if handles.contains_key(&node.id) {
            continue;
        }
        if !expanded {
            stack.push((index, true));
            for &child in node.children.iter().rev() {
                if let Some(&child_index) = by_id.get(&child) {
                    stack.push((child_index, false));
                }
            }
            continue;
        }
        let style = if node.id == root {
            let root_node = Node {
                layout: node.layout.clone(),
                visible: node.visible,
                ..Node::default()
            };
            root_style(&root_node, viewport)
        } else {
            to_taffy_style(&node.layout, node.visible, node.direction)
        };
        let children: Vec<taffy::NodeId> = node
            .children
            .iter()
            .filter_map(|child| handles.get(child).copied())
            .collect();
        let created = if !children.is_empty() {
            tree.new_with_children(style, &children)
        } else {
            tree.new_leaf_with_context(style, node.id)
        };
        let backend = created.map_err(|error| format!("deep layout build: {error:?}"))?;
        handles.insert(node.id, backend);
    }
    let backend_root = *handles
        .get(&root)
        .ok_or_else(|| "deep layout: root handle missing".to_owned())?;

    let mut measured: FxHashMap<NodeId, Size> = FxHashMap::default();
    let available = TaffySize {
        width: AvailableSpace::Definite(viewport.width),
        height: AvailableSpace::Definite(viewport.height),
    };
    let measure_fn = |input: LayoutInput,
                      _node: taffy::NodeId,
                      context: Option<&mut NodeId>,
                      style: &taffy::Style|
     -> LayoutOutput {
        let Some(context) = context else {
            return leaf_output(input, style);
        };
        let id = *context;
        let Some(&index) = by_id.get(&id) else {
            return leaf_output(input, style);
        };
        let node = &nodes[index];
        let Some(text) = node.text.as_deref() else {
            return leaf_output(input, style);
        };
        let available_width = input
            .known_dimensions
            .width
            .or(match input.available_space.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
            });
        // Mirror `LayoutEngine`'s shallow leaf measure exactly (including
        // overflow-gated width and the full text style): otherwise the same
        // leaf changes bounds at the depth-96 worker threshold.
        let max_width = if node.wrap || node.text_overflow.is_some() {
            available_width
        } else {
            None
        };
        let size = measure.measure_text_full(
            text,
            node.font_size,
            max_width,
            MeasureSpec {
                weight: node.font_weight,
                family: node.font_family,
                font_style: node.font_style,
                tabular_nums: node.tabular_nums,
                spans: &node.spans,
                style: TextStyle {
                    line_height: node.line_height,
                    letter_spacing: node.letter_spacing,
                    overflow: node.text_overflow,
                },
            },
        );
        measured.insert(id, size);
        let content = TaffySize {
            width: size.width.max(0.0),
            height: size.height.max(0.0),
        };
        compute_leaf_layout(
            input,
            style,
            |_calc, _basis| 0.0,
            move |_known, _available| content,
        )
    };
    tree.compute_layout_with_measure(backend_root, available, measure_fn)
        .map_err(|error| format!("deep layout compute: {error:?}"))?;

    // Collect absolute bounds (mirrors `LayoutEngine::write_back`).
    let mut out: Vec<(NodeId, Rect, Option<Size>)> = Vec::with_capacity(nodes.len());
    let mut walk = vec![(root, 0.0_f32, 0.0_f32)];
    while let Some((id, parent_x, parent_y)) = walk.pop() {
        let Some(&backend) = handles.get(&id) else {
            continue;
        };
        let layout = tree
            .layout(backend)
            .map_err(|error| format!("deep layout readback: {error:?}"))?;
        let bounds = Rect::new(
            finite_coordinate(parent_x + layout.location.x),
            finite_coordinate(parent_y + layout.location.y),
            finite_length(layout.size.width),
            finite_length(layout.size.height),
        );
        let size = measured.get(&id).copied();
        out.push((id, bounds, size));
        if let Some(&index) = by_id.get(&id) {
            for &child in nodes[index].children.iter().rev() {
                walk.push((child, bounds.x, bounds.y));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "deep_tests.rs"]
mod tests;
