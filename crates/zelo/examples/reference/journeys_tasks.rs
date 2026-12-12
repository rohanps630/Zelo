//! Tasks and responsive journeys. Split from `journeys.rs` for the
//! 550-line ratchet; behaviour unchanged.

use std::path::{Path, PathBuf};
use std::time::Duration;

use zelo::harness::Agent;
use zelo::prelude::*;

use super::journeys::{COMPACT, DESKTOP, JourneyResult, agent, check, png, settle};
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
