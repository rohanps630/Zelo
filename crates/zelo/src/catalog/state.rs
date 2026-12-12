//! Navigation, activation, and overlay bookkeeping for the catalog.
//!
//! One reducer folds every control label into catalog state, so the pointer,
//! `Enter`/`Space`, and an `AccessKit` click all run exactly the same code. The
//! overlay helpers keep the `OverlayHost` stack and the catalog's own open flags
//! in step, which is what makes `Escape` and click-outside agree.

use zelo_core::{Arena, ImageFit, NodeKey};
use zelo_kit::{OverlayKind, SortOrder};

use super::page::PageId;
use super::{Catalog, SCROLL_ROW_H, SCROLL_ROWS, labels, rebuild_if};
use crate::app::{Cx, Update};

impl Catalog {
    pub(super) fn show_toast(&mut self, message: &str) {
        if self.toast.is_none() {
            self.overlays.open_toast();
        }
        self.toast = Some(message.to_owned());
    }

    /// Folds a control label into the catalog state.
    pub(super) fn activate_label(&mut self, label: &str, cx: &mut Cx<'_>) -> Update {
        // Any activation may change preview props (or the page); re-arm
        // the a11y panel recompute when a template page is mounted.
        if self.a11y.query.is_some() {
            self.a11y.arm();
        }
        // The code panel's Copy: put the current snippet on the clipboard
        // the platform module promises (system native, in-app on web).
        if label == super::platform::copy_label() {
            let snippet = self.copy_snippet.clone();
            match cx.clipboard.set(&snippet) {
                Ok(()) => self.show_toast(super::platform::clipboard_note()),
                Err(error) => {
                    self.show_toast(&format!("Clipboard unavailable: {error}"));
                }
            }
            return Update::Rebuild;
        }
        // Top-bar search trigger: same door as Primary+K.
        if label == labels::OPEN_PALETTE && !self.palette_open {
            self.palette_open = true;
            self.palette_active = 0;
            self.pending_palette_focus = true;
            return Update::Rebuild;
        }
        // The Button preview itself: one activation path for every variant.
        if label == self.button_preview_label() {
            self.clicks = self.clicks.saturating_add(1);
            return Update::Rebuild;
        }
        if let Some(title) = label.strip_prefix(super::palette::ROW_PREFIX)
            && let Some(page) = PageId::from_title(title)
        {
            self.palette_open = false;
            return rebuild_if(self.open_page(page));
        }
        if let Some(page) = PageId::from_title(label) {
            return rebuild_if(self.open_page(page));
        }
        if let Some(page) = label
            .strip_prefix(labels::OPEN_PREFIX)
            .and_then(PageId::from_title)
        {
            return rebuild_if(self.open_page(page));
        }
        if matches!(label, labels::THEME_DARK | labels::THEME_LIGHT) {
            self.dark = !self.dark;
            // J6: an explicit choice overrides the OS theme from here on.
            self.theme_override = Some(self.dark);
            return Update::Rebuild;
        }
        // Playground controls on template pages: page-gated so the same
        // visible label can mean different props on different pages.
        if let Some(update) = self.activate_playground(label) {
            return update;
        }
        match label {
            "Save settings" => {
                let min_name = zelo_kit::min_len(2);
                let name_rules: Vec<&dyn Fn(&str) -> zelo_kit::FieldResult> =
                    vec![&zelo_kit::required, &min_name];
                self.ov_name_err = zelo_kit::first_error(self.ov_name.text(), &name_rules);
                let email_rules: [&dyn Fn(&str) -> zelo_kit::FieldResult; 2] =
                    [&zelo_kit::required, &zelo_kit::email_basic];
                self.ov_email_err = zelo_kit::first_error(self.ov_email.text(), &email_rules);
                if self.ov_name_err.is_some() {
                    super::util::focus_label(cx, "Full name");
                } else if self.ov_email_err.is_some() {
                    super::util::focus_label(cx, "Email");
                } else {
                    self.show_toast("Settings saved");
                }
                // Same fallthrough trap as the overlay arms below.
                return Update::Rebuild;
            }
            // Phase 6 (AX spot check): these arms must return the rebuild,
            // not fall through to `Update::None` below — the pointer path
            // masked the missing rebuild (its press queued one), but an
            // AccessKit Click toggled the state with no frame ever
            // rebuilding to show it (the drawer never appeared via AX).
            labels::OPEN_POPOVER => return rebuild_if(self.popover.toggle()),
            labels::CLOSE_POPOVER => return rebuild_if(self.popover.close()),
            labels::OPEN_DRAWER => return rebuild_if(self.drawer.toggle()),
            labels::CLOSE_DRAWER => return rebuild_if(self.drawer.close()),
            labels::OPEN_CONTEXT => {
                let point = if self.context_anchor.is_empty() {
                    // No recorded press yet: anchor under the sidebar target
                    // area (the playground button itself is on stage).
                    cx.bounds_of(labels::CONTEXT_TARGET)
                        .map_or(zelo_core::Point::new(80.0, 200.0), |rect| {
                            zelo_core::Point::new(rect.x, rect.bottom() + 4.0)
                        })
                } else {
                    zelo_core::Point::new(self.context_anchor.x, self.context_anchor.bottom() + 4.0)
                };
                return rebuild_if(self.context_menu.open_at(point));
            }
            _ => {}
        }
        // An option row chooses a value; the trigger (placeholder or the chosen
        // value) opens and closes the panel.
        if self.select_open && labels::SELECT_OPTIONS.contains(&label) {
            self.selected_option = labels::SELECT_OPTIONS
                .iter()
                .position(|option| *option == label);
            self.select_open = false;
            if self.overlays.top_kind() == Some(OverlayKind::Menu) {
                let _ = self.overlays.close_top_restoring(&mut *cx.arena);
            }
            return Update::Rebuild;
        }
        let chosen = self
            .selected_option
            .is_some_and(|index| labels::SELECT_OPTIONS[index] == label);
        if label == labels::SELECT_PLACEHOLDER || chosen {
            self.select_open = !self.select_open;
            return rebuild_if(self.toggle_menu_overlay(
                self.select_open,
                (!self.select_open).then_some(OverlayKind::Menu),
                cx.focused_key(),
                &mut *cx.arena,
            ));
        }
        // Stateful page: accordion/collapsible headers are `Section {title}`.
        if let Some(title) = label.strip_prefix("Section ") {
            match title {
                "More details" => {
                    return rebuild_if(self.stateful_collapsible.toggle());
                }
                // Phase 5 (F2): the template's collapsed Developer info.
                "Developer info" => return rebuild_if(self.a11y.dev_info.toggle()),
                "Shipping" => return rebuild_if(self.stateful_accordion.toggle(0)),
                "Returns" => return rebuild_if(self.stateful_accordion.toggle(1)),
                _ => {}
            }
        }
        // Stateful combobox: the field (placeholder or chosen value) toggles
        // the popup; an option row while open chooses and closes.
        if label == labels::STATEFUL_COMBO_PLACEHOLDER
            || labels::STATEFUL_COMBO_OPTIONS.contains(&label)
        {
            if self.stateful_combobox.is_open()
                && let Some(index) = labels::STATEFUL_COMBO_OPTIONS
                    .iter()
                    .position(|option| *option == label)
            {
                return rebuild_if(self.stateful_combobox.choose(index));
            }
            return rebuild_if(self.stateful_combobox.toggle());
        }
        // Stateful number-input steppers: `{label} increase|decrease`.
        if let Some(rest) = label.strip_prefix(labels::STATEFUL_NUMBER) {
            let direction = match rest {
                " increase" => 1,
                " decrease" => -1,
                _ => 0,
            };
            if direction != 0 {
                let changed = self.stateful_number.step_by(direction);
                let value = self.stateful_number.value();
                self.stateful_number_edit.set_text(if value.fract() == 0.0 {
                    format!("{}", value as i64)
                } else {
                    format!("{value}")
                });
                return rebuild_if(changed);
            }
        }
        // Stateful tree rows toggle branch expansion by label path.
        if let Some(path) =
            super::pages::data::find_tree_path(&super::pages::data::tree_roots(), label)
        {
            return rebuild_if(self.stateful_tree.toggle(&path));
        }
        match label {
            labels::COMPONENTS => {
                self.sidebar_open = !self.sidebar_open;
            }
            labels::BACK => {
                return rebuild_if(self.go_back());
            }
            labels::FORWARD => {
                return rebuild_if(self.go_forward());
            }
            "Primary" | "Secondary" | "Ghost" => {
                if let Some(index) = super::BUTTON_VARIANT_NAMES
                    .iter()
                    .position(|name| *name == label)
                {
                    self.btn_variant = index;
                }
                self.clicks = self.clicks.saturating_add(1);
                self.show_toast(label);
            }
            labels::DISABLED_PREVIEW => {
                self.btn_disabled = !self.btn_disabled;
            }
            "Toggle" => self.toggle_on = !self.toggle_on,
            "Switch" => {
                self.switch_on = !self.switch_on;
                self.switch_spring
                    .set_target(if self.switch_on { 1.0 } else { 0.0 });
            }
            "Checkbox" => self.checked = !self.checked,
            // The radio labels mirror `labels::RADIOS`; a const cannot be a pattern.
            "Radio A" => self.radio = 0,
            "Radio B" => self.radio = 1,
            "Radio C" => self.radio = 2,
            "Less" => self.progress = (self.progress - 0.1).clamp(0.0, 1.0),
            "More" => self.progress = (self.progress + 0.1).clamp(0.0, 1.0),
            "Reset" => self.progress = 0.62,
            "Contain" => self.image_fit = ImageFit::Contain,
            "Cover" => self.image_fit = ImageFit::Cover,
            "Fill" => self.image_fit = ImageFit::Fill,
            labels::SLIDER => self.slider = 0.5,
            labels::STATEFUL_RANGE => {
                let middle = (self.stateful_range.min() + self.stateful_range.max()) / 2.0;
                let _ = self.stateful_range.set(middle);
            }
            labels::OPEN_DIALOG => {
                self.dialog_open = true;
                if let Some(trigger) = cx.focused_key() {
                    self.overlays.open_dialog_for(trigger);
                } else {
                    self.overlays.open_dialog();
                }
            }
            labels::CANCEL | labels::CONFIRM => {
                if self.dialog_open {
                    self.dialog_open = false;
                    let _ = self.overlays.close_top_restoring(&mut *cx.arena);
                }
                if label == labels::CONFIRM {
                    self.show_toast("Confirmed");
                }
            }
            labels::SHOW_TOAST => {
                let message = self.pg_toast.text().trim().to_owned();
                self.show_toast(if message.is_empty() {
                    "Saved to library"
                } else {
                    &message
                });
            }
            labels::DISMISS_TOAST => {
                if self.toast.take().is_some() {
                    let _ = self.overlays.close_top_restoring(&mut *cx.arena);
                }
            }
            labels::OPEN_MENU => {
                self.menu_open = !self.menu_open;
                return rebuild_if(self.toggle_menu_overlay(
                    self.menu_open,
                    (!self.menu_open).then_some(OverlayKind::Menu),
                    cx.focused_key(),
                    &mut *cx.arena,
                ));
            }
            "Rename" | "Duplicate" | "Delete" => {
                if self.menu_open {
                    self.menu_open = false;
                    let _ = self.overlays.close_top_restoring(&mut *cx.arena);
                }
                self.show_toast(label);
            }
            label if labels::TABS.contains(&label) => {
                self.tab = labels::TABS
                    .iter()
                    .position(|tab| *tab == label)
                    .unwrap_or_default();
            }
            label if labels::COLUMNS.contains(&label) => {
                if let Some(index) = labels::COLUMNS.iter().position(|column| *column == label) {
                    self.table.toggle_sort(index);
                }
            }
            label if label.starts_with(labels::TABLE_ROW_PREFIX) => {
                let index = label
                    .trim_start_matches(labels::TABLE_ROW_PREFIX)
                    .parse::<usize>()
                    .unwrap_or_default();
                self.table.select(Some(index));
            }
            label
                if self
                    .sorted_rows()
                    .iter()
                    .any(|row| row.first().is_some_and(|first| first == label)) =>
            {
                // Rows are labelled by their first cell (T28e); selection
                // indices are into the sorted order the widget paints.
                if let Some(index) = self
                    .sorted_rows()
                    .iter()
                    .position(|row| row.first().is_some_and(|first| first == label))
                {
                    self.table.select(Some(index));
                }
            }
            labels::START_WORKER => {
                // Native: a real thread. Web: spawning would panic, so the
                // same steps arrive as timers (see `platform`).
                if super::platform::worker_capability() == super::platform::WorkerCapability::Thread
                    && self.worker.start(cx.wakeup_sender())
                {
                    self.show_toast("Worker started");
                } else if super::platform::worker_capability()
                    == super::platform::WorkerCapability::Timers
                    && self.worker.begin()
                {
                    for step in 1..=super::worker::STEPS {
                        cx.after(
                            std::time::Duration::from_millis(12) * step,
                            super::CatalogJob::Progress {
                                done: step,
                                total: super::worker::STEPS,
                            },
                        );
                    }
                    cx.after(
                        std::time::Duration::from_millis(12) * super::worker::STEPS,
                        super::CatalogJob::Finished {
                            items: super::worker::STEPS,
                        },
                    );
                    self.show_toast("Worker started");
                }
            }
            labels::SCROLL_VIEW_BAR => {
                self.scroll_view.scroll_to_start();
            }
            labels::LIST_SCROLLBAR => {
                self.list_scroll.scroll_to_start();
                self.list.scroll_to_offset(0.0);
            }
            labels::PAGE_SCROLLBAR => {
                self.stage_scroll.scroll_to_start();
            }
            labels::SIDEBAR_SCROLLBAR => {
                self.sidebar_scroll.scroll_to_start();
            }
            labels::SPLIT_OUTER => {
                self.split_outer.set_ratio(0.55);
            }
            labels::SPLIT_INNER => {
                self.split_inner.set_ratio(0.5);
            }
            labels::SIDEBAR_DIVIDER => {
                self.split.set_ratio(0.3);
            }
            _ => return Update::None,
        }
        Update::Rebuild
    }

