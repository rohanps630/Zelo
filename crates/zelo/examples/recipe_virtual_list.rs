//! Recipe: a 10,000-row keyed list with `VirtualList` — only the visible
//! window (plus overscan) is mounted; wheel scrolling moves the window.
//! Run with `cargo run -p zelo --example recipe_virtual_list`.

use std::process::ExitCode;

use zelo::prelude::*;

const ROW_H: f32 = 36.0;
const VIEW_H: f32 = 400.0;

/// 10k rows, ~14 mounted at a time.
#[derive(Debug)]
pub struct VirtualApp {
    pub list: VirtualList,
}

impl VirtualApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            list: VirtualList::new(10_000, ROW_H).with_overscan(3),
        }
    }
}

impl Default for VirtualApp {
    fn default() -> Self {
        Self::new()
    }
}

impl App for VirtualApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        self.list.set_viewport_height(VIEW_H);
        let lead = self.list.lead_offset();
        let trailing = self.list.trailing_height();
        let rows: Vec<El> = self
            .list
            .visible_range()
            .map(|index| {
                text(format!("Row {index}"))
                    .key(index)
                    .h(ROW_H)
                    .fg(theme.text)
                    .px(theme.space_md, 0.0)
            })
            .collect();
        col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text("10,000 rows").font_size(theme.font_lg).fg(theme.text),
                col().h(VIEW_H).overflow(Overflow::Hidden).child(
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
            self.list.wheel(delta_y / ROW_H);
            if self.list.offset() != before {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

/// Entry point; harness tests include this file as a module.
pub fn main() -> ExitCode {
    let options = WindowOptions::new("Virtual list").size(480.0, 560.0);
    match run(options, VirtualApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("virtual list example error: {error}");
            ExitCode::FAILURE
        }
    }
}
