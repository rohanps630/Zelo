//! Tasks and responsive journeys, plus the Records table-chrome
//! checks (H6). Split from `journeys.rs` for the 550-line ratchet;
//! behaviour unchanged.

use std::path::{Path, PathBuf};
use std::time::Duration;

use zelo::harness::{AccessActionKind, Agent};
use zelo::prelude::*;

use super::journeys::{COMPACT, DESKTOP, JourneyResult, agent, check, png, rect_of, settle};
use super::panel::TaskState;
use super::state::ReferenceApp;

/// Advances the virtual timer clock in frame-sized steps so chained
/// ticks (scheduled from `on_message`) become due between steps —
/// one coarse advance only delivers ticks due at its start.
fn advance_steps(agent: &mut Agent<Runtime<ReferenceApp>>, steps: usize) {
    for _ in 0..steps {
        let _ = agent
            .target_mut()
            .advance_timers(Duration::from_millis(130));
        agent.frame();
    }
}

pub(super) fn tasks_journey(dir: &Path, written: &mut Vec<PathBuf>) -> JourneyResult<()> {
    let mut agent = agent(DESKTOP, true);
    settle(&mut agent, "tasks initial frame")?;
    agent.click_label("Tasks")?;
    settle(&mut agent, "tasks screen")?;
    check(
        agent.target().app().panel.is_some(),
        "entering Tasks mounts the panel",
    );
    // H6: the progress bar uses the available content width at 1280
    // (root padding 16px per side), not the old 320px cap.
    let bar = rect_of(&agent, "Export progress", Some(SemanticRole::ProgressBar));
    check(
        bar.is_some_and(|r| r.width > 320.0 && r.right() <= DESKTOP.width - 15.5),
        "export progress spans the available content width at 1280px",
    );

    // Run: progress advances on the virtual clock.
    agent.click_label("Start export")?;
    settle(&mut agent, "export started")?;
    advance_steps(&mut agent, 1);
    settle(&mut agent, "export at 20%")?;
    let panel = agent
        .target()
        .app()
        .panel
        .as_ref()
        .ok_or("panel present after start")?;
    check(
        panel.state == TaskState::Running && panel.progress == 20,
        "first tagged progress tick applies",
    );

    // Cancel: queued ticks must never apply afterwards.
    agent.click_label("Cancel export")?;
    settle(&mut agent, "export cancelled")?;
    let root = agent.target_mut();
    let _ = root.advance_timers(Duration::from_secs(2));
    settle(&mut agent, "export after cancel drains")?;
    let panel = agent
        .target()
        .app()
        .panel
        .as_ref()
        .ok_or("panel present after cancel")?;
    check(
        panel.state == TaskState::Cancelled && panel.progress == 20,
        "no late tick applies after cancel",
    );

    // Failure path: simulated failure surfaces as panel error + status.
    agent.click_label("Simulate failure")?;
    agent.click_label("Start export")?;
    settle(&mut agent, "failing export started")?;
    advance_steps(&mut agent, 4);
    settle(&mut agent, "failing export settled")?;
    let panel = agent
        .target()
        .app()
        .panel
        .as_ref()
        .ok_or("panel present after failure")?;
    check(
        panel.state == TaskState::Failed,
        "simulated failure lands as Failed",
    );
    check(
        panel
            .error
            .as_deref()
            .is_some_and(|e| e.contains("simulated")),
        "failure carries its error message",
    );
    // H6: the detail renders once (the red line under the actions);
    // the status line says only "Failed".
    let mentions = agent
        .arena()
        .iter()
        .filter(|(_, node)| {
            node.visible
                && node
                    .text
                    .as_deref()
                    .is_some_and(|t| t.contains("Export failed (simulated)"))
        })
        .count();
    check(
        mentions == 1,
        "failure detail is shown once, not duplicated",
    );
    let has_failed_status = agent
        .arena()
        .iter()
        .any(|(_, node)| node.visible && node.text.as_deref() == Some("Failed"));
    check(
        has_failed_status,
        "status line reads Failed without the detail",
    );
    png(&agent, dir, "tasks-failed-1280-dark", written)?;

    // Successful run to completion (failure injection off).
    agent.click_label("Simulate failure")?;
    agent.click_label("Start export")?;
    settle(&mut agent, "clean export started")?;
    advance_steps(&mut agent, 6);
    settle(&mut agent, "clean export done")?;
    let app = agent.target().app();
    let panel = app.panel.as_ref().ok_or("panel present after done")?;
    check(
        panel.state == TaskState::Done && panel.progress == 100,
        "clean export completes at 100%",
    );
    check(
        app.toast.as_deref() == Some("Export complete"),
        "completion raises the toast",
    );
    png(&agent, dir, "tasks-done-1280-dark", written)?;

    // Unmount mid-run: leaving Tasks drops the panel/slot; the rest of
    // the run's ticks are dropped and the mirrored status is frozen.
    if let Some(panel) = agent.target_mut().app_mut().panel.as_mut() {
        panel.simulate_failure = false;
    }
    agent.click_label("Start export")?;
    advance_steps(&mut agent, 2);
    settle(&mut agent, "export running before unmount")?;
    agent.click_label("Settings")?;
    settle(&mut agent, "tasks unmounted")?;
    let app = agent.target().app();
    check(app.panel.is_none(), "leaving Tasks unmounts the panel");
    check(
        app.task_status == "Running 40%",
        "mirrored status is captured at unmount",
    );
    let frozen = app.task_status.clone();
    let root = agent.target_mut();
    let _ = root.advance_timers(Duration::from_secs(2));
    settle(&mut agent, "late ticks after unmount drain")?;
    check(
        agent.target().app().task_status == frozen,
        "late results after unmount change nothing",
    );

    // Clean shutdown path: final event, then no delivery afterwards.
    agent.click_label("Tasks")?;
    settle(&mut agent, "tasks remounted")?;
    agent.click_label("Start export")?;
    agent.target_mut().shutdown();
    {
        let root = agent.target_mut();
        let _ = root.advance_timers(Duration::from_secs(2));
    }
    settle(&mut agent, "after shutdown")?;
    let root = agent.target();
    check(root.is_shutdown(), "runtime reports shutdown");
    check(
        root.app()
            .panel
            .as_ref()
            .is_some_and(|panel| panel.progress < 100),
        "no progress applies after shutdown",
    );
    Ok(())
}