    /// Opens or closes the menu overlay while keeping the stack in step.
    fn toggle_menu_overlay(
        &mut self,
        open: bool,
        close: Option<OverlayKind>,
        trigger: Option<NodeKey>,
        arena: &mut Arena,
    ) -> bool {
        if let Some(kind) = close
            && self.overlays.top_kind() == Some(kind)
        {
            let _ = self.overlays.close_top_restoring(arena);
        }
        if open {
            if let Some(trigger) = trigger {
                self.overlays.open_menu_for(trigger);
            } else {
                self.overlays.open_menu();
            }
        }
        true
    }

    /// Dismisses the top overlay on `Escape`, which a toast deliberately ignores.
    pub(super) fn escape_overlay(&mut self, arena: &mut Arena) -> Update {
        if self.palette_open {
            self.palette_open = false;
            return Update::Rebuild;
        }
        if self.context_menu.is_open() {
            self.context_menu.close();
            return Update::Rebuild;
        }
        if self.popover.is_open() {
            self.popover.close();
            return Update::Rebuild;
        }
        if self.drawer.is_open() {
            self.drawer.close();
            return Update::Rebuild;
        }
        let Some(kind) = self.overlays.top_kind() else {
            return Update::None;
        };
        if !self.overlays.handle_escape_restoring(arena) {
            return Update::None;
        }
        match kind {
            OverlayKind::Dialog => self.dialog_open = false,
            OverlayKind::Menu => {
                self.select_open = false;
                self.menu_open = false;
            }
            OverlayKind::Toast => self.toast = None,
        }
        Update::Rebuild
    }

