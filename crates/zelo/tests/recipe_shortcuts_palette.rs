//! Recipe journey + verification for `recipe_shortcuts_palette`.

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_shortcuts_palette.rs"]
mod recipe;

fn agent() -> Result<Agent<Runtime<recipe::PaletteApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::PaletteApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

#[test]
fn palette_filters_runs_and_closes() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    agent.click_label("Increment")?;
    assert_eq!(agent.target().app().count, 1);

    // Cmd/Ctrl+K opens the palette through the registered keymap binding.
    agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
    assert!(agent.target().app().palette_open);

    // Clicking the query focuses it; typing then filters live.
    agent.click_label("Command search")?;
    agent.type_text("reset")?;
    assert_eq!(
        recipe::palette_commands(agent.target().app().query.text()),
        [recipe::PaletteCommand::ResetCount]
    );
    agent.press_key(Key::Enter)?;
    assert_eq!(agent.target().app().count, 0, "Reset count ran");
    assert!(!agent.target().app().palette_open);

    // Arrows move the active row; Escape dismisses without running.
    agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
    agent.press_key(Key::ArrowDown)?;
    assert_eq!(agent.target().app().active, 1);
    agent.press_key(Key::Escape)?;
    assert!(
        !agent.target().app().palette_open,
        "Escape closed the palette"
    );

    Ok(())
}

#[test]
fn verify_is_clean() {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(recipe::PaletteApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new("recipe-shortcuts-palette")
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
