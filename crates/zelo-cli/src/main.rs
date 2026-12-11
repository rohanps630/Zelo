//! CLI for the real catalog sweep, accessibility audit, diagnostics, and PNG export.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use zelo::app::{App, AppEvent, Cx, Runtime, Update};
use zelo::catalog::{Catalog, PageId};
use zelo::kit::{El, Theme, VirtualList, col, text};
use zelo_core::{Rect, SemanticRole, Size};
use zelo_harness::{Agent, HarnessTarget, check_invariants};

#[derive(Debug, Parser)]
#[command(name = "zelo", version, about = "Zelo native Rust UI CLI")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the headless matrix sweep (themes x DPRs x pages) and report JSON.
    Check {
        /// Device-pixel ratios to sweep (`--dpr 1.0 --dpr 1.5`).
        #[arg(long = "dpr", value_delimiter = ',', default_values_t = [1.0_f32, 1.5, 2.0])]
        dprs: Vec<f32>,
        /// Directory to write one PNG per theme, width and DPR into.
        #[arg(long)]
        png_dir: Option<PathBuf>,
    },
    /// Print workspace, toolchain, and pipeline diagnostics.
    Doctor,
    /// Measure the catalog's cold, hover, scroll, and idle frame budgets.
    Bench {
        /// Device-pixel ratio to measure at.
        #[arg(long, default_value_t = 2.0)]
        dpr: f32,
        /// Print the raw JSON report instead of the human summary.
        #[arg(long)]
        json: bool,
    },
}

/// The catalog's own viewport, so the benchmark matches the shipped app.
const CATALOG_VIEWPORT: Size = Size::new(1280.0, 800.0);
/// Rows in the benchmarked virtualized list.
const BENCH_ROWS: usize = 100_000;
const BENCH_ROW_HEIGHT: f32 = 24.0;

/// A 100,000-row virtualized list: the hardest scroll case in the docs.
struct ListBench {
    list: zelo_kit::VirtualList,
}

impl App for ListBench {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        self.list.set_viewport_height(CATALOG_VIEWPORT.height);
        let list = &self.list;
        let range = list.visible_range();
        let lead = list.lead_offset();
        let trailing = list.trailing_height();
        let rows: Vec<El> = range
            .map(|index| {
                text(format!("Row {index}"))
                    .font_size(13.0)
                    .fg(theme.text)
                    .px(12.0, 6.0)
                    .h(BENCH_ROW_HEIGHT)
            })
            .collect();
        col()
            .w(CATALOG_VIEWPORT.width)
            .h(CATALOG_VIEWPORT.height)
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
    // Cold frame: construction (init + mount) plus the first frame at the
    // real DPR, measured end to end through the harness Agent.
    let start = Instant::now();
    let mut cold_agent = Agent::new(Runtime::new(Catalog::new(), CATALOG_VIEWPORT), dpr);
    let _ = cold_agent.frame();
    let cold = start.elapsed();

    // Hover frame: leave and re-enter the same control, so only it repaints.
    let mut agent = Agent::new(
        Runtime::new(Catalog::with_page(PageId::Button, true), CATALOG_VIEWPORT),
        dpr,
    );
    agent.wait_until_quiescent(8)?;
    let primary = agent
        .label_center("Primary")
        .ok_or("the catalog's Button page has a Primary button")?;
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

    // 100k-row list: 50 wheel scrolls at the real DPR, mean frame time.
    let mut list = Agent::new(
        Runtime::new(
            ListBench {
                list: VirtualList::new(BENCH_ROWS, BENCH_ROW_HEIGHT).with_overscan(2),
            },
            CATALOG_VIEWPORT,
        ),
        dpr,
    );
    let _ = list.frame();
    let scrolls = 50u32;
    let mut scroll = Duration::ZERO;
    for _ in 0..scrolls {
        HarnessTarget::scroll(list.target_mut(), 0.0, BENCH_ROW_HEIGHT * 3.0);
        let start = Instant::now();
        let _ = list.frame();
        scroll += start.elapsed();
    }
    let virtual_list_scroll = scroll / scrolls;
    let list_nodes = list.target().arena().len();

