//! B1: `Cx::prefers_dark` follows `theme_change` reports and defaults to
//! dark before the platform ever reports.

use zelo::harness::{Agent, HarnessTarget};
use zelo::prelude::*;

struct ThemeProbe {
    at_init: bool,
    on_change: Option<bool>,
}

impl App for ThemeProbe {
    fn init(&mut self, cx: &mut Cx<'_>) {
        self.at_init = cx.prefers_dark();
    }

    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().key("root").child(text("probe"))
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if matches!(event, AppEvent::ThemeChanged(_)) {
            self.on_change = Some(cx.prefers_dark());
            return Update::Rebuild;
        }
        Update::None
    }
}

#[test]
fn prefers_dark_defaults_true_then_follows_reports() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(
            ThemeProbe {
                at_init: false,
                on_change: None,
            },
            Size::new(320.0, 200.0),
        ),
        1.0,
    );
    agent.frame();
    assert!(agent.target().app().at_init, "dark until the OS reports");
    assert_eq!(agent.target().app().on_change, None);

    agent.target_mut().theme_change(false);
    agent.frame();
    assert_eq!(agent.target().app().on_change, Some(false));

    agent.target_mut().theme_change(true);
    agent.frame();
    assert_eq!(agent.target().app().on_change, Some(true));
    Ok(())
}
