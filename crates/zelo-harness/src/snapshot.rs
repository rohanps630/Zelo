//! Snapshot assertions for user apps (Task 7E): hash the presented surface
//! exactly the way the catalog goldens do — FNV-1a over the raw RGBA bytes,
//! stored as one `<width>x<height> <checksum>` line — compare it against
//! `<dir>/<name>.txt`, and on mismatch write the current frame to
//! `<name>.actual.png` beside the golden so the failure can be eyeballed.
//!
//! Regenerate goldens by passing `update = true` to
//! [`assert_snapshot_with`], or by running the test process with
//! `ZELO_UPDATE_GOLDEN=1` and calling [`assert_snapshot`].

use std::path::Path;

use crate::driver::{Agent, HarnessTarget};

/// FNV-1a over raw RGBA bytes: cheap, stable, and sensitive to one pixel.
/// The same checksum `crates/zelo/tests/golden.rs` pins the catalog with.
#[must_use]
pub fn surface_checksum(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Asserts the agent's current surface matches `<dir>/<name>.txt`.
///
/// `ZELO_UPDATE_GOLDEN=1` in the environment rewrites the golden instead of
/// comparing (the catalog convention); tests that must stay deterministic
/// should call [`assert_snapshot_with`] with an explicit flag. On mismatch
/// the error names both hashes (expected file line and rendered line) and
/// where the current frame was written (`<name>.actual.png` in `dir`).
pub fn assert_snapshot<T: HarnessTarget>(
    agent: &Agent<T>,
    name: &str,
    dir: &Path,
) -> Result<(), String> {
    assert_snapshot_with(
        agent,
        name,
        dir,
        std::env::var("ZELO_UPDATE_GOLDEN").is_ok(),
    )
}

/// [`assert_snapshot`] with an explicit update flag — `true` rewrites the
/// golden file (creating `dir` as needed) and always passes.
pub fn assert_snapshot_with<T: HarnessTarget>(
    agent: &Agent<T>,
    name: &str,
    dir: &Path,
    update: bool,
) -> Result<(), String> {
    let surface = agent.target().surface();
    let line = format!(
        "{}x{} {:016x}",
        surface.width(),
        surface.height(),
        surface_checksum(surface.pixels())
    );
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("snapshot {name}: cannot create {}: {error}", dir.display()))?;
    let path = dir.join(format!("{name}.txt"));
    if update {
        return std::fs::write(&path, format!("{line}\n"))
            .map_err(|error| format!("snapshot {name}: cannot write {}: {error}", path.display()));
    }
    let expected = std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "snapshot {name}: missing golden {}: {error}. \
             Regenerate with ZELO_UPDATE_GOLDEN=1",
            path.display()
        )
    })?;
    if expected.trim() == line {
        return Ok(());
    }
    let png_path = dir.join(format!("{name}.actual.png"));
    let note = match agent.write_png(&png_path) {
        Ok(()) => format!("current frame written to {}", png_path.display()),
        Err(error) => format!(
            "could not write current frame to {}: {error}",
            png_path.display()
        ),
    };
    Err(format!(
        "snapshot {name} mismatch: expected `{}` ({}), got `{line}`; {note}",
        expected.trim(),
        path.display()
    ))
}
