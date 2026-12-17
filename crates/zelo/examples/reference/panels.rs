//! Records, Tasks, palette, and confirm-dialog views.
//! Split from `screens.rs` for the 550-line ratchet; behaviour unchanged.

use zelo::prelude::*;
use zelo_core::FontWeight;

use super::panel::TaskState;
use super::state::{
    CANCEL_DELETE, CANCEL_EXPORT, CONFIRM_DELETE, DELETE_RECORD, NARROW_WIDTH, PaletteCommand,
    ROW_HEIGHT, ReferenceApp, SORT_KIND, SORT_NAME, SORT_SIZE, START_EXPORT,
};

impl ReferenceApp {
    pub(crate) fn records_view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = self.theme();
        let width = cx.viewport.width;
        let narrow = width < NARROW_WIDTH;
        // At narrow widths view_root reserves a bottom spacer while a
        // toast is up (so the pill cannot cover these actions); shrink
        // the list by the same 56px so the column still fits its area.
        let toast_space = if narrow && self.toast.is_some() {
            56.0
        } else {
            0.0
        };
        // Measured overhead above the list (root padding, header —
        // two rows when narrow — tabs, status line, actions row):
        // the list fills the rest instead of capping at 520px and
        // leaving void under the actions (visual polish pass). The
        // container flex-grows any residual slack below the fixed
        // body (the ScrollState viewport height stays formula-exact
        // so the scrollbar thumb never clips).
        let overhead = if narrow { 222.0 } else { 192.0 };
        let list_h = (cx.viewport.height - overhead - toast_space).clamp(140.0, 4096.0);
        // One table container (H6): header (32px) + hairline divider +
        // body share `list_h`; the body is the list viewport. Round
        // the body down to whole rows so the container edge never
        // clips a row mid-glyph.
        let body_h = ((list_h - 33.0) / ROW_HEIGHT).floor().max(1.0) * ROW_HEIGHT;
        self.list.set_viewport_height(body_h);
        // Keep the scrollbar's kept state synced to the list (wheel,
        // keys and selection move the list; thumb drags and steps fold
        // back in `events.rs` — the catalog's two-way sync pattern).
        self.records_scroll
            .set_content_height(self.list.total_height());
        self.records_scroll.set_viewport_height(body_h);
        let _ = self.records_scroll.scroll_to(self.list.offset());
        let range = self.list.visible_range();
        let lead = self.list.lead_offset();

