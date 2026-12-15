//! Task 7E snapshot assertions: a matching frame passes, a changed frame
//! fails naming both hashes and writing the current PNG, and the explicit
//! update flag rewrites the golden. Each test uses its own temp directory.

use std::path::PathBuf;

use zelo::prelude::*;
use zelo_harness::{Agent, assert_snapshot_with};

struct ParamApp {
    label: String,
}

impl App for ParamApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(12.0).gap(8.0).bg(theme.bg).children([
            text(self.label.clone())
                .fg(theme.text)
                .font_size(theme.font_lg),
            button_auto(&theme, "Save", ButtonVariant::Primary, true),
        ])
    }
}

fn agent(label: &str) -> Result<Agent<Runtime<ParamApp>>, Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(
            ParamApp {
                label: label.to_owned(),
            },
            Size::new(320.0, 200.0),
        ),
        1.0,
    );
    agent.wait_until_quiescent(8)?;
    Ok(agent)
}

fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zelo-snapshot-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn write_golden(agent: &Agent<Runtime<ParamApp>>, dir: &std::path::Path) {
    let result = assert_snapshot_with(agent, "main", dir, true);
    assert!(
        result.is_ok(),
        "writing the golden must succeed: {result:?}"
    );
}

#[test]
fn a_matching_frame_passes() -> Result<(), Box<dyn std::error::Error>> {
    let dir = test_dir("matching");
    let agent = agent("Before")?;
    write_golden(&agent, &dir);
    // Same frame again, now comparing: passes.
    let result = assert_snapshot_with(&agent, "main", &dir, false);
    assert!(result.is_ok(), "matching snapshot must pass: {result:?}");
    Ok(())
}

#[test]
fn a_changed_frame_fails_and_writes_the_current_png() -> Result<(), Box<dyn std::error::Error>> {
    let dir = test_dir("changed");
    let before = agent("Before")?;
    write_golden(&before, &dir);

    let after = agent("After")?;
    let result = assert_snapshot_with(&after, "main", &dir, false);
    assert!(result.is_err(), "a changed frame must fail the snapshot");
    if let Err(message) = result {
        assert!(
            message.contains("mismatch"),
            "names the mismatch: {message}"
        );
        assert!(
            message.contains("main.actual.png"),
            "names where the current PNG was written: {message}"
        );
    }
    assert!(
        dir.join("main.actual.png").exists(),
        "the actual frame PNG exists beside the golden"
    );
    Ok(())
}

#[test]
fn the_update_flag_rewrites_the_golden() -> Result<(), Box<dyn std::error::Error>> {
    let dir = test_dir("update");
    let before = agent("Before")?;
    write_golden(&before, &dir);
    let golden_before = std::fs::read_to_string(dir.join("main.txt"))?;

    let after = agent("After")?;
    write_golden(&after, &dir);
    let golden_after = std::fs::read_to_string(dir.join("main.txt"))?;
    assert_ne!(golden_before, golden_after, "the golden was rewritten");

    // And the rewritten golden now matches without updating.
    let result = assert_snapshot_with(&after, "main", &dir, false);
    assert!(result.is_ok(), "rewritten golden matches: {result:?}");
    Ok(())
}