    /// Adopts the stage content height measured from the laid-out tree.
    ///
    /// The height is stored from the *previous* frame's bounds in `view`,
    /// so after a page switch (or resize) the scroll range is stale —
    /// possibly 0, which would swallow wheel events now that hovering no
    /// longer rebuilds. Adopting it here fixes the range immediately;
    /// a rebuild is only owed when scrollability flips (scrollbar
    /// appears/disappears) or the offset had to clamp.
    ///
    /// Returns true when the caller should rebuild.
    pub(super) fn converge_stage_height(&mut self, cx: &Cx<'_>) -> bool {
        let Some(rect) = cx.bounds_of(labels::PAGE_CONTENT) else {
            return false;
        };
        if (rect.height - self.stage_scroll.content_height()).abs() <= 0.5 {
            return false;
        }
        let was_scrollable = self.stage_scroll.is_scrollable();
        let was_offset = self.stage_scroll.offset();
        self.stage_scroll.set_content_height(rect.height);
        was_scrollable != self.stage_scroll.is_scrollable()
            || was_offset != self.stage_scroll.offset()
    }

    /// Keeps the focused control inside its scrollable region.
    ///
    /// `Tab` can walk onto a control that sits below the fold; without this the
    /// ring would move to a node the viewport clips away, which the harness
    /// rightly reports as an off-screen focus. It runs only when the focused key
    /// changes, so wheel scrolling never fights the pointer.
    pub(super) fn ensure_focus_visible(&mut self, cx: &Cx<'_>) {
        if cx.focused_key() == self.last_focus {
            return;
        }
        self.last_focus = cx.focused_key();
        let Some(key) = cx.focused_key() else {
            return;
        };
        let Some(bounds) = cx
            .arena
            .iter()
            .find(|(_, node)| node.key == Some(key))
            .map(|(_, node)| node.bounds)
        else {
            return;
        };
        let metrics = self.metrics;
        let in_sidebar = bounds.x + bounds.width <= metrics.sidebar_w + 1.0;
        if in_sidebar {
            let _ = cx.scroll_focused_into_view(&mut self.sidebar_scroll, metrics.sidebar_view);
        } else {
            let _ = cx.scroll_focused_into_view(&mut self.stage_scroll, metrics.stage_view);
        }
    }

