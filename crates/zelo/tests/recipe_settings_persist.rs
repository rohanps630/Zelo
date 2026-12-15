//! Recipe journey + verification for `recipe_settings_persist`.

use std::path::PathBuf;

use zelo::harness::{Agent, HarnessTarget, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_settings_persist.rs"]
mod recipe;

fn settings_path(tag: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("zelo-recipe-settings-{tag}-{}", std::process::id()))
        .join("settings.txt")
}

fn agent(path: PathBuf) -> Result<Agent<Runtime<recipe::SettingsApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::SettingsApp::new(path), Size::new(480.0, 320.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

#[test]
fn system_follows_the_os_light_pins_and_settings_persist() -> Result<(), Box<dyn std::error::Error>>
{
    let path = settings_path("roundtrip");
    let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));

    let mut agent = agent(path.clone())?;
    let app = agent.target().app();
    assert_eq!(
        app.mode,
        recipe::ThemeMode::System,
        "default follows the OS"
    );
    assert!(app.effective_dark(), "OS preference defaults to dark");

    // System mode tracks the OS report.
    agent.target_mut().theme_change(false);
    agent.frame();
    assert!(!agent.target().app().effective_dark(), "System went light");

    // Cycle to Light: pinned, OS reports no longer move it.
    agent.click_label("Theme: System")?;
    assert_eq!(agent.target().app().mode, recipe::ThemeMode::Light);
    agent.target_mut().theme_change(true);
    agent.frame();
    assert!(
        !agent.target().app().effective_dark(),
        "Light pins dark off despite the OS report"
    );

    agent.click_label("Name")?;
    agent.type_text("Ada")?;
    agent.click_label("Save")?;
    assert!(agent.target().app().saved);
    let stored = std::fs::read_to_string(&path)?;
    assert!(stored.contains("theme=light"), "{stored}");
    assert!(stored.contains("name=Ada"), "{stored}");

    // A fresh app over the same path loads mode + name back.
    let reloaded = recipe::SettingsApp::new(path);
    assert_eq!(reloaded.mode, recipe::ThemeMode::Light, "mode persisted");
    assert!(!reloaded.effective_dark(), "Light stays light after reload");
    assert_eq!(reloaded.name.text(), "Ada", "name persisted");
    Ok(())
}

#[test]
fn verify_is_clean() {
    let path = settings_path("verify");
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::SettingsApp::new(path.clone()), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-settings-persist")
            .write_pngs(false)
            .cells(vec![VerifyCell {
                spec: ViewportSpec::new("w800", Size::new(800.0, 600.0), 1.0),
                dark: true,
            }]),
    );
    assert!(
        report.is_clean(),
        "{}",
        report.assert_clean().err().unwrap_or_default()
    );
}

#[test]
fn entry_point_exists() {
    let _entry = recipe::main as fn() -> std::process::ExitCode;
}
