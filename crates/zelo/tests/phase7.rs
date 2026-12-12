//! Phase 7 (macOS integration): OS-theme following with user override,
//! accessibility-display application, caret blink timing/reset/pause,
//! Edit-menu chord replay (no double handling), drag-and-drop cue +
//! consumer, and the window defaults (J3/J6/J7/J8/J9/J13).

use std::path::PathBuf;
use std::time::Duration;

#[path = "../examples/notes.rs"]
mod notes;

use zelo::catalog::Catalog;
use zelo::platform::{DisplaySettings, PlatformApp, PlatformEvent, WindowOptions};
use zelo::prelude::*;
use zelo_core::{ActionId, Key, Size};
use zelo_harness::Agent;

fn catalog(app: Catalog) -> Agent<Runtime<Catalog>> {
    Agent::new(Runtime::new(app, Size::new(1280.0, 900.0)), 1.0)
}

#[test]
fn window_defaults_carry_the_minimum_size() {
    assert_eq!(
        WindowOptions::default().min_size,
        Some(Size::new(480.0, 360.0)),
        "J9: the default minimum rejects a 200x150 window"
    );
}

#[test]
fn catalog_new_follows_os_theme_until_the_user_overrides() -> Result<(), Box<dyn std::error::Error>>
{
    // J6: `new()` tracks ThemeChanged; an explicit toggle pins the choice.
    let mut agent = catalog(Catalog::new());
    agent.theme_change(false)?;
    assert!(!agent.target().app().is_dark(), "follows OS to light");
    agent.theme_change(true)?;
    assert!(agent.target().app().is_dark(), "follows OS back to dark");
    // Toggle to Light (label of the mode it switches to), then OS changes
    // must no longer move the catalog.
    agent.click_label("Light")?;
    assert!(!agent.target().app().is_dark());
    agent.theme_change(true)?;
    assert!(
        !agent.target().app().is_dark(),
        "user override wins over the OS theme"
    );
    Ok(())
}

#[test]
fn explicit_theme_catalogs_ignore_os_theme_changes() -> Result<(), Box<dyn std::error::Error>> {
    // Goldens/headless pin their theme: with_theme stays put (J6).
    let mut agent = catalog(Catalog::with_theme(true));
    agent.theme_change(false)?;
    assert!(agent.target().app().is_dark());
    Ok(())
}

#[test]
fn increase_contrast_strengthens_catalog_borders() {
    // J7: after the OS reports Increase Contrast, the hairline border
    // token strengthens to the strong rung (never weaker than P5).
    let mut agent = catalog(Catalog::with_theme(false));
    let light = Theme::light();
    let border_count = |agent: &Agent<Runtime<Catalog>>, color: Color| {
        agent
            .arena()
            .iter()
            .filter(|(_, n)| n.visible && n.border_color == color && n.border_width > 0.0)
            .count()
    };
    let before = border_count(&agent, light.border);
    assert!(before > 0, "light theme paints hairline borders");
    let _ = agent
        .target_mut()
        .on_event(PlatformEvent::AccessibilityChanged(DisplaySettings {
            increase_contrast: true,
            ..Default::default()
        }));
    let _ = agent.frame();
    assert_eq!(
        border_count(&agent, light.border),
        0,
        "hairline rung retired"
    );
    // The strong rung itself darkens; the old hairline now paints at the
    // old strong tone and fields at the new, darker strong tone.
    let hc = light.high_contrast();
    assert!(
        border_count(&agent, hc.border) >= before,
        "old strong tone takes over the hairline"
    );
    assert!(
        border_count(&agent, hc.border_strong) > 0,
        "new strong tone present"
    );
}

#[test]
fn theme_variants_meet_their_contracts() {
    let light = Theme::light();
    let hc = light.high_contrast();
    assert_eq!(hc.border, light.border_strong);
    assert_ne!(hc.border_strong, light.border_strong);
    let opaque = Theme::dark().opaque();
    assert!(opaque.scrim.a >= 200 && opaque.scrim_strong.a >= 230);
    assert!(opaque.accent_subtle.a > Theme::dark().accent_subtle.a);
    let scaled = Theme::light().with_text_scale(2.0);
    assert_eq!(scaled.font_md, light.font_md * 2.0);
    assert_eq!(Theme::light().with_text_scale(0.0).font_md, light.font_md);
}

fn arena_texts(agent: &Agent<Runtime<Catalog>>) -> Vec<String> {
    agent
        .arena()
        .iter()
        .filter(|(_, n)| n.visible)
        .filter_map(|(_, n)| n.text.clone())
        .collect()
}

#[test]
fn catalog_drag_hover_cue_and_drop_consumer() {
    // J13: hover shows the cue toast, cancel clears it, drop confirms.
    let mut agent = catalog(Catalog::with_theme(true));
    let path = PathBuf::from("/tmp/phase7-notes.txt");
    let _ = agent
        .target_mut()
        .on_event(PlatformEvent::HoveredFile(path.clone()));
    let _ = agent.frame();
    assert!(
        arena_texts(&agent)
            .iter()
            .any(|t| t == "Drop to open: phase7-notes.txt"),
        "hover cue visible: {:?}",
        arena_texts(&agent)
    );
    let _ = agent
        .target_mut()
        .on_event(PlatformEvent::HoveredFileCancelled);
    let _ = agent.frame();
    assert!(
        !arena_texts(&agent)
            .iter()
            .any(|t| t.starts_with("Drop to open:")),
        "cancelled drag clears the cue"
    );
    let _ = agent
        .target_mut()
        .on_event(PlatformEvent::FileDropped(path));
    let _ = agent.frame();
    assert!(
        arena_texts(&agent)
            .iter()
            .any(|t| t == "Dropped: phase7-notes.txt"),
        "dropped file is consumed visibly"
    );
}

