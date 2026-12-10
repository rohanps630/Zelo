//! Measure-first probes (T32g, T35a, T37k): each test RECORDS release
//! timings and asserts only loose sanity bounds in release builds.
//! The recorded numbers live in the audit RUNLOG; the decision rules
//! from the brief (4 ms shaping, 1 ms Tab, 4 ms scroll step) were
//! evaluated against them there — see the run log entries.

use std::time::Instant;

use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::platform::{PlatformApp, PlatformEvent};
use zelo_core::{Key, Modifiers, Point, Size};
use zelo_kit::{ButtonVariant, El, TextEdit, Theme, button_auto, col, text};

/// Forces a rebuild by dispatching a harmless pointer move whose
/// handler mutates state and returns `Update::Rebuild`.
fn poke<A: App>(runtime: &mut Runtime<A>) {
    let _ = runtime.on_event(PlatformEvent::PointerMoved(Point::ZERO));
}

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.total_cmp(b));
    samples.get(samples.len() / 2).copied().unwrap_or(0.0)
}

struct Labels {
    count: usize,
    tick: u32,
}

impl App for Labels {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col()
            .w(800.0)
            .h(600.0)
            .children((0..self.count).map(|i| text(format!("label-{i}-{}", self.tick))))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        self.tick += 1;
        Update::Rebuild
    }
}

#[test]
fn measure_2000_short_labels_frame() {
    // T35a (3): a page with 2,000 short labels — shaping-dominated frame.
    let mut runtime = Runtime::new(
        Labels {
            count: 2000,
            tick: 0,
        },
        Size::new(800.0, 600.0),
    );
    runtime.frame(800, 600);
    let mut samples = Vec::new();
    for _tick in 1..=10 {
        poke(&mut runtime);
        let start = Instant::now();
        runtime.frame(800, 600);
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let ms = median_ms(samples);
    eprintln!("T35a labels-2000 frame: {ms:.3} ms");
    if !cfg!(debug_assertions) {
        assert!(ms < 40.0, "2000-label frame sanity bound: {ms:.2} ms");
    }
}

struct BigText {
    edit: TextEdit,
}

impl App for BigText {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        self.edit.view_auto(&theme, true)
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        // Alternate a trailing char so the run is dirty every sample.
        let len = self.edit.text().len();
        self.edit.set_cursor(len);
        if self.edit.text().ends_with('b') {
            self.edit.backspace();
        } else {
            self.edit.insert("b");
        }
        Update::Rebuild
    }
}

#[test]
fn measure_1mib_textedit_repaint() {
    // T35a (1)/(2): repainting a ~1 MiB single-line buffer (the whole
    // buffer is shaped for measure+paint each frame).
    let big = "a".repeat(1024 * 1024);
    let edit = TextEdit::single_line().with_text(&big);
    let mut runtime = Runtime::new(BigText { edit }, Size::new(800.0, 200.0));
    runtime.frame(800, 200);
    let mut samples = Vec::new();
    for _i in 0..5 {
        poke(&mut runtime);
        let start = Instant::now();
        runtime.frame(800, 200);
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let ms = median_ms(samples);
    eprintln!("T35a 1MiB TextEdit frame: {ms:.3} ms");
    if !cfg!(debug_assertions) {
        assert!(ms < 100.0, "1MiB repaint sanity bound: {ms:.2} ms");
    }
}

struct ManyButtons {
    count: usize,
}

impl App for ManyButtons {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col().w(800.0).h(600.0).children(
            (0..self.count)
                .map(|i| button_auto(&theme, format!("B{i}"), ButtonVariant::Secondary, true)),
        )
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn measure_tab_traversal_10000() {
    // T37k: one Tab press across 10,000 focusable nodes.
    let mut runtime = Runtime::new(ManyButtons { count: 10_000 }, Size::new(800.0, 600.0));
    runtime.frame(800, 600);
    let _ = runtime.on_event(PlatformEvent::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
    let mut samples = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        let _ = runtime.on_event(PlatformEvent::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers::NONE,
            repeat: false,
        });
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let ms = median_ms(samples);
    eprintln!("T37k Tab over 10000 focusables: {ms:.3} ms");
    if !cfg!(debug_assertions) {
        assert!(ms < 10.0, "Tab sanity bound: {ms:.2} ms");
    }
}

struct Scroller {
    count: usize,
    offset: f32,
}

impl App for Scroller {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        // Scroll as an inset offset (the T32g status quo): every offset
        // change is a layout pass over all children.
        col()
            .w(400.0)
            .h(300.0)
            .children(
                (0..self.count)
                    .map(|_| text("row").h(20.0))
                    .collect::<Vec<_>>(),
            )
            .offset(Point::new(0.0, -self.offset))
    }

    fn on_event(&mut self, _event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        self.offset += 20.0;
        Update::Rebuild
    }
}

#[test]
fn measure_scroll_step_1000_and_10000() {
    // T32g: one scroll step (offset change + layout pass) at 1k/10k rows.
    for count in [1_000_usize, 10_000] {
        let mut runtime = Runtime::new(Scroller { count, offset: 0.0 }, Size::new(400.0, 300.0));
        runtime.frame(400, 300);
        let mut samples = Vec::new();
        for _ in 0..10 {
            poke(&mut runtime);
            let start = Instant::now();
            runtime.frame(400, 300);
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let ms = median_ms(samples);
        eprintln!("T32g scroll step n={count}: {ms:.3} ms");
        if !cfg!(debug_assertions) {
            assert!(ms < 100.0, "scroll step sanity bound n={count}: {ms:.2} ms");
        }
    }
}

#[test]
fn measure_shaping_cost_2000_labels() {
    // T35a direct shaping probe: shape 2,000 distinct short labels via
    // the CPU text engine measure path (no cache exists today), twice.
    // A frame shapes each run at least twice (layout measure + paint),
    // so the decision number is ~2x the single-pass cost.
    let mut engine = zelo::cpu::TextEngine::new();
    engine.register_font_data(zelo::cpu::BUNDLED_SANS.to_vec());
    let labels: Vec<String> = (0..2000).map(|i| format!("label-{i}-value")).collect();
    let mut total = 0.0_f64;
    for label in &labels {
        let size =
            engine.measure_text_styled(label, 13.0, zelo_core::FontWeight::Regular, None, 1.0);
        total += f64::from(size.width);
    }
    assert!(total > 0.0, "labels measured");
    let start = Instant::now();
    for label in &labels {
        let _ = engine.measure_text_styled(label, 13.0, zelo_core::FontWeight::Regular, None, 1.0);
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "T35a shape 2000 labels once: {ms:.3} ms (x2 in a frame: {:.3})",
        ms * 2.0
    );
    if !cfg!(debug_assertions) {
        assert!(ms < 20.0, "shaping sanity bound: {ms:.2} ms");
    }
}
