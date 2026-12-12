//! Headless journeys for the reference app (`--headless <journey>`).
//!
//! Each journey scripts the real runtime through the harness `Agent`,
//! asserts app state / focus / semantics, checks layout invariants at
//! every step, and writes PNGs for visual review. A journey returns
//! `Err` (nonzero CLI exit, failing test) on the first mismatch.

use std::path::{Path, PathBuf};

use zelo::harness::{AccessActionKind, Agent};
use zelo::prelude::*;

use super::state::{ReferenceApp, Screen};

pub(super) type JourneyResult<T> = Result<T, Box<dyn std::error::Error>>;

pub(super) const DESKTOP: Size = Size::new(1280.0, 800.0);
pub(super) const COMPACT: Size = Size::new(320.0, 640.0);

pub fn run(name: &str, png_dir: &Path) -> JourneyResult<Vec<PathBuf>> {
    std::fs::create_dir_all(png_dir)?;
    let names: Vec<&str> = if name == "all" {
        super::JOURNEY_NAMES.to_vec()
    } else if super::JOURNEY_NAMES.contains(&name) {
        vec![name]
    } else {
        return Err(format!(
            "unknown journey {name:?}; expected one of {} or all",
            super::JOURNEY_NAMES.join(", ")
        )
        .into());
    };
    let mut written = Vec::new();
    for journey in names {
        match journey {
            "settings" => settings_journey(png_dir, &mut written)?,
            "records" => records_journey(png_dir, &mut written)?,
            "palette" => palette_journey(png_dir, &mut written)?,
            "tasks" => super::journeys_tasks::tasks_journey(png_dir, &mut written)?,
            "responsive" => super::journeys_tasks::responsive_journey(png_dir, &mut written)?,
            _ => unreachable!("names are filtered above"),
        }
        println!("reference journey {journey}: ok");
    }
    Ok(written)
}

pub(super) fn agent(size: Size, dark: bool) -> Agent<Runtime<ReferenceApp>> {
    let mut runtime = Runtime::new(ReferenceApp::new(), size);
    runtime.app_mut().dark = dark;
    Agent::new(runtime, 1.0)
}

/// Journey assertion: a mismatch fails the CLI run (nonzero exit) and
/// the driving test, with the step name in the message.
pub(super) fn check(condition: bool, what: &str) {
    assert!(condition, "assertion failed: {what}");
}

pub(super) fn settle(agent: &mut Agent<Runtime<ReferenceApp>>, what: &str) -> JourneyResult<()> {
    agent.wait_until_quiescent(16)?;
    let violations = agent.check_invariants();
    if violations.is_empty() {
        Ok(())
    } else {
        Err(format!("{what}: invariant violations: {violations:?}").into())
    }
}

pub(super) fn png(
    agent: &Agent<Runtime<ReferenceApp>>,
    dir: &Path,
    name: &str,
    written: &mut Vec<PathBuf>,
) -> JourneyResult<()> {
    let path = dir.join(format!("{name}.png"));
    agent.write_png(&path)?;
    written.push(path);
    Ok(())
}

/// Index (among visible nodes carrying `label`) of the first whose
/// role matches — `field_with` paints its label as a text node with
/// the same label as the control, so plain `click_label` is ambiguous.
fn nth_of_role(agent: &Agent<Runtime<ReferenceApp>>, label: &str, role: SemanticRole) -> usize {
    let mut index = 0;
    let mut found = None;
    for (_, node) in agent.arena().iter() {
        if node.visible && node.label.as_deref() == Some(label) {
            if node.role == role && found.is_none() {
                found = Some(index);
            }
            index += 1;
        }
    }
    found.unwrap_or(usize::MAX)
}

/// Bounds of the first visible node carrying `label` (and `role` when
/// given) — for layout assertions the invariants alone cannot express
/// (overlay overlap, in-viewport text), checked against arena geometry.
pub(super) fn rect_of(
    agent: &Agent<Runtime<ReferenceApp>>,
    label: &str,
    role: Option<SemanticRole>,
) -> Option<Rect> {
    agent
        .arena()
        .iter()
        .find(|(_, node)| {
            node.visible
                && node.label.as_deref() == Some(label)
                && role.is_none_or(|role| node.role == role)
        })
        .map(|(_, node)| node.bounds)
}

fn click_field(agent: &mut Agent<Runtime<ReferenceApp>>, label: &str) -> JourneyResult<()> {
    let nth = nth_of_role(agent, label, SemanticRole::TextInput);
    check(nth != usize::MAX, &format!("field {label} present"));
    agent.click_label_nth(label, nth)?;
    check(
        agent.target().focused_label().as_deref() == Some(label),
        &format!("field {label} holds focus after click"),
    );
    Ok(())
}

