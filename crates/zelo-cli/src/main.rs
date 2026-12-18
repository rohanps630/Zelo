//! CLI for the real catalog sweep, accessibility audit, diagnostics, and PNG export.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use zelo::app::Runtime;
use zelo::catalog::{Catalog, PageId};
use zelo_core::{Rect, SemanticRole, Size};
use zelo_harness::{Agent, HarnessTarget, Located, check_invariants_located, report_json};

mod api;
mod bench;
mod bundle;
mod inspect;
mod manifest;
mod new;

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
    /// Emit the machine-readable component/contract manifest as JSON
    /// (schema v1; see docs/MANIFEST.md).
    Manifest,
    /// Read-only JSON inspection of one settled catalog page (or the
    /// manifest/theme topics, which need no page).
    Inspect {
        /// What to dump.
        topic: inspect::Topic,
        /// Catalog page title to inspect (default: Overview).
        #[arg(long)]
        page: Option<String>,
        /// Device-pixel ratio to mount at.
        #[arg(long, default_value_t = 2.0)]
        dpr: f32,
    },
    /// Measure the catalog's cold, hover, scroll, and idle frame budgets.
    Bench {
        /// Device-pixel ratio to measure at.
        #[arg(long, default_value_t = 2.0)]
        dpr: f32,
        /// Print the raw JSON report instead of the human summary.
        #[arg(long)]
        json: bool,
    },
    /// Print the generated API brief (docs/API_BRIEF.md).
    Api,
    /// Assemble a minimal macOS .app bundle around a built binary
    /// (unsigned; see docs/PACKAGING.md).
    Bundle {
        /// Binary name as built by cargo (under target/release or debug).
        #[arg(long)]
        bin: String,
        /// Optional PNG to convert to AppIcon.icns (needs iconutil).
        #[arg(long)]
        icon: Option<PathBuf>,
    },
    /// Scaffold a new app project against this checkout.
    New {
        /// Project/package name; also the directory created under `--path`.
        name: String,
        /// Parent directory to create the project in (default: `.`).
        #[arg(long)]
        path: Option<PathBuf>,
        /// Dependency source: `path` (this checkout; local only) or `git`
        /// (the framework repository at this checkout's HEAD).
        #[arg(long, value_enum, default_value_t = new::DepMode::Path)]
        dep: new::DepMode,
        /// Also write a `web/` crate (`zelo_web::mount`, experimental).
        #[arg(long)]
        web: bool,
    },
}

/// The catalog's own viewport, so the benchmark matches the shipped app.
const CATALOG_VIEWPORT: Size = Size::new(1280.0, 800.0);
/// Rows in the benchmarked virtualized list.
const BENCH_ROWS: usize = 100_000;
const BENCH_ROW_HEIGHT: f32 = 24.0;

/// Window widths the responsive sweep covers, from a phone to a desktop.
const WIDTHS: [f32; 3] = [320.0, 800.0, 1280.0];
/// Logical height of every swept window.
const SWEEP_HEIGHT: f32 = 800.0;
/// Viewport of the `doctor` widget probe.
const PROBE_VIEWPORT: Size = Size::new(320.0, 800.0);
/// Frames rendered per catalog page: mount, layout, and one settled frame.
const SETTLE_FRAMES: u32 = 3;

