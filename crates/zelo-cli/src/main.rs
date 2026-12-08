//! CLI for headless matrix checks, diagnostics, and PNG export.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::gallery::Gallery;
use zelo_core::{
    AlignItems, Arena, FontWeight, FramePhase, NodeId, Rect, SemanticRole, Size, compute_layout,
};
use zelo_harness::{Agent, HarnessTarget, HeadlessSession, check_invariants};
use zelo_kit::{
    ButtonVariant, InteractionState, MenuItem, ScrollState, TextEdit, Theme, badge, button_styled,
    card, checkbox, col, dialog, divider, divider_vertical, menu, progress, radio, row,
    scroll_view_stateful, select, select_menu, slider, switch, tabs, text, toggle, tooltip,
};

#[derive(Debug, Parser)]
#[command(name = "zelo", version, about = "Zelo native Rust UI CLI")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the headless matrix sweep (themes x DPRs) and report JSON.
    Check {
        /// Device-pixel ratios to sweep (`--dpr 1.0 --dpr 1.5`).
        #[arg(long = "dpr", value_delimiter = ',', default_values_t = [1.0_f32, 1.5, 2.0])]
        dprs: Vec<f32>,
        /// Directory to write one PNG per theme and DPR into.
        #[arg(long)]
        png_dir: Option<PathBuf>,
    },
    /// Print workspace, toolchain, and pipeline diagnostics.
    Doctor,
    /// Measure the gallery's cold, hover, scroll, and idle frame budgets.
    Bench {
        /// Device-pixel ratio to measure at.
        #[arg(long, default_value_t = 2.0)]
        dpr: f32,
        /// Print the raw JSON report instead of the human summary.
        #[arg(long)]
        json: bool,
    },
}

const VIEWPORT: Size = Size::new(900.0, 640.0);
/// The gallery's own viewport, so the benchmarks match the shipped app.
const GALLERY_VIEWPORT: Size = Size::new(1280.0, 800.0);
/// Rows in the benchmarked virtualized list.
const BENCH_ROWS: usize = 100_000;
const BENCH_ROW_HEIGHT: f32 = 24.0;

/// A 100,000-row virtualized list: the hardest scroll case in the docs.
struct ListBench {
    list: zelo_kit::VirtualList,
}

impl App for ListBench {
    fn view(&mut self, _cx: &mut Cx<'_>) -> zelo_kit::El {
        let theme = Theme::dark();
        self.list.set_viewport_height(GALLERY_VIEWPORT.height);
        let list = &self.list;
        let range = list.visible_range();
        let lead = list.lead_offset();
        let trailing = list.trailing_height();
        let rows: Vec<zelo_kit::El> = range
            .map(|index| {
                text(format!("Row {index}"))
                    .font_size(13.0)
                    .fg(theme.text)
                    .px(12.0, 6.0)
                    .h(BENCH_ROW_HEIGHT)
            })
            .collect();
        col()
            .w(GALLERY_VIEWPORT.width)
            .h(GALLERY_VIEWPORT.height)
            .p(0.0)
            .gap(0.0)
            .bg(theme.bg)
            .overflow(zelo_core::Overflow::Hidden)
            .child(
                col()
                    .p(0.0)
                    .gap(0.0)
                    .scroll_offset(lead)
                    .children(rows)
                    .child(col().p(0.0).gap(0.0).h(trailing)),
            )
    }

