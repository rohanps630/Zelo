//! Reference-app journeys (Phase 7b): the compiled example in
//! `crates/zelo/examples/reference/` driven through the same headless
//! journey runner its `--headless` mode uses — state, focus,
//! semantics, and invariants asserted inside each journey, PNGs
//! written alongside for visual review.

use std::path::PathBuf;

#[path = "../examples/reference/main.rs"]
mod reference_app;

/// The included module's entry points stay used (notes pattern), so
/// the windowed CLI path is type-checked in this harness too.
#[test]
fn reference_entry_points_exist() {
    let _entry = reference_app::main as fn() -> std::process::ExitCode;
    let _usage = reference_app::print_usage as fn();
    let _app: Option<reference_app::ReferenceApp> = None;
}

fn png_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zelo-reference-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn run_journey(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = png_dir(name);
    let written = reference_app::journeys::run(name, &dir)?;
    assert!(
        !written.is_empty(),
        "journey {name} must write PNG evidence"
    );
    for path in &written {
        assert!(path.exists(), "png {} must exist", path.display());
    }
    Ok(dir)
}

#[test]
fn reference_settings_journey() -> Result<(), Box<dyn std::error::Error>> {
    run_journey("settings")?;
    Ok(())
}

#[test]
fn reference_records_journey() -> Result<(), Box<dyn std::error::Error>> {
    run_journey("records")?;
    Ok(())
}

#[test]
fn reference_palette_journey() -> Result<(), Box<dyn std::error::Error>> {
    run_journey("palette")?;
    Ok(())
}

#[test]
fn reference_tasks_journey() -> Result<(), Box<dyn std::error::Error>> {
    run_journey("tasks")?;
    Ok(())
}

#[test]
fn reference_responsive_journey() -> Result<(), Box<dyn std::error::Error>> {
    run_journey("responsive")?;
    Ok(())
}
