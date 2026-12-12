//! Page navigation/history helpers (extracted from `mod.rs` for the
//! LOC ratchet).

use super::page::PageId;
use super::{Catalog, Drag};

impl Catalog {
    /// Opens `page`, resetting the stage scroll; `true` when the page changed.
    ///
    /// A user navigation pushes the previous page onto the back stack and
    /// clears the forward stack. Programmatic sweeps (`zelo check`) call
    /// this too, which only grows the (invisible-to-them) history.
    pub fn open_page(&mut self, page: PageId) -> bool {
        let changed = self.page != page;
        if changed {
            self.history_back.push(self.page);
            self.history_forward.clear();
        }
        self.show_page(page)
    }

    /// Moves to an already-decided `page` without touching history.
    pub(super) fn show_page(&mut self, page: PageId) -> bool {
        self.a11y.arm();
        self.a11y.blank();
        if self.page != page {
            self.recent_pages.retain(|recent| *recent != page);
            self.recent_pages.insert(0, page);
            self.recent_pages.truncate(5);
        }
        self.drag = Drag::None;
        self.tooltip = false;
        self.sidebar_open = false;
        let changed = self.page != page;
        self.page = page;
        let scrolled = self.stage_scroll.scroll_to_start();
        changed || scrolled
    }
}
