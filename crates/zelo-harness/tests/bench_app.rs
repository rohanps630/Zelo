//! B2: `bench_app` reports positive, finite headline timings for a tiny
//! app (no timing thresholds — values vary run to run).

use zelo::harness::{Agent, BenchOptions, bench_app};
use zelo::prelude::*;

struct TinyApp;

impl App for TinyApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(theme.space_md).children([button_auto(
            &theme,
            "Save",
            ButtonVariant::Primary,
            true,
        )])
    }
}

#[test]
fn report_fields_are_positive_and_finite() -> Result<(), Box<dyn std::error::Error>> {
    let options = BenchOptions {
        hover_samples: 5,
        scroll_steps: 5,
        idle_frames: 20,
        ..BenchOptions::new()
    };
    let report = bench_app(
        |opts| Agent::new(Runtime::new(TinyApp, opts.viewport), opts.dpr),
        &options,
    )?;
    for (name, value) in [
        ("cold", report.cold_frame_ms),
        ("hover", report.hover_frame_ms),
        ("scroll", report.scroll_frame_ms),
        ("idle", report.idle_frame_us),
    ] {
        assert!(value > 0.0 && value.is_finite(), "{name} = {value}");
    }
    assert!(report.hover_dirty_percent.is_finite());
    assert!(report.nodes > 0, "nodes measured: {}", report.nodes);

    let json = report.to_json();
    for key in [
        "\"cold_frame_ms\"",
        "\"hover_frame_ms\"",
        "\"hover_dirty_percent\"",
        "\"scroll_frame_ms\"",
        "\"idle_frame_us\"",
        "\"nodes\"",
    ] {
        assert!(json.contains(key), "missing {key} in {json}");
    }
    Ok(())
}