fn settings_journey(dir: &Path, written: &mut Vec<PathBuf>) -> JourneyResult<()> {
    let mut agent = agent(DESKTOP, true);
    settle(&mut agent, "settings initial frame")?;
    check(
        agent.target().app().screen == Screen::Settings,
        "app starts on Settings",
    );
    // H6/toggles: switch state reads from the control itself (checked),
    // no caption needed — Notifications and Dark mode start on.
    let checked_of = |label: &str| {
        agent
            .arena()
            .iter()
            .find(|(_, node)| node.visible && node.label.as_deref() == Some(label))
            .and_then(|(_, node)| node.checked)
    };
    check(
        checked_of("Notifications") == Some(true),
        "Notifications switch reads on at rest",
    );
    check(
        checked_of("Dark mode") == Some(true),
        "Dark mode toggle reads on in the dark theme",
    );

    // Empty save: both required errors appear.
    agent.click_label("Save settings")?;
    settle(&mut agent, "settings after empty save")?;
    check(
        agent.target().app().name_error().is_some(),
        "empty name shows a required error",
    );
    check(
        agent.target().app().email_error().is_some(),
        "empty email shows a required error",
    );

    // Fill the name; enter a malformed email; save again.
    click_field(&mut agent, "Name")?;
    agent.type_text("Ada Lovelace")?;
    click_field(&mut agent, "Email")?;
    agent.type_text("not-an-email")?;
    agent.click_label("Save settings")?;
    settle(&mut agent, "settings after malformed email")?;
    check(
        agent.target().app().name_error().is_none(),
        "valid name clears its error",
    );
    check(
        agent
            .target()
            .app()
            .email_error()
            .is_some_and(|e| e.contains("valid email")),
        "malformed email shows the email error",
    );
    png(&agent, dir, "settings-errors-1280-dark", written)?;

    // Fix the email by keyboard (refocus, End, Backspace over the text).
    click_field(&mut agent, "Email")?;
    agent.press_key(Key::End)?;
    for _ in 0..12 {
        agent.press_key(Key::Backspace)?;
    }
    agent.type_text("ada@example.com")?;
    check(
        agent.target().app().email.text() == "ada@example.com",
        "email field holds the corrected address",
    );

    // Department select: open, pick Engineering, panel closes.
    // (field_with labels the trigger "Department"; option rows
    // duplicate their label on a text child, so clicks go through
    // the role-aware nth index helper.)
    agent.click_label_nth(
        "Department",
        nth_of_role(&agent, "Department", SemanticRole::ComboBox),
    )?;
    settle(&mut agent, "settings department open")?;
    check(agent.target().app().select_open, "select panel opens");
    let expanded = agent
        .arena()
        .iter()
        .any(|(_, node)| node.role == SemanticRole::ComboBox && node.expanded == Some(true));
    check(expanded, "open select announces expanded=true");
    agent.click_label_nth(
        "Engineering",
        nth_of_role(&agent, "Engineering", SemanticRole::MenuItem),
    )?;
    settle(&mut agent, "settings department chosen")?;
    check(
        agent.target().app().department == Some(1) && !agent.target().app().select_open,
        "choosing a department closes the panel and stores the value",
    );

    // Notifications switch off, then a successful save + toast.
    agent.click_label("Notifications")?;
    check(
        !agent.target().app().notify,
        "switch toggles notifications off",
    );
    agent.click_label("Save settings")?;
    settle(&mut agent, "settings saved")?;
    let app = agent.target().app();
    check(
        app.saved_summary
            .as_deref()
            .is_some_and(|s| s.contains("ada@example.com") && s.contains("Engineering")),
        "saved summary records fields, department, and switch state",
    );
    check(
        app.toast.as_deref() == Some("Settings saved"),
        "save raises the confirmation toast",
    );
    png(&agent, dir, "settings-1280-dark", written)?;

    // Split handle by keyboard: focus it via AT-style Focus, step it.
    let before = agent.target().app().split.ratio();
    check(
        agent.access_action_on("Settings split", AccessActionKind::Focus)?,
        "split handle accepts AT focus",
    );
    agent.press_key(Key::ArrowRight)?;
    settle(&mut agent, "settings split stepped")?;
    check(
        agent.target().app().split.ratio() > before,
        "ArrowRight steps the split ratio up",
    );

    // Compact + light passes.
    agent.resize(COMPACT, 1.0)?;
    settle(&mut agent, "settings at 320px")?;
    png(&agent, dir, "settings-320-dark", written)?;
    agent.resize(DESKTOP, 1.0)?;
    agent.click_label("Dark mode")?;
    settle(&mut agent, "settings light theme")?;
    check(!agent.target().app().dark, "theme toggle switches to light");
    png(&agent, dir, "settings-1280-light", written)?;
    Ok(())
}

