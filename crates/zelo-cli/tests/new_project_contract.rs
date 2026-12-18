//! A01/A02/A09/A11/A14 regressions: generated projects import their app
//! correctly (binary module vs web library), exercise both themes, enforce
//! artifacts, make `web/build.sh` executable, and pass their own CI contract.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run_new(parent: &Path, name: &str, web: bool) -> Result<Output, Box<dyn std::error::Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_zelo"));
    command.arg("new").arg(name).arg("--path").arg(parent);
    if web {
        command.arg("--web");
    }
    Ok(command.output()?)
}

fn test_parent(tag: &str) -> PathBuf {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("zelo-contract-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&parent);
    parent
}

fn read(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(std::fs::read_to_string(path)?)
}

/// Shared target directory so the consumer builds reuse compiled framework
/// dependencies across test cases and runs.
fn consumer_target_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/generated-consumer")
}

fn run_cargo(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn std::error::Error>> {
    let target = consumer_target_dir();
    std::fs::create_dir_all(&target)?;
    let output = Command::new("cargo")
        .current_dir(dir)
        .args(args)
        .env("CARGO_TARGET_DIR", &target)
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .output()?;
    Ok(output)
}

fn assert_cargo_ok(
    dir: &Path,
    args: &[&str],
    label: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let output = run_cargo(dir, args)?;
    assert!(
        output.status.success(),
        "{label} failed in {}:\nstdout:\n{}\nstderr:\n{}",
        dir.display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

fn generate(parent: &Path, name: &str, web: bool) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let output = run_new(parent, name, web)?;
    assert!(
        output.status.success(),
        "zelo new failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let dir = parent.join(name);
    // Share the framework lockfile so generated builds resolve offline from
    // the same dependency versions the workspace already cached.
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    if lock.exists() {
        std::fs::copy(lock, dir.join("Cargo.lock"))?;
    }
    Ok(dir)
}

#[test]
fn generated_web_project_compiles_all_integration_tests() -> Result<(), Box<dyn std::error::Error>>
{
    let parent = test_parent("web-compile");
    let dir = generate(&parent, "webapp", true)?;
    // Every generated integration test now imports the library crate.
    for test in ["smoke", "verify", "inspect", "bench"] {
        let source = read(&dir.join(format!("tests/{test}.rs")))?;
        assert!(
            source.contains("use webapp::CounterApp;"),
            "tests/{test}.rs must import the web library app: {source}"
        );
        assert!(
            !source.contains("mod demo"),
            "web tests must not include the thin src/main.rs: {source}"
        );
    }
    // Compiles and runs the integration tests against the generated lib.
    assert_cargo_ok(
        &dir,
        &["test", "--no-fail-fast"],
        "generated web project cargo test",
    )?;
    Ok(())
}

/// Run the generated test binary with its own artifact root. Cargo's
/// build cache remains shared and a blocked output path cannot affect peers.
fn run_verify(dir: &Path, root: &Path) -> Result<Output, Box<dyn std::error::Error>> {
    let build = run_cargo(
        dir,
        &[
            "test",
            "--test",
            "verify",
            "--no-run",
            "--message-format=json",
        ],
    )?;
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let binary = String::from_utf8(build.stdout)?
        .lines()
        .filter_map(|line| {
            let item: serde_json::Value = serde_json::from_str(line).ok()?;
            (item["target"]["name"] == "verify").then_some(())?;
            item["executable"].as_str().map(PathBuf::from)
        })
        .next()
        .ok_or("missing generated verify executable")?;
    Ok(Command::new(binary)
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", root)
        .args(["--exact", "verify_report_is_clean", "--nocapture"])
        .output()?)
}

#[test]
fn generated_verify_light_and_dark_cells_render_distinct_themes()
-> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("verify-themes");
    let dir = generate(&parent, "demoapp", false)?;
    let lib = read(&dir.join("src/main.rs"))?;
    assert!(
        lib.contains("fn theme(&self) -> Theme") && lib.contains("Theme::for_dark(self.dark)"),
        "generated app overrides its theme from state: {lib}"
    );
    let verify = read(&dir.join("tests/verify.rs"))?;
    assert!(
        verify.contains("CounterApp::with_dark(cell.dark)"),
        "generated verify factory initializes the theme from cell.dark: {verify}"
    );
    assert!(
        !verify.contains("CounterApp::new(), cell.spec.size"),
        "the factory must not ignore cell.dark: {verify}"
    );
    let root = parent.join("artifacts");
    let output = run_verify(&dir, &root)?;
    assert!(output.status.success(), "{output:?}");
    let entry = std::fs::read_dir(root.join("zelo-verify"))?
        .next()
        .ok_or("no reports")??;
    let out = entry.path();
    for (index, width) in [360, 800, 1280, 360, 800, 1280].into_iter().enumerate() {
        let dpr = if index < 3 { 1 } else { 2 };
        let png = |n: usize, theme: &str| {
            std::fs::read(out.join(format!("{n:02}-w{width}-{theme}-{dpr}.00x.png")))
        };
        assert!(
            png(index, "light")? != png(index + 6, "dark")?,
            "identical themes at {width}/{dpr}"
        );
    }
    Ok(())
}

#[test]
fn generated_verify_fails_when_report_directory_is_unwritable()
-> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("strict-artifacts");
    let dir = generate(&parent, "demoapp", false)?;
    let verify = read(&dir.join("tests/verify.rs"))?;
    assert!(
        verify.contains(".strict_artifacts(true)"),
        "generated verify test must fail on artifact write failures: {verify}"
    );
    let root = parent.join("blocked");
    std::fs::create_dir_all(&root)?;
    std::fs::write(
        root.join("zelo-verify"),
        "a file cannot contain a report directory",
    )?;
    let output = run_verify(&dir, &root)?;
    assert!(
        !output.status.success(),
        "artifact conflict unexpectedly passed"
    );
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(log.contains("verify.artifact_failed"), "{log}");
    Ok(())
}

#[cfg(unix)]
#[test]
fn generated_web_build_script_is_directly_executable_on_unix()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let parent = test_parent("build-sh-mode");
    let dir = generate(&parent, "demoapp", true)?;
    let metadata = std::fs::metadata(dir.join("web/build.sh"))?;
    let mode = metadata.permissions().mode();
    assert!(
        mode & 0o111 != 0,
        "web/build.sh must be executable: mode {mode:o}"
    );
    Ok(())
}