pub(super) fn responsive_journey(dir: &Path, written: &mut Vec<PathBuf>) -> JourneyResult<()> {
    let mut agent = agent(DESKTOP, false);
    settle(&mut agent, "responsive initial")?;
    for (label, png_name) in [
        ("Settings", "responsive-settings-1280-light"),
        ("Records", "responsive-records-1280-light"),
        ("Tasks", "responsive-tasks-1280-light"),
    ] {
        agent.click_label(label)?;
        settle(&mut agent, &format!("responsive {label} at 1280"))?;
        png(&agent, dir, png_name, written)?;
    }
    agent.resize(COMPACT, 1.0)?;
    for (label, png_name) in [
        ("Settings", "responsive-settings-320-light"),
        ("Records", "responsive-records-320-light"),
        ("Tasks", "responsive-tasks-320-light"),
    ] {
        agent.click_label(label)?;
        settle(&mut agent, &format!("responsive {label} at 320"))?;
        png(&agent, dir, png_name, written)?;
    }
    // Dark at compact width as well (contrast paths differ per theme).
    agent.click_label("Settings")?;
    agent.click_label("Dark mode")?;
    settle(&mut agent, "responsive dark at 320")?;
    check(agent.target().app().dark, "theme toggles at compact width");
    png(&agent, dir, "responsive-settings-320-dark", written)?;
    Ok(())
}

/// H6: one attached table container — header, hairline divider and
/// body share the surface (no floating gap), and the header columns
/// line up with the body-row cells.
pub(super) fn records_table_checks(agent: &mut Agent<Runtime<ReferenceApp>>) -> JourneyResult<()> {
    let container = agent
        .arena()
        .iter()
        .find(|(_, node)| node.visible && node.label.as_deref() == Some("Records list"))
        .map(|(id, _)| id);
    check(container.is_some(), "records table container mounted");
    let rect_at = |path: &[usize]| -> Option<Rect> {
        let mut id = container?;
        for &index in path {
            id = agent.arena().get(id)?.children.get(index).copied()?;
        }
        zelo_core::effective_bounds(agent.arena(), id)
    };
    let header_rect = rect_at(&[0]);
    let attached = rect_at(&[2]).is_some_and(|body| {
        header_rect.is_some_and(|header| (body.y - header.bottom()).abs() <= 1.5)
    });
    check(attached, "table header attached to body (hairline only)");
    let aligned = |header_cell: usize, body_cell: usize| {
        rect_at(&[0, header_cell]).is_some_and(|header| {
            rect_at(&[2, 0, 0, 0, body_cell])
                .is_some_and(|cell| (header.right() - cell.right()).abs() <= 0.5)
        })
    };
    check(aligned(1, 1), "Size column aligned between header and rows");
    check(aligned(2, 2), "Kind column aligned between header and rows");
    Ok(())
}

/// H6: the interactive scrollbar is mounted for 1,000 rows; a press
/// on its track scrolls the list and keyboard stepping follows.
pub(super) fn records_scrollbar_checks(
    agent: &mut Agent<Runtime<ReferenceApp>>,
) -> JourneyResult<()> {
    check(
        rect_of(agent, "Records scrollbar", Some(SemanticRole::Slider)).is_some(),
        "records scrollbar mounted for 1,000 rows",
    );
    agent.click_label("Records scrollbar")?;
    settle(agent, "records scrollbar press")?;
    check(
        agent.target().app().list.offset() > 0.0,
        "pressing the scrollbar track scrolls the list",
    );
    let before_step = agent.target().app().list.offset();
    // The press above already focused the bar (clicks focus), so the
    // AT Focus action may report "already focused" — assert state.
    let _ = agent.access_action_on("Records scrollbar", AccessActionKind::Focus)?;
    check(
        agent.target().focused_label().as_deref() == Some("Records scrollbar"),
        "records scrollbar holds focus for stepping",
    );
    // Runtime step convention (shared with the catalog's step_bar):
    // ArrowUp increases, ArrowDown decreases.
    agent.press_key(Key::ArrowUp)?;
    settle(agent, "records scrollbar stepped")?;
    check(
        agent.target().app().list.offset() > before_step,
        "ArrowUp steps the scrollbar and the list follows",
    );
    agent.target_mut().app_mut().list.scroll_to_offset(0.0);
    settle(agent, "records scroll restored")?;
    Ok(())
}
