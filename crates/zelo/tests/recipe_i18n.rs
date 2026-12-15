//! Recipe journey + verification for `recipe_i18n` (B6).

use zelo::harness::{Agent, VerifyCell, VerifyOptions, ViewportSpec, verify_app};
use zelo::prelude::*;

#[path = "../examples/recipe_i18n.rs"]
mod recipe;
use recipe::Locale;

fn agent() -> Result<Agent<Runtime<recipe::I18nApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(recipe::I18nApp::new(), Size::new(480.0, 360.0)),
        1.0,
    );
    agent.frame();
    Ok(agent)
}

fn has_label(agent: &Agent<Runtime<recipe::I18nApp>>, label: &str) -> bool {
    agent
        .arena()
        .iter()
        .any(|(_, node)| node.label.as_deref() == Some(label))
}

fn center_x(agent: &Agent<Runtime<recipe::I18nApp>>, label: &str) -> f32 {
    agent
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some(label))
        .map(|(_, node)| node.bounds.x + node.bounds.width / 2.0)
        .unwrap_or(f32::NAN)
}

#[test]
fn switching_locale_relabels_and_mirrors() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = agent()?;
    assert!(has_label(&agent, "Settings"));
    let en_left = center_x(&agent, "English") < center_x(&agent, "Deutsch");

    agent.click_label("Deutsch")?;
    assert_eq!(agent.target().app().locale, Locale::De);
    assert!(
        has_label(&agent, "Einstellungen und Kontodaten"),
        "German title"
    );
    assert!(has_label(&agent, "Speichern"), "German save button");

    agent.click_label("العربية")?;
    assert_eq!(agent.target().app().locale, Locale::Ar);
    assert!(has_label(&agent, "الإعدادات"), "Arabic title");
    eprintln!(
        "DEBUG en={} de={} ar={}",
        center_x(&agent, "English"),
        center_x(&agent, "Deutsch"),
        center_x(&agent, "العربية")
    );
    let ar_left = center_x(&agent, "English") < center_x(&agent, "Deutsch");
    assert_ne!(en_left, ar_left, "the locale switcher row mirrors in RTL");
    Ok(())
}

#[test]
fn verify_is_clean_in_german_at_narrow_width() {
    let report = verify_app(
        |cell| {
            let mut app = recipe::I18nApp::new();
            app.locale = Locale::De;
            Agent::new(Runtime::new(app, cell.spec.size), cell.spec.scale_factor)
        },
        &VerifyOptions::new("recipe-i18n")
            .write_pngs(false)
            .cells(vec![VerifyCell {
                spec: ViewportSpec::new("w360", Size::new(360.0, 600.0), 1.0),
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