#[test]
fn generated_application_passes_its_own_ci_contract() -> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("ci-contract");
    for (name, web) in [("deskapp", false), ("webcontract", true)] {
        let dir = generate(&parent, name, web)?;
        assert_cargo_ok(
            &dir,
            &["fmt", "--all", "--", "--check"],
            "cargo fmt --check",
        )?;
        assert_cargo_ok(
            &dir,
            &["clippy", "--all-targets", "--", "-D", "warnings"],
            "cargo clippy",
        )?;
        assert_cargo_ok(&dir, &["test"], "cargo test")?;
    }
    Ok(())
}

#[test]
fn generated_nested_web_crate_compiles_for_wasm() -> Result<(), Box<dyn std::error::Error>> {
    let dir = generate(&test_parent("nested-wasm"), "nested-app", true)?;
    let workflow = read(&dir.join(".github/workflows/ci.yml"))?;
    assert!(
        workflow
            .contains("cargo check --manifest-path web/Cargo.toml --target wasm32-unknown-unknown")
    );
    std::fs::copy(dir.join("Cargo.lock"), dir.join("web/Cargo.lock"))?;
    assert_cargo_ok(
        &dir,
        &[
            "check",
            "--manifest-path",
            "web/Cargo.toml",
            "--target",
            "wasm32-unknown-unknown",
        ],
        "generated WASM consumer",
    )
}

#[path = "new_project_contract/sysroot_names.rs"]
mod sysroot_names;