fn records_journey(dir: &Path, written: &mut Vec<PathBuf>) -> JourneyResult<()> {
    let mut agent = agent(DESKTOP, true);
    settle(&mut agent, "records initial frame")?;
    agent.click_label("Records")?;
    settle(&mut agent, "records screen")?;
    check(
        agent.target().app().screen == Screen::Records,
        "Records tab selects the screen",
    );
    check(
        agent.target().app().records.len() == 1_000,
        "the table holds 1,000 records",
    );
    check(
        agent.arena().len() < 600,
        "virtualized table keeps the arena small (viewport rows only)",
    );

    // H6 table-chrome checks live in journeys_tasks (550-line ratchet).
    super::journeys_tasks::records_table_checks(&mut agent)?;

    // Sort by Size ascending: smallest first, header announces it.
    agent.click_label_nth("Size", nth_of_role(&agent, "Size", SemanticRole::Button))?;
    settle(&mut agent, "records sorted by size ascending")?;
    let app = agent.target().app();
    let min_size = app.records.iter().map(|r| r.size).min();
    let max_size = app.records.iter().map(|r| r.size).max();
    check(
        app.sort_column == Some(1) && !app.sort_descending,
        "size sort ascending",
    );
    check(
        app.record_at(0).map(|r| r.size) == min_size,
        "smallest record is first",
    );
    let header_desc = agent
        .arena()
        .iter()
        .find(|(_, node)| node.label.as_deref() == Some("Size"))
        .and_then(|(_, node)| node.description.clone());
    check(
        header_desc.as_deref() == Some("Sorted ascending"),
        "sort order is announced on the header",
    );

    // Toggle to descending: largest first.
    agent.click_label_nth("Size", nth_of_role(&agent, "Size", SemanticRole::Button))?;
    settle(&mut agent, "records sorted by size descending")?;
    let app = agent.target().app();
    check(app.sort_descending, "second click reverses the sort");
    check(
        app.record_at(0).map(|r| r.size) == max_size,
        "largest record is first after descending sort",
    );
    let first = app.record_at(0);
    let (first_id, first_label) = match first {
        Some(record) => (
            record.id,
            format!("{} {} {}", record.name, record.size, record.kind),
        ),
        None => (0, String::new()),
    };

    // Select by pointer, then walk selection by keyboard.
    agent.click_label(&first_label)?;
    settle(&mut agent, "records first row selected")?;
    check(
        agent.target().app().selected_id == Some(first_id),
        "clicking a row selects its record id",
    );
    let second_id = agent.target().app().record_at(1).map(|r| r.id);
    agent.press_key(Key::ArrowDown)?;
    settle(&mut agent, "records arrow-down selection")?;
    check(
        agent.target().app().selected_id == second_id && second_id != Some(first_id),
        "ArrowDown moves selection to the next row",
    );
    png(&agent, dir, "records-1280-dark", written)?;

    super::journeys_tasks::records_scrollbar_checks(&mut agent)?;

    // Confirm dialog: opens, traps Tab, Escape closes AND returns focus.
    agent.click_label("Delete selected")?;
    settle(&mut agent, "records confirm open")?;
    check(agent.target().app().confirm_open, "confirm dialog opens");
    agent.press_key(Key::Tab)?;
    let trapped = agent.target().focused_label();
    check(
        matches!(trapped.as_deref(), Some("Cancel") | Some("Delete")),
        "Tab is trapped inside the dialog",
    );
    agent.press_key(Key::Escape)?;
    settle(&mut agent, "records confirm escaped")?;
    check(
        !agent.target().app().confirm_open,
        "Escape closes the dialog",
    );
    check(
        agent.target().focused_label().as_deref() == Some("Delete selected"),
        "focus returns to the Delete button after Escape",
    );

    // Confirm for real: record removed (1,000 -> 999), selection
    // moves to the successor, toast raised.
    let successor_id = agent.target().app().record_at(2).map(|r| r.id);
    agent.click_label("Delete selected")?;
    agent.click_label("Delete")?;
    settle(&mut agent, "records after delete")?;
    let app = agent.target().app();
    check(
        app.records.len() == 999,
        "confirmed delete removes the record",
    );
    check(
        successor_id.is_some() && app.selected_id == successor_id,
        "selection moves to the successor record after delete",
    );
    check(
        app.toast.as_deref() == Some("Record deleted"),
        "delete raises the toast",
    );
    check(
        agent.target().focused_label().as_deref() == Some("Delete selected"),
        "focus returns to the Delete button after confirm",
    );
    check(
        rect_of(&agent, "Arrow keys move selection", None).is_some(),
        "keyboard hint is present at desktop width",
    );
    png(&agent, dir, "records-after-delete-1280-dark", written)?;

    // Compact: Kind column gone, invariants still clean, and while the
    // delete toast is still up neither the action row nor the pill may
    // clip or cover each other (Phase 7 review).
    agent.resize(COMPACT, 1.0)?;
    settle(&mut agent, "records at 320px")?;
    check(
        !agent
            .arena()
            .iter()
            .any(|(_, node)| node.label.as_deref() == Some("Kind")),
        "Kind column is dropped at 320px",
    );
    let delete_rect = rect_of(&agent, "Delete selected", Some(SemanticRole::Button));
    check(
        delete_rect.is_some_and(|r| {
            r.right() <= COMPACT.width + 0.5 && r.bottom() <= COMPACT.height + 0.5
        }),
        "Delete button is fully inside the 320px viewport",
    );
    let hint_rect = rect_of(&agent, "Arrow keys move selection", None);
    check(
        hint_rect.is_none_or(|r| r.right() <= COMPACT.width + 0.5),
        "keyboard hint is absent or fully inside the 320px viewport",
    );
    let toast_rect = rect_of(&agent, "Dismiss toast", Some(SemanticRole::Button));
    check(
        toast_rect.is_some(),
        "delete toast pill is mounted at 320px",
    );
    check(
        toast_rect
            .is_some_and(|pill| delete_rect.is_some_and(|button| pill.y >= button.bottom() - 0.5)),
        "toast pill clears the Delete button (no overlap at 320px)",
    );
    png(&agent, dir, "records-320-dark", written)?;
    Ok(())
}

