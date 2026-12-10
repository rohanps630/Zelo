//! CLI smoke tests (T31b): the real binary's doctor and help paths.

use std::process::Command;

#[test]
fn doctor_exits_zero_on_healthy_probe() -> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_zelo"))
        .arg("doctor")
        .output()?;
    assert!(
        out.status.success(),
        "doctor must succeed on a healthy probe: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("widget probe: ok"), "stdout: {stdout}");
    assert!(stdout.contains("zelo-gpu"), "crate list includes zelo-gpu");
    assert!(stdout.contains("zelo-web"), "crate list includes zelo-web");
    Ok(())
}

#[test]
fn help_lists_doctor_and_check() -> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_zelo"))
        .arg("--help")
        .output()?;
    assert!(out.status.success(), "--help must succeed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("doctor"), "help mentions doctor: {stdout}");
    assert!(stdout.contains("check"), "help mentions check: {stdout}");
    Ok(())
}
