use super::*;
use crate::app::{AppEvent, Cx, Update};
use zelo_core::Size;
use zelo_kit::{El, text};

struct FontApp;

impl crate::app::App for FontApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        text("مرحبا")
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn late_fallback_registration_rebuilds_layout_and_repaints() {
    let mut runtime = Runtime::new(FontApp, Size::new(240.0, 80.0));
    runtime.frame(240, 80);
    let prior_passes = runtime.layout_passes();
    assert!(runtime.register_fallback_font(
        include_bytes!("../../../../../zelo-web/assets/fonts/arabic.ttf").to_vec()
    ));
    runtime.frame(240, 80);
    assert!(
        runtime.layout_passes() > prior_passes,
        "new face re-runs text layout"
    );
    assert_ne!(
        runtime.last_present(),
        super::super::PresentScope::None,
        "new face repaints text"
    );
}

#[test]
fn late_bundled_font_registration_remeasures_text() {
    let mut runtime = Runtime::new(FontApp, Size::new(240.0, 80.0));
    runtime.frame(240, 80);
    runtime.frame(240, 80);
    let prior_passes = runtime.layout_passes();
    runtime.use_bundled_font();
    runtime.frame(240, 80);
    assert!(
        runtime.layout_passes() > prior_passes,
        "late bundled font registration must invalidate layout"
    );
    assert_ne!(
        runtime.last_present(),
        super::super::PresentScope::None,
        "late bundled font registration must repaint"
    );
}
