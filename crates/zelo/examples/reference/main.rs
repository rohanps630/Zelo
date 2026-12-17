//! Reference application (Phase 7): a small multi-screen app built
//! only from the public `zelo` / `zelo-kit` API — settings form with
//! validation, a 1,000-row keyed virtualized table with sort and
//! selection, a confirm dialog with focus return, a command palette,
//! a toast/live region, a cancellable background task, light/dark
//! themes, and responsive 320/1280 layouts.
//!
//! ```bash
//! cargo run -p zelo --example reference                    # windowed
//! cargo run -p zelo --example reference -- --headless all  # every journey
//! cargo run -p zelo --example reference -- --headless records --png-dir artifacts/reference
//! ```
//!
//! Headless journeys script the real runtime through the harness
//! `Agent`, assert state/focus/semantics, check invariants, and write
//! PNGs for visual review. The same journeys are driven by
//! `crates/zelo/tests/reference_journeys.rs`.

mod events;
pub mod journeys;
mod journeys_tasks;
mod panel;
mod panels;
mod screens;
mod state;

pub use state::ReferenceApp;

use std::process::ExitCode;

use zelo::platform::WindowOptions;
use zelo::prelude::Size;

/// Journey names accepted by `--headless` (plus `all`).
pub const JOURNEY_NAMES: [&str; 5] = ["settings", "records", "palette", "tasks", "responsive"];

pub fn print_usage() {
    eprintln!("reference [--headless <journey>|all] [--png-dir <dir>]");
    eprintln!("journeys: {}", JOURNEY_NAMES.join(", "));
}

pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut headless: Option<String> = None;
    let mut png_dir = std::path::PathBuf::from("artifacts/reference");
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--headless" => {
                index += 1;
                match args.get(index) {
                    Some(name) => headless = Some(name.clone()),
                    None => {
                        print_usage();
                        return ExitCode::FAILURE;
                    }
                }
            }
            "--png-dir" => {
                index += 1;
                match args.get(index) {
                    Some(dir) => png_dir = std::path::PathBuf::from(dir),
                    None => {
                        print_usage();
                        return ExitCode::FAILURE;
                    }
                }
            }
            other => {
                eprintln!("unknown argument: {other}");
                print_usage();
                return ExitCode::FAILURE;
            }
        }
        index += 1;
    }

    if let Some(journey) = headless {
        return match journeys::run(&journey, &png_dir) {
            Ok(written) => {
                for path in &written {
                    println!("reference journey {journey}: png {}", path.display());
                }
                println!("reference journey {journey}: PASS");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("reference journey {journey}: FAIL: {error}");
                ExitCode::FAILURE
            }
        };
    }

    // Windowed entry (manual smoke path; not exercised by CI).
    // Opt-in power observer: the 1 Hz sampler thread feeds the atomic
    // snapshot the winit runner already reads every frame, so spring
    // pacing relaxes on battery / low-power without the UI thread ever
    // probing the OS. The handle lives until `run` returns; the
    // headless journeys above never start it (thread-free).
    let _power_monitor = zelo::platform::start_power_monitor();
    let options = WindowOptions {
        app_name: Some("Zelo Reference".to_owned()),
        min_size: Some(Size::new(480.0, 360.0)),
        menu_bar: None,
        title: "Reference".to_owned(),
        size: Size::new(1100.0, 760.0),
        ..WindowOptions::default()
    };
    match zelo::run(options, ReferenceApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("reference error: {error}");
            ExitCode::FAILURE
        }
    }
}
