//! Recipe: reordering a keyed list — drag by pointer (live move) plus an
//! Alt+Up/Down alternative on the selected row. See `recipe_reorder_list` example in Cargo.
use std::process::ExitCode;
use zelo::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub label: String,
}
#[derive(Debug)]
pub struct ReorderApp {
    pub items: Vec<Row>,
    pub selected: Option<u64>,
    drag_id: Option<u64>,
}
impl ReorderApp {
    #[must_use]
    pub fn new() -> Self {
        let labels = ["Alpha", "Bravo", "Charlie", "Delta"];
        let items = labels
            .iter()
            .enumerate()
            .map(|(i, label)| Row {
                id: i as u64 + 1,
                label: (*label).to_owned(),
            })
            .collect();
        Self {
            items,
            selected: None,
            drag_id: None,
        }
    }
    fn row_key(id: u64) -> NodeKey {
        NodeKey::path(&["root", "rows", &id.to_string()])
    }
    fn rects(&self, cx: &Cx<'_>) -> Vec<Rect> {
        self.items
            .iter()
            .filter_map(|row| {
                let key = Self::row_key(row.id);
                cx.arena
                    .iter()
                    .find(|(_, n)| n.key == Some(key))
                    .map(|(_, n)| n.bounds)
            })
            .collect()
    }
    fn hit_index(&self, cx: &Cx<'_>, position: Point) -> Option<usize> {
        self.rects(cx).iter().position(|b| b.contains(position))
    }
    fn drag_target(&self, cx: &Cx<'_>, position: Point) -> Option<usize> {
        let rects = self.rects(cx);
        let top = rects.first()?.y;
        let pitch = (rects.get(1).map_or(top + 40.0, |b| b.y) - top).max(1.0);
        Some(((position.y - top) / pitch.max(1.0)).floor().max(0.0) as usize)
    }
    fn move_to(&mut self, id: u64, target: usize) -> bool {
        let Some(from) = self.items.iter().position(|r| r.id == id) else {
            return false;
        };
        let target = target.min(self.items.len() - 1);
        let row = self.items.remove(from);
        self.items.insert(target, row);
        from != target
    }
    fn step_selected(&mut self, delta: i32) -> Update {
        let Some(at) = self
            .selected
            .and_then(|id| self.items.iter().position(|r| r.id == id))
        else {
            return Update::None;
        };
        let target = (at as i32 + delta).clamp(0, self.items.len() as i32 - 1);
        let id = self.items[at].id;
        if self.move_to(id, target as usize) {
            Update::Rebuild
        } else {
            Update::None
        }
    }
}
impl Default for ReorderApp {
    fn default() -> Self {
        Self::new()
    }
}
impl App for ReorderApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let mut list = col().key("rows").gap(4.0);
        for item in &self.items {
            let fill = if self.selected == Some(item.id) {
                theme.surface_hover
            } else {
                theme.surface
            };
            list = list.child(
                row()
                    .key(item.id.to_string())
                    .h(36.0)
                    .bg(fill)
                    .radius(theme.radius_sm)
                    .align(zelo_core::AlignItems::Center)
                    .child(text(item.label.clone()).fg(theme.text)),
            );
        }
        col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text("Drag to reorder, or Alt+Up/Down")
                    .font_size(theme.font_lg)
                    .fg(theme.text),
                list,
            ])
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        match event {
            AppEvent::PointerDown { position, .. } => {
                if let Some(index) = self.hit_index(cx, position) {
                    self.selected = Some(self.items[index].id);
                    self.drag_id = self.selected;
                    return Update::Rebuild;
                }
                Update::None
            }
            AppEvent::PointerMoved(position) => {
                let pair = (self.drag_id, self.drag_target(cx, position));
                match pair {
                    (Some(id), Some(target)) if self.move_to(id, target) => Update::Rebuild,
                    _ => Update::None,
                }
            }
            AppEvent::PointerUp { .. } => {
                self.drag_id = None;
                Update::None
            }
            AppEvent::KeyDown { key } if key.modifiers.alt => match key.key {
                Key::ArrowDown => self.step_selected(1),
                Key::ArrowUp => self.step_selected(-1),
                _ => Update::None,
            },
            _ => Update::None,
        }
    }
}
/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Reorder list").size(480.0, 360.0);
    if let Err(error) = run(options, ReorderApp::new()) {
        eprintln!("reorder example error: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
