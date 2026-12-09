//! Template-page playground controls, dispatched by page so visible
//! labels stay human (`Set 50%`, `Sort: File`) without colliding across
//! pages. Split out of `state.rs` to keep both files focused.

use super::page::PageId;
use super::{Catalog, labels, rebuild_if};
use crate::app::Update;
use zelo_kit::ButtonVariant;

/// Button variants the Button page playground offers, in chip order.
pub(super) const BUTTON_VARIANTS: [ButtonVariant; 3] = [
    ButtonVariant::Primary,
    ButtonVariant::Secondary,
    ButtonVariant::Ghost,
];
/// Chip names for [`BUTTON_VARIANTS`], in the same order.
pub(super) const BUTTON_VARIANT_NAMES: [&str; 3] = ["Primary", "Secondary", "Ghost"];

impl Catalog {
    /// Template-page playground controls, dispatched by page so visible
    /// labels stay human (`Set 50%`, `Sort: File`) without colliding
    /// across pages. Returns `None` when the label is not a playground
    /// control for the current page.
    pub(super) fn activate_playground(&mut self, label: &str) -> Option<Update> {
        let page = self.page;
        // Shared disabled-trigger checkbox (several overlay/input pages).
        if label == labels::DISABLED_PREVIEW && page != PageId::Button {
            self.pg_disabled = !self.pg_disabled;
            return Some(Update::Rebuild);
        }
        match page {
            PageId::Overview if label == "Discard" => {
                self.ov_name.set_text("");
                self.ov_email.set_text("");
                self.ov_name_err = None;
                self.ov_email_err = None;
            }
            PageId::Overview if label == "Email notifications" => {
                self.ov_notify = !self.ov_notify;
            }
            PageId::Overview if label == "New file" => {
                self.show_toast("New file created in the browser sample");
            }
            PageId::Overview if label == "Refresh files" => {
                self.show_toast("File list refreshed");
            }
            PageId::Overview if label.starts_with("Sample sort: ") => {
                let column = &label["Sample sort: ".len()..];
                let index = labels::COLUMNS.iter().position(|name| *name == column)?;
                self.table.toggle_sort(index);
            }
            PageId::Cards if label == "Next tab" => {
                self.tab = (self.tab + 1) % labels::TABS.len();
            }
            PageId::Badge if label == "Accent badge" => {
                self.badge_accent = !self.badge_accent;
            }
            PageId::Divider if label == "Orientation: Horizontal" => {
                self.divider_vertical = false;
            }
            PageId::Divider if label == "Orientation: Vertical" => {
                self.divider_vertical = true;
            }
            PageId::Toggles if label == "Both on" => {
                self.toggle_on = true;
                self.switch_on = true;
                self.switch_spring.set_target(1.0);
            }
            PageId::Toggles if label == "Both off" => {
                self.toggle_on = false;
                self.switch_on = false;
                self.switch_spring.set_target(0.0);
            }
            PageId::Selection if label == "Select Radio C" => {
                self.radio = 2;
            }
            PageId::Select if label == "Clear selection" => {
                self.selected_option = None;
                self.select_open = false;
            }
            PageId::NumberInput if label.starts_with("Set quantity ") => {
                let value: f32 = label["Set quantity ".len()..].parse().ok()?;
                let changed = self.stateful_number.set(value);
                self.stateful_number_edit
                    .set_text(format!("{}", self.stateful_number.value()));
                return Some(rebuild_if(changed));
            }
            PageId::Combobox if label.starts_with("Choose ") => {
                let option = &label["Choose ".len()..];
                let index = labels::STATEFUL_COMBO_OPTIONS
                    .iter()
                    .position(|name| *name == option)?;
                return Some(rebuild_if(self.stateful_combobox.choose(index)));
            }
            PageId::ColorPicker if label.starts_with("Hue ") => {
                let hue: f32 = label["Hue ".len()..].parse().ok()?;
                return Some(rebuild_if(self.stateful_color.set_hue(hue)));
            }
            PageId::Tree if label == "Expand all" => {
                self.stateful_tree.expand(&[0]);
                self.stateful_tree.expand(&[0, 2]);
            }
            PageId::Tree if label == "Collapse all" => {
                for path in [vec![0], vec![0, 2]] {
                    if self.stateful_tree.is_expanded(&path) {
                        self.stateful_tree.toggle(&path);
                    }
                }
            }
            PageId::Collapsible if label == "Toggle section" => {
                self.stateful_collapsible.toggle();
            }
            PageId::Accordion if label == "Open Shipping" => {
                self.stateful_accordion.open_exclusive(0);
            }
            PageId::Accordion if label == "Open Returns" => {
                self.stateful_accordion.open_exclusive(1);
            }
            PageId::Table if label.starts_with("Sort: ") => {
                let column = &label["Sort: ".len()..];
                let index = labels::COLUMNS.iter().position(|name| *name == column)?;
                self.table.toggle_sort(index);
            }
            PageId::VirtualList if label == "Scroll top" => {
                self.list.scroll_to_index(0);
            }
            PageId::VirtualList if label == "Scroll middle" => {
                self.list.scroll_to_index(50_000);
            }
            PageId::VirtualList if label == "Scroll end" => {
                self.list
                    .scroll_to_index(super::LIST_ROWS.saturating_sub(1));
            }
            PageId::ScrollView if label == "Scroll to top" => {
                self.scroll_view.scroll_to_start();
            }
            PageId::ScrollView if label == "Scroll to end" => {
                self.scroll_view.scroll_to_end();
            }
            PageId::SplitPane if label.starts_with("Split ") && label.ends_with('%') => {
                let pct: f32 = label["Split ".len()..label.len() - 1].parse().ok()?;
                return Some(rebuild_if(self.split_outer.set_ratio(pct / 100.0)));
            }
            PageId::TextFields if label == "Fill sample" => {
                self.input.set_text("Ada Lovelace");
                self.area.set_text("First line\nSecond line");
            }
            PageId::TextFields if label == "Clear fields" => {
                self.input.set_text("");
                self.area.set_text("");
            }
            PageId::Tooltip if label == "Short hint" => {
                self.tooltip_hint_text = "Wakes the loop".to_owned();
            }
            PageId::Tooltip if label == "Long hint" => {
                self.tooltip_hint_text = labels::TOOLTIP_HINT.to_owned();
            }
            PageId::Slider if label.starts_with("Set ") && label.ends_with('%') => {
                let pct: f32 = label["Set ".len()..label.len() - 1].parse().ok()?;
                let next = (pct / 100.0).clamp(0.0, 1.0);
                if (next - self.slider).abs() <= f32::EPSILON {
                    return Some(Update::None);
                }
                self.slider = next;
            }
            PageId::RangeSlider if label.starts_with("Range ") => {
                let value: f32 = label["Range ".len()..].parse().ok()?;
                return Some(rebuild_if(self.stateful_range.set(value)));
            }
            _ => return None,
        }
        Some(Update::Rebuild)
    }
    /// Label the Button preview paints: the playground text, or a stable
    /// fallback when the field is empty.
    pub(super) fn button_preview_label(&self) -> String {
        let text = self.btn_text.text().trim();
        if text.is_empty() {
            "Button".to_owned()
        } else {
            text.to_owned()
        }
    }