    fn on_event(&mut self, event: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Scroll { delta_y, .. } = event {
            let before = self.list.offset();
            self.list.wheel(delta_y / BENCH_ROW_HEIGHT);
            if self.list.offset() != before {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

/// Fraction of the viewport the last frame repainted, in `0.0..=1.0`.
fn dirty_fraction<A: App>(runtime: &Runtime<A>) -> f32 {
    let viewport = runtime.viewport();
    let area = viewport.width * viewport.height;
    if area <= 0.0 {
        return 1.0;
    }
    let dirtied: f32 = runtime
        .last_dirty()
        .as_slice()
        .iter()
        .map(|rect| rect.width * rect.height)
        .sum();
    (dirtied / area).clamp(0.0, 1.0)
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1.0e3
}

/// Measures the four headline frames and prints a reproducible report.
fn run_bench(dpr: f32, json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let dpr = dpr.max(1.0);
    let physical = |size: Size| {
        (
            (size.width * dpr).round().max(1.0) as u32,
            (size.height * dpr).round().max(1.0) as u32,
        )
    };
    let (width, height) = physical(GALLERY_VIEWPORT);

    // Cold frame: the first frame, including mount, layout, and the glyph atlas.
    let mut gallery = Runtime::new(Gallery::new(), GALLERY_VIEWPORT);
    let start = Instant::now();
    gallery.frame(width, height);
    let cold = start.elapsed();

    // Hover frame: leave and re-enter the same control, so only it repaints.
    let mut agent = Agent::new(Runtime::new(Gallery::new(), GALLERY_VIEWPORT), dpr);
    agent.wait_until_quiescent(8)?;
    let primary = agent
        .label_center("Primary")
        .ok_or("the gallery has a Primary button")?;
    for _ in 0..3 {
        agent.target_mut().pointer_move(primary);
        let _ = agent.frame();
        agent
            .target_mut()
            .pointer_move(zelo_core::Point::new(4.0, 4.0));
        let _ = agent.frame();
    }
    let samples = 30u32;
    let start = Instant::now();
    for _ in 0..samples {
        agent.target_mut().pointer_move(primary);
        let _ = agent.frame();
        agent
            .target_mut()
            .pointer_move(zelo_core::Point::new(4.0, 4.0));
        let _ = agent.frame();
    }
    let hover = start.elapsed() / (samples * 2);
    let hover_dirty = dirty_fraction(agent.target());

    // 100k-row list: 50 wheel scrolls, mean frame time.
    let mut list = Runtime::new(
        ListBench {
            list: zelo_kit::VirtualList::new(BENCH_ROWS, BENCH_ROW_HEIGHT).with_overscan(2),
        },
        GALLERY_VIEWPORT,
    );
    list.frame(width, height);
    let scrolls = 50u32;
    let mut scroll = Duration::ZERO;
    for _ in 0..scrolls {
        HarnessTarget::scroll(&mut list, 0.0, BENCH_ROW_HEIGHT * 3.0);
        let start = Instant::now();
        list.frame(width, height);
        scroll += start.elapsed();
    }
    let virtual_list_scroll = scroll / scrolls;
    let list_nodes = list.arena().len();

    // Idle frame: a settled gallery repaints nothing.
    let mut idle = Agent::new(Runtime::new(Gallery::new(), GALLERY_VIEWPORT), dpr);
    idle.wait_until_quiescent(8)?;
    let idles = 100u32;
    let start = Instant::now();
    for _ in 0..idles {
        assert!(!idle.frame(), "an idle frame repaints nothing");
    }
    let idle_frame = start.elapsed() / idles;

    let report = serde_json::json!({
        "status": "ok",
        "dpr": dpr,
        "viewport": {"width": GALLERY_VIEWPORT.width, "height": GALLERY_VIEWPORT.height},
        "gallery_cold_frame_ms": millis(cold),
        "gallery_hover_frame_ms": millis(hover),
        "gallery_hover_dirty_percent": f64::from(hover_dirty) * 100.0,
        "virtual_list_100k_scroll_ms": millis(virtual_list_scroll),
        "virtual_list_100k_nodes": list_nodes,
        "idle_frame_us": idle_frame.as_secs_f64() * 1.0e6,
    });

    if json {
        println!("{report}");
        return Ok(());
    }
    println!(
        "zelo bench ({} dpr, {}x{} logical)",
        dpr, GALLERY_VIEWPORT.width, GALLERY_VIEWPORT.height
    );
    println!("  gallery cold frame      {:8.3} ms", millis(cold));
    println!(
        "  gallery hover frame     {:8.3} ms  ({:.2}% dirty)",
        millis(hover),
        f64::from(hover_dirty) * 100.0
    );
    println!(
        "  virtual list 100k scroll{:8.3} ms  ({} mounted nodes)",
        millis(virtual_list_scroll),
        list_nodes
    );
    println!(
        "  idle frame              {:8.3} us  (0 dirty regions)",
        idle_frame.as_secs_f64() * 1.0e6
    );
    Ok(())
}

/// Commands rendered by the always-open context menu in the matrix page.
const MENU_ITEMS: [MenuItem<'static>; 5] = [
    MenuItem::new("Duplicate").shortcut("⌘D"),
    MenuItem::new("Rename").shortcut("⌘R"),
    MenuItem::divider(),
    MenuItem::new("Delete").shortcut("⌫").destructive(),
    MenuItem::new("Disabled").disabled(),
];

/// Fixed anchors for the always-open overlay layers, so the page stays static.
const MENU_ANCHOR: Rect = Rect::new(640.0, 190.0, 0.0, 0.0);
const TOOLTIP_ANCHOR: Rect = Rect::new(150.0, 104.0, 0.0, 0.0);

/// Builds one page exercising the whole widget suite for a theme.
///
/// The page also shows off hover, press, focus, and disabled states so the PNG
/// matrix proves every interaction style paints correctly in both themes, and
/// renders a divider, a tooltip, and an open menu for the primitive sweep.
fn build_page(arena: &mut Arena, theme: &Theme) -> Result<NodeId, zelo_core::PhaseError> {
    let idle = InteractionState::IDLE;
    let mut input = TextEdit::single_line().with_placeholder("Type here…");
    input.insert("Zelo");
    let mut area = TextEdit::multiline().with_placeholder("Message");
    area.insert("multi\nline");

    let controls = row().gap(10.0).children([
        button_styled(theme, "Primary", ButtonVariant::Primary, idle.focus()),
        button_styled(theme, "Secondary", ButtonVariant::Secondary, idle.hover()),
        button_styled(theme, "Ghost", ButtonVariant::Ghost, idle),
        button_styled(theme, "Disabled", ButtonVariant::Primary, idle.disable()),
        toggle(theme, "Toggle", true, idle),
        switch(theme, "Switch", true, 1.0, idle),
    ]);

    let choices = row().gap(12.0).align(AlignItems::Center).children([
        checkbox(theme, "Checked", true, idle.hover()),
        radio(theme, "A", true, idle),
        radio(theme, "B", false, idle),
        slider(theme, 0.4, 160.0, idle.press()),
    ]);

    let mut scroll = ScrollState::new(320.0).with_viewport(120.0);
    scroll.scroll_to(48.0);

    let root = col()
        .p(18.0)
        .gap(12.0)
        .w(VIEWPORT.width)
        .h(VIEWPORT.height)
        .bg(theme.bg)
        .children([
            row().gap(10.0).align(AlignItems::Center).children([
                text("Zelo matrix check")
                    .font_size(22.0)
                    .font_weight(FontWeight::Bold)
                    .fg(theme.text)
                    .flex_grow(1.0),
                badge(theme, "headless", true),
                divider_vertical(theme),
                button_styled(theme, "Menu", ButtonVariant::Secondary, idle.hover()),
            ]),
            tabs(theme, &["One", "Two", "Three"], 0, |_| idle),
            card(
                theme,
                "Controls",
                col()
                    .gap(10.0)
                    .children([controls, divider(theme), choices]),
            ),
            row().gap(12.0).children([
                card(theme, "Input", col().gap(8.0).child(input.view(theme))).flex_grow(1.0),
                card(theme, "Textarea", area.view(theme)).flex_grow(1.0),
                card(
                    theme,
                    "Select & progress",
                    col().gap(8.0).children([
                        select(theme, "Choose…", Some("Red"), idle),
                        select_menu(theme, &["Red", "Blue"], Some("Red"), 160.0, |_| idle),
                        progress(theme, 0.5, 160.0),
                    ]),
                )
                .flex_grow(1.0),
            ]),
            scroll_view_stateful(
                theme,
                120.0,
                &scroll,
                col().gap(2.0).children((0..8).map(|index| {
                    text(format!("Row {index}"))
                        .font_size(12.0)
                        .fg(theme.text)
                        .px(10.0, 4.0)
                        .h(24.0)
                })),
            ),
            dialog(
                theme,
                "Modal",
                text("Overlay with focus trap")
                    .font_size(12.0)
                    .fg(theme.text_muted),
                button_styled(theme, "Close", ButtonVariant::Secondary, idle),
            ),
            tooltip(theme, "0% idle CPU", TOOLTIP_ANCHOR),
            menu(theme, &MENU_ITEMS, |_| idle).at(MENU_ANCHOR.y, MENU_ANCHOR.x),
        ]);

    root.mount(arena)
}

fn run_check(dprs: &[f32], png_dir: Option<&PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let mut frames = 0u64;
    let mut violations_total = 0usize;
    let mut pngs: Vec<String> = Vec::new();
    let mut details = Vec::new();

    for (theme_name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for &dpr in dprs {
            let mut arena = Arena::new();
            let root = build_page(&mut arena, &theme)?;
            arena.transition_phase(FramePhase::LayoutFlush)?;
            compute_layout(&mut arena, root, VIEWPORT)?;
            arena.transition_phase(FramePhase::PaintReadOnly)?;

            let mut session = HeadlessSession::new(VIEWPORT, dpr);
            let violations = check_invariants(&arena, session.viewport_rect());
            session.render_arena(&arena, root, theme.bg);
            frames += 1;
            violations_total += violations.len();

            if let Some(dir) = png_dir {
                std::fs::create_dir_all(dir)?;
                let path = dir.join(format!("zelo-{theme_name}-{dpr:.1}x.png"));
                session.write_png(&path)?;
                pngs.push(path.display().to_string());
            }
            details.push(serde_json::json!({
                "theme": theme_name,
                "dpr": dpr,
                "nodes": arena.len(),
                "violations": violations,
            }));
            arena.transition_phase(FramePhase::InputMutation)?;
        }
    }

    let payload = serde_json::json!({
        "status": if violations_total == 0 { "ok" } else { "fail" },
        "frames": frames,
        "violations": violations_total,
        "pngs": pngs,
        "results": details,
    });
    println!("{payload}");
    if violations_total == 0 {
        Ok(())
    } else {
        Err(format!("{violations_total} invariant violations").into())
    }
}

fn run_doctor() {
    let mut arena = Arena::new();
    let theme = Theme::dark();
    let mounted = build_page(&mut arena, &theme).is_ok();
    let widgets = arena
        .iter()
        .filter(|(_, node)| node.focusable || node.role == SemanticRole::Text)
        .count();

    println!(
        "zelo-cli {} (headless CPU pipeline active)",
        env!("CARGO_PKG_VERSION")
    );
    println!(
        "  crates: zelo-core zelo-paint zelo-cpu zelo-platform zelo-harness zelo-kit zelo zelo-cli"
    );
    println!("  layout: taffy 0.16 (flexbox + grid)  text: parley 0.9 / skrifa 0.49 / zeno 0.3");
    println!("  accessibility: accesskit 0.25  clipboard: arboard  dialogs: rfd");
    println!(
        "  matrix: dark+light x 1.0/1.5/2.0 dpr  viewport {:.0}x{:.0}",
        VIEWPORT.width, VIEWPORT.height
    );
    println!(
        "  widget probe: {} ({} nodes, {} semantic)",
        if mounted { "ok" } else { "fail" },
        arena.len(),
        widgets
    );
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Check { dprs, png_dir } => match run_check(&dprs, png_dir.as_ref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("zelo check failed: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Doctor => {
            run_doctor();
            ExitCode::SUCCESS
        }
        Command::Bench { dpr, json } => match run_bench(dpr, json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("zelo bench failed: {err}");
                ExitCode::FAILURE
            }
        },
    }
}