/// Opens each 320px overlay in turn and returns their located violations.
fn probe_narrow_overlays(dpr: f32, dark: bool) -> Result<Vec<Located>, Box<dyn std::error::Error>> {
    let mut located: Vec<Located> = Vec::new();
    let size = Size::new(320.0, SWEEP_HEIGHT);
    for (page, trigger) in [
        (PageId::Dialog, "Open dialog"),
        (PageId::Menu, "Open menu"),
        (PageId::Select, "Choose an option"),
    ] {
        let mut agent = Agent::new(Runtime::new(Catalog::with_page(page, dark), size), dpr);
        // Mount, one height-convergence rebuild, then two clean frames.
        agent.wait_until_quiescent(SETTLE_FRAMES + 2)?;
        agent.click_label_nth(trigger, 0)?;
        located.extend(check_invariants_located(
            agent.arena(),
            Rect::new(0.0, 0.0, 320.0, SWEEP_HEIGHT),
        ));
    }
    Ok(located)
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

    let mut all_located: Vec<Located> = Vec::new();
    for (theme_name, dark) in [("dark", true), ("light", false)] {
        for &dpr in dprs {
            let overlay = probe_narrow_overlays(dpr, dark)?;
            violations_total += overlay.len();
            all_located.extend(overlay);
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
                    let path = dir.join(catalog_png_name(theme_name, width, dpr));
                    agent.write_png(&path)?;
                    pngs.push(path.display().to_string());
                }
            }
        }
    }

    all_located.extend(
        report
            .results
            .iter()
            .flat_map(|result| result.located.iter().cloned()),
    );

    let failed = check_failed(violations_total, frame_errors);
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
        "diagnostics": serde_json::from_str::<serde_json::Value>(&report_json(&all_located, 0)).unwrap_or_default(),
        "results": details,
    });
    println!("{payload}");
    check_outcome(violations_total, frame_errors, first_frame_error.as_deref())
}

/// `zelo check` fails on any violation or frame error (A03). A recovered
/// pipeline failure still fails the gate.
fn check_failed(violations_total: usize, frame_errors: usize) -> bool {
    violations_total > 0 || frame_errors > 0
}

fn check_outcome(
    violations_total: usize,
    frame_errors: usize,
    first_frame_error: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    if !check_failed(violations_total, frame_errors) {
        return Ok(());
    }
    if frame_errors > 0 {
        return Err(format!(
            "{frame_errors} frame errors (first: {})",
            first_frame_error.unwrap_or("?")
        )
        .into());
    }
    Err(format!("{violations_total} invariant violations").into())
}

/// Lossless PNG stem for one export cell (A12): `{dpr}` is Rust's
/// shortest round-trip formatting, so nearby DPRs (1.01 vs 1.04) never
/// collide the way `{dpr:.1}` did.
fn catalog_png_name(theme_name: &str, width: f32, dpr: f32) -> String {
    format!("catalog-{theme_name}-{width:.0}px-{dpr}x.png")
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
        Command::Inspect { topic, page, dpr } => {
            match inspect::run_inspect(topic, page.as_deref(), dpr) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("zelo inspect failed: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Manifest => match manifest::run_manifest() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("zelo manifest failed: {err}");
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
        Command::Bench { dpr, json } => match bench::run_bench(dpr, json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("zelo bench failed: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Bundle { bin, icon } => match bundle::run_bundle(&bin, icon.as_deref()) {
            Ok(dir) => {
                println!("created {}", dir.display());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("zelo bundle failed: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Api => {
            print!("{}", api::generate());
            ExitCode::SUCCESS
        }
        Command::New {
            name,
            path,
            dep,
            web,
        } => match new::run_new(&name, path.as_deref(), dep, web) {
            Ok(dir) => {
                println!("created {}", dir.display());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("zelo new failed: {err}");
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
    fn catalog_check_fails_on_recovered_pipeline_error() {
        // A recovered transient failure reaches the CLI as a frame error;
        // even with zero invariant violations the check must fail.
        assert!(check_failed(0, 1), "frame error fails the check");
        let outcome = check_outcome(0, 1, Some("layout failure"));
        assert!(outcome.is_err(), "recovered pipeline error must fail");
        assert!(check_outcome(0, 0, None).is_ok(), "a clean sweep passes");
    }

    #[test]
    fn catalog_png_exports_preserve_nearby_dpr_values() {
        let a = catalog_png_name("dark", 1280.0, 1.01);
        let b = catalog_png_name("dark", 1280.0, 1.04);
        assert_ne!(a, b, "nearby DPRs must not overwrite each other: {a} / {b}");
        assert_ne!(a, catalog_png_name("light", 1280.0, 1.01));
        assert_ne!(a, catalog_png_name("dark", 800.0, 1.01));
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