    /// The `El` snippet that produces the current Button preview.
    pub(super) fn button_snippet(&self) -> String {
        let variant = BUTTON_VARIANT_NAMES[self.btn_variant.min(BUTTON_VARIANTS.len() - 1)];
        let mut snippet = format!(
            "button_auto(theme, \"{}\", ButtonVariant::{variant})",
            self.button_preview_label()
        );
        if self.btn_disabled {
            snippet.push_str("\n    .disabled(true)");
        }
        snippet
    }

    /// Steps the worker demo has finished.
    #[must_use]
    pub fn worker_done(&self) -> u32 {
        self.worker.done
    }

    /// True once the worker demo has reported completion.
    #[must_use]
    pub fn worker_finished(&self) -> bool {
        self.worker.finished
    }

    /// How many times a demo button has been activated.
    #[must_use]
    pub fn clicks(&self) -> u32 {
        self.clicks
    }

    /// True when there is a page to go back to.
    #[must_use]
    pub(super) fn can_back(&self) -> bool {
        !self.history_back.is_empty()
    }

    /// True when there is a page to go forward to.
    #[must_use]
    pub(super) fn can_forward(&self) -> bool {
        !self.history_forward.is_empty()
    }

    /// Steps back in history; `true` when the page changed.
    pub(super) fn go_back(&mut self) -> bool {
        let Some(page) = self.history_back.pop() else {
            return false;
        };
        self.history_forward.push(self.page);
        self.show_page(page)
    }

    /// Steps forward in history; `true` when the page changed.
    pub(super) fn go_forward(&mut self) -> bool {
        let Some(page) = self.history_forward.pop() else {
            return false;
        };
        self.history_back.push(self.page);
        self.show_page(page)
    }
}