    // Idle frame: a settled catalog repaints nothing.
    let mut idle = Agent::new(Runtime::new(Catalog::new(), CATALOG_VIEWPORT), dpr);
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
        "viewport": {"width": CATALOG_VIEWPORT.width, "height": CATALOG_VIEWPORT.height},
        "catalog_cold_frame_ms": millis(cold),
        "catalog_hover_frame_ms": millis(hover),
        "catalog_hover_dirty_percent": f64::from(hover_dirty) * 100.0,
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
        dpr, CATALOG_VIEWPORT.width, CATALOG_VIEWPORT.height
    );
    println!("  catalog cold frame      {:8.3} ms", millis(cold));
    println!(
        "  catalog hover frame     {:8.3} ms  ({:.2}% dirty)",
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

/// Window widths the responsive sweep covers, from a phone to a desktop.
const WIDTHS: [f32; 3] = [320.0, 800.0, 1280.0];
/// Logical height of every swept window.
const SWEEP_HEIGHT: f32 = 800.0;
/// Viewport of the `doctor` widget probe.
const PROBE_VIEWPORT: Size = Size::new(320.0, 800.0);
/// Frames rendered per catalog page: mount, layout, and one settled frame.
const SETTLE_FRAMES: u32 = 3;

/// Opens each 320px overlay in turn and returns the number of violations.
fn probe_narrow_overlays(dpr: f32) -> Result<usize, Box<dyn std::error::Error>> {
    let mut violations = 0usize;
    let size = Size::new(320.0, SWEEP_HEIGHT);
    for (page, trigger) in [
        (PageId::Dialog, "Open dialog"),
        (PageId::Menu, "Open menu"),
        (PageId::Select, "Choose an option"),
    ] {
        let mut agent = Agent::new(Runtime::new(Catalog::with_page(page, true), size), dpr);
        // Mount, one height-convergence rebuild, then two clean frames.
        agent.wait_until_quiescent(SETTLE_FRAMES + 2)?;
        agent.click_label_nth(trigger, 0)?;
        violations +=
            check_invariants(agent.arena(), Rect::new(0.0, 0.0, 320.0, SWEEP_HEIGHT)).len();
    }
    Ok(violations)
}

fn run_check(dprs: &[f32], png_dir: Option<&PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    // One sweep item per (theme, dpr, width, page); the shared harness
    // sweep owns settle frames, invariant checks, and frame-error
    // accounting (T31b) — the CLI only adds catalog specifics (PNGs,
    // narrow-overlay probes) around it.
    struct CheckItem {
        page: PageId,
        dark: bool,
        theme_name: &'static str,
        width: f32,
        dpr: f32,
    }
    let mut items: Vec<CheckItem> = Vec::new();
    for (theme_name, dark) in [("dark", true), ("light", false)] {
        for &dpr in dprs {
            for &width in &WIDTHS {
                for page in PageId::ALL {
                    items.push(CheckItem {
                        page,
                        dark,
                        theme_name,
                        width,
                        dpr,
                    });
                }
            }
        }
    }

    let report = zelo_harness::sweep_items(
        &items,
        |item| {
            let size = Size::new(item.width, SWEEP_HEIGHT);
            Agent::new(
                Runtime::new(Catalog::with_page(item.page, item.dark), size),
                item.dpr,
            )
        },
        |item| zelo_harness::ViewportSpec {
            name: item.page.title(),
            size: Size::new(item.width, SWEEP_HEIGHT),
            scale_factor: item.dpr,
        },
        SETTLE_FRAMES,
    )?;

    let mut violations_total = report.violations;
    let frame_errors = report.frame_errors;
    let first_frame_error = report.first_frame_error.clone();
    let mut pngs: Vec<String> = Vec::new();
    let mut details = Vec::new();

    for (item, result) in items.iter().zip(report.results.iter()) {
        let access = result.access.unwrap_or_default();
        details.push(serde_json::json!({
            "theme": item.theme_name,
            "page": item.page.title(),
            "width": item.width,
            "dpr": item.dpr,
            "nodes": result.nodes,
            "violations": result.violations,
            "access_nodes": access.nodes,
            "access_toggled": access.toggled,
            "access_numeric": access.numeric,
            "access_expanded": access.expanded,
            "access_disabled": access.disabled,
        }));
    }

    for (theme_name, dark) in [("dark", true), ("light", false)] {
        for &dpr in dprs {
            violations_total += probe_narrow_overlays(dpr)?;
            if let Some(dir) = png_dir {
                for &width in &WIDTHS {
                    let size = Size::new(width, SWEEP_HEIGHT);
                    let mut agent = Agent::new(
                        Runtime::new(Catalog::with_page(PageId::Overview, dark), size),
                        dpr,
                    );
                    for _ in 0..SETTLE_FRAMES {
                        let _ = agent.frame();
                    }
                    std::fs::create_dir_all(dir)?;
                    let path = dir.join(format!("catalog-{theme_name}-{width:.0}px-{dpr:.1}x.png"));
                    agent.write_png(&path)?;
                    pngs.push(path.display().to_string());
                }
            }
        }
    }

    let failed = violations_total > 0 || frame_errors > 0;
    let payload = serde_json::json!({
        "status": if failed { "fail" } else { "ok" },
        "catalog": "zelo::catalog::Catalog",
        "pages": PageId::ALL.len(),
        "widths": WIDTHS,
        "frames": report.frames,
        "violations": violations_total,
        "frame_errors": frame_errors,
        "first_frame_error": first_frame_error,
        "pngs": pngs,
        "results": details,
    });
    println!("{payload}");
    if !failed {
        Ok(())
    } else if frame_errors > 0 {
        Err(format!(
            "{frame_errors} frame errors (first: {})",
            first_frame_error.as_deref().unwrap_or("?")
        )
        .into())
    } else {
        Err(format!("{violations_total} invariant violations").into())
    }
}

/// Crates linked into this CLI's dependency graph (only these).
const DOCTOR_CRATES: [&str; 8] = [
    "zelo-core",
    "zelo-paint",
    "zelo-cpu",
    "zelo-platform",
    "zelo-harness",
    "zelo-kit",
    "zelo",
    "zelo-cli",
];

/// Diagnostics snapshot: facts derived from the live probe, never
/// literals (T31c). A failed probe must fail the command.
#[derive(Debug, Clone, PartialEq)]
struct DoctorReport {
    version: &'static str,
    crates: &'static [&'static str],
    probe_ok: bool,
    nodes: usize,
    semantic_nodes: usize,
    access_nodes: usize,
    access_toggled: usize,
    access_numeric: usize,
    access_expanded: usize,
    access_disabled: usize,
}