fn palette_journey(dir: &Path, written: &mut Vec<PathBuf>) -> JourneyResult<()> {
    let mut agent = agent(DESKTOP, true);
    settle(&mut agent, "palette initial frame")?;

    // Shortcut: primary+K opens, field takes focus.
    agent.press_key_with(Key::Character('k'), Modifiers::primary())?;
    settle(&mut agent, "palette opened by shortcut")?;
    check(
        agent.target().app().palette_open,
        "Primary+K opens the palette",
    );
    check(
        agent.target().focused_label().as_deref() == Some("Command search"),
        "palette field holds focus after opening",
    );
    png(&agent, dir, "palette-1280-dark", written)?;

    // Filter to the delete command; Enter runs it (no selection -> toast).
    agent.type_text("del")?;
    settle(&mut agent, "palette filtered")?;
    let filtered = agent.target().app().palette_commands();
    check(
        filtered.len() == 1,
        "typing filters the command list to one match",
    );
    agent.press_key(Key::Enter)?;
    settle(&mut agent, "palette command run")?;
    let app = agent.target().app();
    check(!app.palette_open, "Enter closes the palette after running");
    check(
        app.toast.as_deref() == Some("Select a record first"),
        "running delete with no selection toasts instead of failing",
    );
    check(
        agent.target().focused_label().as_deref() == Some("Open commands"),
        "focus returns to the palette button after running",
    );

    // Reopen by button, filter to Tasks, run with Enter.
    agent.click_label("Open commands")?;
    settle(&mut agent, "palette reopened")?;
    check(
        agent.target().app().palette_open,
        "button reopens the palette",
    );
    agent.type_text("tasks")?;
    agent.press_key(Key::Enter)?;
    settle(&mut agent, "palette navigates to tasks")?;
    check(
        agent.target().app().screen == Screen::Tasks,
        "Enter runs the Go to Tasks command",
    );

    // Escape path: closes and restores focus to the button.
    agent.click_label("Open commands")?;
    settle(&mut agent, "palette reopened for escape")?;
    agent.press_key(Key::Escape)?;
    settle(&mut agent, "palette escaped")?;
    check(
        !agent.target().app().palette_open,
        "Escape closes the palette",
    );
    check(
        agent.target().focused_label().as_deref() == Some("Open commands"),
        "focus returns to the palette button after Escape",
    );
    Ok(())
}