        let sort_text = match self.sort_column {
            Some(0) => {
                if self.sort_descending {
                    " · sorted by Name descending"
                } else {
                    " · sorted by Name"
                }
            }
            Some(1) => {
                if self.sort_descending {
                    " · sorted by Size descending"
                } else {
                    " · sorted by Size"
                }
            }
            Some(2) => {
                if self.sort_descending {
                    " · sorted by Kind descending"
                } else {
                    " · sorted by Kind"
                }
            }
            _ => "",
        };
        let selected_name = self
            .selected_id
            .and_then(|id| self.records.iter().find(|r| r.id == id))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "none".to_owned());

        let mut header_cells = vec![self.sort_cell(0, "Name", SORT_NAME, None)];
        header_cells.push(self.sort_cell(1, "Size", SORT_SIZE, Some(76.0)));
        if !narrow {
            header_cells.push(self.sort_cell(2, "Kind", SORT_KIND, Some(84.0)));
        }
        if self.list.is_scrollable() {
            // Reserve the scrollbar lane (H6) so the header columns
            // line up with the body rows beside the bar.
            header_cells.push(El::new().w(12.0).flex_shrink(0.0));
        }
        let header = row()
            .key("records-header")
            .h(32.0)
            .align(AlignItems::Center)
            .bg(theme.surface)
            .children(header_cells);

        let mut rows: Vec<El> = Vec::new();
        for position in range {
            let Some(record) = self.record_at(position).cloned() else {
                continue;
            };
            let selected = self.selected_id == Some(record.id);
            let bg = if selected {
                // Opaque composite of the translucent selection tint
                // over the list surface (H6): a translucent fill lets
                // the container border bleed through at both row edges
                // as a stray brighter pixel (P4 measurement).
                theme.accent_subtle.over(theme.input_bg)
            } else if position % 2 == 0 {
                theme.surface
            } else {
                theme.input_bg
            };
            // One column model shared with the header (H6, the kit
            // `table` pattern): fixed widths, per-cell 8px horizontal
            // padding, per-column alignment — header and body cells
            // are built identically.
            let mut cells = vec![
                text(record.name.clone())
                    .flex_grow(1.0)
                    .min_w(90.0)
                    .px(8.0, 0.0)
                    .font_size(theme.font_sm)
                    .fg(theme.text)
                    .center_vertical(true)
                    .text_wrap(false),
                text(format!("{}", record.size))
                    .w(76.0)
                    .px(8.0, 0.0)
                    .font_size(theme.font_sm)
                    .fg(theme.text)
                    .text_align(TextAlign::End)
                    .center_vertical(true)
                    .text_wrap(false),
            ];
            if !narrow {
                cells.push(
                    text(record.kind)
                        .w(84.0)
                        .px(8.0, 0.0)
                        .font_size(theme.font_sm)
                        .fg(theme.text_secondary)
                        .text_align(TextAlign::End)
                        .center_vertical(true)
                        .text_wrap(false),
                );
            }
            rows.push(
                row()
                    .key(record.id)
                    .role(SemanticRole::TableRow)
                    .focusable(true)
                    .checked(selected)
                    .label(format!("{} {} {}", record.name, record.size, record.kind))
                    .h(ROW_HEIGHT)
                    .align(AlignItems::Center)
                    .overflow(Overflow::Hidden)
                    .bg(bg)
                    .children(cells),
            );
        }

        // Body row: the virtualized rows beside the interactive
        // scrollbar (H6; no bar on short lists). In-flow, not an
        // overlay, so the header reserves the same 12px lane above.
        let mut body = row().key("records-body").h(body_h).child(
            col()
                .flex_grow(1.0)
                .min_w(0.0)
                .overflow(Overflow::Hidden)
                .child(col().gap(0.0).scroll_offset(lead).children(rows)),
        );
        if self.list.is_scrollable() {
            // Focusable so the thumb is reachable by Tab/AT and arrow
            // keys step it (the kit bar itself mounts unfocusable).
            body = body.child(
                scrollbar_interactive_auto(
                    &theme,
                    body_h,
                    &self.records_scroll,
                    "Records scrollbar",
                )
                .focusable(true),
            );
        }

        col()
            .key("records")
            .flex_grow(1.0)
            .min_h(0.0)
            .gap(8.0)
            .child(
                text(format!(
                    "{} records{sort_text} · selected {selected_name}",
                    self.records.len()
                ))
                .key("records-status")
                .font_size(theme.font_sm)
                .fg(theme.text_secondary),
            )
            .child(
                // One attached table container (H6): header, divider
                // and bodyRow share the border/radius surface — no
                // floating gap between header and body.
                col()
                    .key("records-list")
                    .label("Records list")
                    .h(list_h)
                    .flex_grow(1.0)
                    .min_h(0.0)
                    .overflow(Overflow::Hidden)
                    .bg(theme.input_bg)
                    .border(theme.border_hairline, theme.border)
                    .radius(theme.radius_md)
                    .child(header)
                    .child(divider(&theme))
                    .child(body),
            )
            .child(actions_row(&theme, self.selected_id.is_some(), narrow))
    }

    fn sort_cell(&self, column: usize, title: &str, action: ActionId, width: Option<f32>) -> El {
        let theme = self.theme();
        let indicator = match self.sort_column {
            Some(col) if col == column => {
                if self.sort_descending {
                    " ▼"
                } else {
                    " ▲"
                }
            }
            _ => "",
        };
        let mut cell = text(format!("{title}{indicator}"))
            .role(SemanticRole::Button)
            .focusable(true)
            .label(title)
            .key(format!("sort-{title}"))
            .action(action)
            .px(8.0, 0.0)
            .font_size(theme.font_xs)
            .font_weight(FontWeight::SemiBold)
            .fg(theme.text_secondary)
            .center_vertical(true)
            .text_wrap(false);
        if let Some(width) = width {
            cell = cell.w(width).text_align(TextAlign::End);
        } else {
            cell = cell.flex_grow(1.0).min_w(90.0);
        }
        if self.sort_column == Some(column) {
            cell = cell.description(if self.sort_descending {
                "Sorted descending"
            } else {
                "Sorted ascending"
            });
        }
        cell
    }

    pub(crate) fn tasks_view(&self, width: f32) -> El {
        let theme = self.theme();
        let Some(panel) = &self.panel else {
            return col()
                .key("tasks")
                .flex_grow(1.0)
                .child(text("No export panel.").fg(theme.text_muted));
        };
        let running = panel.state == TaskState::Running;
        let mut root = col()
            .key("tasks")
            .flex_grow(1.0)
            .min_h(0.0)
            .gap(12.0)
            .child(
                text("Export records")
                    .role(SemanticRole::Heading)
                    .font_size(theme.font_title)
                    .font_weight(FontWeight::SemiBold)
                    .fg(theme.text),
            )
            .child(
                toggle_auto(&theme, "Simulate failure", panel.simulate_failure, !running)
                    .key("fail-toggle"),
            )
            // Full available content width (H6): the root pads 16px
            // per side, so the bar runs edge to edge instead of
            // stopping at a 320px cap inside a wide window.
            .child(zelo::kit::progress_labeled(
                &theme,
                "Export progress",
                f32::from(panel.progress) / 100.0,
                (width - 32.0).max(160.0),
            ))
            .child(
                text(panel.status_text())
                    .key("task-status")
                    .font_size(theme.font_md)
                    .fg(theme.text),
            )
            .child(
                row()
                    .key("task-actions")
                    .gap(8.0)
                    .child(
                        button_auto(&theme, "Start export", ButtonVariant::Primary, !running)
                            .key("start-button")
                            .action(START_EXPORT),
                    )
                    .child(
                        button_auto(&theme, "Cancel export", ButtonVariant::Secondary, running)
                            .key("cancel-button")
                            .action(CANCEL_EXPORT),
                    ),
            );
        if let Some(error) = &panel.error {
            root = root.child(
                text(error.clone())
                    .key("task-error")
                    .font_size(theme.font_sm)
                    .fg(theme.danger),
            );
        }
        root
    }

    pub(crate) fn palette_view(&self, width: f32) -> El {
        let theme = self.theme();
        let panel_w = (width - 32.0).clamp(220.0, 520.0);
        let commands = self.palette_commands();
        let mut card = col()
            .key("palette-card")
            .w(panel_w)
            .p(16.0)
            .gap(10.0)
            .bg(theme.surface_elevated)
            .border(theme.border_hairline, theme.border)
            .radius(theme.radius_lg)
            .shadow(theme.shadow_lg)
            .child(
                self.palette_query
                    .view_auto(&theme, true)
                    .key("query")
                    .w(panel_w - 32.0),
            );
        if commands.is_empty() {
            card = card.child(
                text(format!(
                    "No command matches \"{}\"",
                    self.palette_query.text()
                ))
                .font_size(theme.font_sm)
                .fg(theme.text_muted),
            );
        } else {
            for (index, command) in commands.iter().enumerate() {
                let active = index == self.palette_active;
                card = card.child(
                    row()
                        .key(format!("palette-row-{index}"))
                        .role(SemanticRole::MenuItem)
                        .focusable(false)
                        .checked(active)
                        .label(format!("Palette: {}", command.title()))
                        .h(34.0)
                        .align(AlignItems::Center)
                        .px(10.0, 0.0)
                        .bg(if active {
                            theme.accent_subtle
                        } else {
                            Color::TRANSPARENT
                        })
                        .radius(theme.radius_sm)
                        .child(
                            text(command.title())
                                .font_size(theme.font_md)
                                .fg(theme.text),
                        ),
                );
            }
        }
        card = card.child(
            text("Arrow keys move, Enter runs, Escape closes")
                .font_size(theme.font_xs)
                .fg(theme.text_muted),
        );
        row()
            .overlay()
            .center()
            .p(12.0)
            .bg(theme.scrim_strong)
            .role(SemanticRole::Dialog)
            .label("Command palette")
            .key("palette")
            .child(card)
    }

    pub(crate) fn confirm_view(&self) -> El {
        let theme = self.theme();
        let name = self
            .selected_id
            .and_then(|id| self.records.iter().find(|r| r.id == id))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "this record".to_owned());
        let body = col().child(
            text(format!("Delete {name}? This cannot be undone."))
                .font_size(theme.font_md)
                .fg(theme.text),
        );
        let actions = row()
            .gap(8.0)
            .child(
                button_auto(&theme, "Cancel", ButtonVariant::Secondary, true)
                    .key("cancel-delete")
                    .action(CANCEL_DELETE),
            )
            .child(
                button_auto(&theme, "Delete", ButtonVariant::Primary, true)
                    .key("confirm-delete")
                    .action(CONFIRM_DELETE),
            );
        dialog(&theme, "Delete record?", body, actions)
    }
}

/// Records action row. The keyboard hint drops out below
/// `NARROW_WIDTH` (Phase 7 review): at 320px the one-line hint clipped
/// at the right edge next to the Delete button.
fn actions_row(theme: &Theme, can_delete: bool, narrow: bool) -> El {
    let mut row = row()
        .key("records-actions")
        .gap(8.0)
        .align(AlignItems::Center)
        .child(
            button_auto(
                theme,
                "Delete selected",
                ButtonVariant::Secondary,
                can_delete,
            )
            .key("delete-button")
            .action(DELETE_RECORD),
        );
    if !narrow {
        row = row.child(
            text("Arrow keys move selection")
                .font_size(theme.font_xs)
                .fg(theme.text_muted),
        );
    }
    row
}

/// Palette command lookup by its row label ("Palette: {title}").
#[must_use]
pub fn palette_command_for_label(label: &str) -> Option<PaletteCommand> {
    let title = label.strip_prefix("Palette: ")?;
    super::state::palette_commands("")
        .into_iter()
        .find(|command| command.title() == title)
}