#[test]
fn notes_drop_zone_consumes_a_dropped_text_file() -> Result<(), Box<dyn std::error::Error>> {
    // J13 consumer: hover highlights the zone, cancel clears, drop reads
    // the file's first line into the readout.
    let _entry = notes::main as fn() -> std::process::ExitCode;
    let dir = std::env::temp_dir().join("zelo-phase7-dnd");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("note.txt");
    std::fs::write(&path, "first line here\nsecond\n")?;
    let mut agent = Agent::new(
        Runtime::new(notes::NotesApp::new(), Size::new(560.0, 500.0)),
        1.0,
    );
    let _ = agent.frame();
    let _ = agent
        .target_mut()
        .on_event(PlatformEvent::HoveredFile(path.clone()));
    let _ = agent.frame();
    assert!(agent.target().app().drop_hover, "hover state on");
    let _ = agent
        .target_mut()
        .on_event(PlatformEvent::HoveredFileCancelled);
    let _ = agent.frame();
    assert!(!agent.target().app().drop_hover, "cancel clears hover");
    let _ = agent
        .target_mut()
        .on_event(PlatformEvent::FileDropped(path));
    let _ = agent.frame();
    assert_eq!(
        agent.target().app().dropped.as_deref(),
        Some("Dropped: note.txt \u{2014} first line here")
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// Minimal single-field app for blink/Edit-menu tests.
#[derive(Debug)]
struct FieldApp {
    field: TextEdit,
}

impl FieldApp {
    fn new() -> Self {
        Self {
            field: TextEdit::single_line()
                .with_label("Name")
                .with_text("hello"),
        }
    }
}

impl App for FieldApp {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let theme = Theme::dark();
        col()
            .key("root")
            .w(400.0)
            .h(200.0)
            .bg(theme.bg)
            .p(20.0)
            .child(self.field.view_auto(&theme, true).key("field").w(300.0))
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        if cx.focused_key() == Some(NodeKey::path(&["root", "field"])) {
            let outcome = cx.edit_text(&mut self.field, &event);
            if outcome.changed {
                return Update::Rebuild;
            }
        }
        Update::None
    }
}

fn field_agent() -> Result<Agent<Runtime<FieldApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(Runtime::new(FieldApp::new(), Size::new(400.0, 200.0)), 1.0);
    agent.wait_until_quiescent(8)?;
    agent.click_label("Name")?;
    agent.wait_until_quiescent(8)?;
    Ok(agent)
}

/// Pixels painted in the exact caret/focus accent colour (dark theme).
fn accent_pixels(agent: &Agent<Runtime<FieldApp>>) -> usize {
    let theme = Theme::dark();
    let [r, g, b, _] = [theme.caret.r, theme.caret.g, theme.caret.b, theme.caret.a];
    agent
        .target()
        .renderer()
        .surface()
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] == r && px[1] == g && px[2] == b)
        .count()
}

#[test]
fn caret_blinks_resets_on_typing_and_pauses_inactive() -> Result<(), Box<dyn std::error::Error>> {
    // J8: ~0.53s toggle, typing restarts visible, inactive window pauses.
    let mut agent = field_agent()?;
    let on = accent_pixels(&agent);
    assert!(on > 0, "caret/focus accent painted");

    let _ = agent
        .target_mut()
        .advance_timers(Duration::from_millis(530));
    let _ = agent.frame();
    let off = accent_pixels(&agent);
    assert!(
        off < on,
        "blink off-phase drops the caret pixels ({off} < {on})"
    );

    let _ = agent
        .target_mut()
        .advance_timers(Duration::from_millis(530));
    let _ = agent.frame();
    assert_eq!(accent_pixels(&agent), on, "blink returns on-phase");

    // Typing while off must bring the caret straight back.
    let _ = agent
        .target_mut()
        .advance_timers(Duration::from_millis(530));
    agent.type_text("!")?;
    let _ = agent.frame();
    assert!(
        accent_pixels(&agent) >= on,
        "typing resets the blink to visible"
    );

    // Window inactive: no toggles fire, caret stays hidden.
    agent.set_window_focus(false)?;
    let _ = agent.target_mut().advance_timers(Duration::from_secs(3));
    let _ = agent.frame();
    assert_eq!(
        accent_pixels(&agent),
        off,
        "inactive window pauses the blink"
    );
    agent.set_window_focus(true)?;
    assert_eq!(accent_pixels(&agent), on, "reactivation restarts visible");
    Ok(())
}

#[test]
fn edit_menu_actions_replay_as_single_text_chords() -> Result<(), Box<dyn std::error::Error>> {
    // J3: menu Edit items drive the focused field exactly once.
    let mut agent = field_agent()?;
    assert!(
        agent
            .target_mut()
            .on_menu_action(ActionId::new("edit.select-all")),
        "select-all handled"
    );
    let _ = agent.frame();
    let field = &agent.target().app().field;
    assert_eq!(field.selection(), Some((0, 5)), "whole field selected");

    agent.type_text("x")?;
    assert_eq!(agent.target().app().field.text(), "x");
    assert!(
        agent
            .target_mut()
            .on_menu_action(ActionId::new("edit.undo")),
        "undo handled"
    );
    assert_eq!(
        agent.target().app().field.text(),
        "hello",
        "undo restores once (no double-apply)"
    );
    let _ = agent.press_key(Key::Tab);
    Ok(())
}