    /// Row the table should paint, ordered by the active sort.
    pub(super) fn sorted_rows(&self) -> Vec<Vec<String>> {
        let mut rows = self.table_rows.clone();
        if let Some((column, order)) = self.table.sort {
            rows.sort_by(|left, right| {
                let a = left.get(column).map_or("", String::as_str);
                let b = right.get(column).map_or("", String::as_str);
                let sorted = a.cmp(b);
                match order {
                    SortOrder::Ascending => sorted,
                    SortOrder::Descending => sorted.reverse(),
                }
            });
        }
        rows
    }
}

/// An 8x8 RGBA8 gradient the image page uploads as a raw texture.
pub(super) fn gradient_rgba() -> Vec<u8> {
    let size = super::RGBA_SIZE;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / (size - 1).max(1) as f32;
            let fy = y as f32 / (size - 1).max(1) as f32;
            pixels.extend_from_slice(&[
                (32.0 + 200.0 * fx) as u8,
                (90.0 + 140.0 * fy) as u8,
                (200.0 - 120.0 * fx) as u8,
                255,
            ]);
        }
    }
    pixels
}

/// Full height of the scroll-view page's content.
pub(super) fn scroll_content_height() -> f32 {
    SCROLL_ROWS as f32 * SCROLL_ROW_H + (SCROLL_ROWS.saturating_sub(1)) as f32 * 4.0
}

/// Demo rows of the data table: name, size, and kind.
pub(super) fn table_rows() -> Vec<Vec<String>> {
    [
        ("alpha.rs", "12 KB", "source"),
        ("beta.rs", "4 KB", "source"),
        ("catalog.rs", "38 KB", "source"),
        ("gamma.png", "96 KB", "asset"),
        ("harness.rs", "22 KB", "test"),
        ("layout.rs", "41 KB", "source"),
        ("metrics.rs", "9 KB", "source"),
        ("zeta.txt", "2 KB", "note"),
    ]
    .into_iter()
    .map(|(name, size, kind)| vec![name.to_owned(), size.to_owned(), kind.to_owned()])
    .collect()
}