fn doctor_report() -> DoctorReport {
    let mut agent = Agent::new(Runtime::new(Catalog::new(), PROBE_VIEWPORT), 2.0);
    let probe_ok = agent.wait_until_quiescent(8).is_ok();
    let semantic_nodes = agent
        .arena()
        .iter()
        .filter(|(_, node)| node.focusable || node.role == SemanticRole::Text)
        .count();
    let access = agent.target().access_summary().unwrap_or_default();
    DoctorReport {
        version: env!("CARGO_PKG_VERSION"),
        crates: &DOCTOR_CRATES,
        probe_ok,
        nodes: agent.arena().len(),
        semantic_nodes,
        access_nodes: access.nodes,
        access_toggled: access.toggled,
        access_numeric: access.numeric,
        access_expanded: access.expanded,
        access_disabled: access.disabled,
    }
}

fn doctor_exit_ok(report: &DoctorReport) -> bool {
    report.probe_ok
}

fn run_doctor() -> DoctorReport {
    let report = doctor_report();
    let pipeline = if report.probe_ok {
        "headless CPU pipeline active"
    } else {
        "headless CPU pipeline FAILED to mount"
    };
    println!("zelo-cli {} ({pipeline})", report.version);
    println!("  crates: {}", report.crates.join(" "));
    println!("  layout: taffy (flexbox + grid)  text: parley / skrifa / zeno");
    println!("  accessibility: accesskit  clipboard: arboard  dialogs: rfd");
    println!("  sweep: zelo::catalog::Catalog at {WIDTHS:?} px x 1.0/1.5/2.0 dpr x dark+light");
    println!("  gpu: optional facade feature (probe with zelo::gpu::GpuRenderer::probe_adapter)");
    println!(
        "  widget probe: {} ({} nodes, {} semantic)",
        if report.probe_ok { "ok" } else { "fail" },
        report.nodes,
        report.semantic_nodes
    );
    println!(
        "  accesskit tree: {} nodes, {} toggled, {} numeric, {} expanded, {} disabled",
        report.access_nodes,
        report.access_toggled,
        report.access_numeric,
        report.access_expanded,
        report.access_disabled
    );
    report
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
            let report = run_doctor();
            if doctor_exit_ok(&report) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn report(probe_ok: bool) -> DoctorReport {
        DoctorReport {
            version: "test",
            crates: &[],
            probe_ok,
            nodes: 0,
            semantic_nodes: 0,
            access_nodes: 0,
            access_toggled: 0,
            access_numeric: 0,
            access_expanded: 0,
            access_disabled: 0,
        }
    }

    #[test]
    fn doctor_lists_only_linked_crates() {
        for unlinked in ["zelo-gpu", "zelo-web"] {
            assert!(
                !DOCTOR_CRATES.contains(&unlinked),
                "{unlinked} is not linked into the CLI and must not be listed"
            );
        }
        for linked in [
            "zelo-core",
            "zelo-paint",
            "zelo-cpu",
            "zelo-platform",
            "zelo-harness",
            "zelo-kit",
            "zelo",
            "zelo-cli",
        ] {
            assert!(
                DOCTOR_CRATES.contains(&linked),
                "{linked} is linked into the CLI and must be listed"
            );
        }
    }

    #[test]
    fn failing_probe_fails_the_doctor_command() {
        assert!(doctor_exit_ok(&report(true)));
        assert!(
            !doctor_exit_ok(&report(false)),
            "failed probe must exit non-zero"
        );
    }
}
