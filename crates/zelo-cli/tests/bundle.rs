//! B5: `zelo bundle` layout and plist content against a fake built
//! binary in a temp project dir (no launching, no signing).

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(tag: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("zelo-bundle-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn fake_binary(project: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let debug = project.join("target/debug");
    std::fs::create_dir_all(&debug)?;
    std::fs::write(debug.join("counter"), b"fake-binary-bytes")?;
    Ok(())
}

fn run_bundle(
    project: &Path,
    extra: &[&str],
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_zelo"))
        .current_dir(project)
        .arg("bundle")
        .arg("--bin")
        .arg("counter")
        .args(extra)
        .output()?)
}

#[test]
fn bundle_layout_and_plist() -> Result<(), Box<dyn std::error::Error>> {
    let project = project("layout");
    fake_binary(&project)?;

    let output = run_bundle(&project, &[])?;
    assert!(
        output.status.success(),
        "bundle failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let app = project.join("target/bundle/Counter.app");
    let binary = app.join("Contents/MacOS/counter");
    assert_eq!(
        std::fs::read(&binary)?,
        b"fake-binary-bytes",
        "binary copied"
    );
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist"))?;
    for needle in [
        "<string>Counter</string>",
        "<string>counter</string>",
        "app.zelo.counter",
        "CFBundleExecutable",
        "CFBundleDisplayName",
    ] {
        assert!(plist.contains(needle), "plist contains {needle}: {plist}");
    }
    assert!(
        !plist.contains("CFBundleIconFile"),
        "no icon key without an icon: {plist}"
    );
    Ok(())
}

#[test]
fn missing_binary_and_missing_icon_fail_clearly() -> Result<(), Box<dyn std::error::Error>> {
    let project = project("missing");
    std::fs::create_dir_all(&project)?;

    let output = run_bundle(&project, &[])?;
    assert!(!output.status.success(), "no binary must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cargo build"), "{stderr}");

    fake_binary(&project)?;
    let output = run_bundle(&project, &["--icon", "nope.png"])?;
    assert!(!output.status.success(), "missing icon must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("does not exist"), "{stderr}");
    Ok(())
}
