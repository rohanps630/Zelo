//! Task 8 generator tests: drive the built `zelo` binary into temp dirs
//! under `target/`, assert the generated file set and contents for both
//! dependency modes, and assert refusal over a non-empty directory.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run_new(parent: &Path, name: &str, git: bool) -> Result<Output, Box<dyn std::error::Error>> {
    run_new_web(parent, name, git, false)
}

fn run_new_web(
    parent: &Path,
    name: &str,
    git: bool,
    web: bool,
) -> Result<Output, Box<dyn std::error::Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_zelo"));
    command.arg("new").arg(name).arg("--path").arg(parent);
    if git {
        command.arg("--dep").arg("git");
    }
    if web {
        command.arg("--web");
    }
    Ok(command.output()?)
}

fn test_parent(tag: &str) -> PathBuf {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("zelo-new-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&parent);
    parent
}

fn read(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(std::fs::read_to_string(path)?)
}

#[test]
fn path_mode_generates_the_full_project() -> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("path");
    let output = run_new(&parent, "demoapp", false)?;
    assert!(
        output.status.success(),
        "zelo new failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let dir = parent.join("demoapp");
    for relative in [
        "Cargo.toml",
        "src/main.rs",
        "tests/smoke.rs",
        "tests/verify.rs",
        "tests/inspect.rs",
        "tests/bench.rs",
        ".github/workflows/ci.yml",
        "AGENTS.md",
        "CLAUDE.md",
        ".gitignore",
    ] {
        assert!(dir.join(relative).exists(), "missing {relative}");
    }

    let manifest = read(&dir.join("Cargo.toml"))?;
    assert!(manifest.contains("crates/zelo"), "{manifest}");
    assert!(manifest.contains("default-features = false"), "{manifest}");
    assert!(manifest.contains("features = [\"harness\"]"), "{manifest}");
    assert!(manifest.contains("[workspace]"), "{manifest}");

    let workflow = read(&dir.join(".github/workflows/ci.yml"))?;
    assert!(workflow.contains("cannot build in CI"), "{workflow}");
    assert!(
        workflow.contains("cargo fmt --all -- --check"),
        "{workflow}"
    );
    assert!(
        workflow.contains("cargo clippy --all-targets -- -D warnings"),
        "{workflow}"
    );
    assert!(workflow.contains("cargo test"), "{workflow}");
    assert!(workflow.contains("macos-latest"), "{workflow}");
    assert!(workflow.contains("ubuntu-latest"), "{workflow}");
    assert!(workflow.contains("libfontconfig1-dev"), "{workflow}");
    assert!(
        workflow.contains("actions/checkout@11d5960a326750d5838078e36cf38b85af677262"),
        "actions pinned by SHA like this repo: {workflow}"
    );

    let agents = read(&dir.join("AGENTS.md"))?;
    for needle in [
        "edit_field",
        "on_press",
        "cx.theme()",
        "API_BRIEF.md",
        "ERRORS.md",
    ] {
        assert!(agents.contains(needle), "AGENTS.md mentions {needle}");
    }
    assert_eq!(read(&dir.join("CLAUDE.md"))?.trim(), "@AGENTS.md");

    let main_rs = read(&dir.join("src/main.rs"))?;
    assert!(
        main_rs.lines().count() < 60,
        "template main stays under 60 lines: {}",
        main_rs.lines().count()
    );
    Ok(())
}

#[test]
fn generated_verify_example_matches_documented_artifact_workflow()
-> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("verify-workflow");
    let output = run_new(&parent, "demoapp", false)?;
    assert!(
        output.status.success(),
        "zelo new failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let dir = parent.join("demoapp");
    let verify = read(&dir.join("tests/verify.rs"))?;
    assert!(
        verify.contains(".write_pngs(true)"),
        "generated verify test enables the advertised PNGs: {verify}"
    );
    assert!(
        !verify.contains(".write_pngs(false)"),
        "generated verify test must not disable PNGs"
    );
    assert!(
        verify.contains("println!") && verify.contains("report.output_dir"),
        "generated verify test prints its report directory: {verify}"
    );

    let agents = read(&dir.join("AGENTS.md"))?;
    assert!(
        agents.contains("cargo test --test verify -- --nocapture"),
        "generated AGENTS.md documents the command that shows the report path: {agents}"
    );
    assert!(
        agents.contains("PNG"),
        "generated AGENTS.md advertises PNGs"
    );

    let llms = read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/llms.txt"))?;
    assert!(
        llms.contains("cargo test --test verify -- --nocapture"),
        "docs/llms.txt documents the test-output command: {llms}"
    );
    Ok(())
}

#[test]
fn git_mode_pins_the_repository_at_head() -> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("git");
    let output = run_new(&parent, "demoapp", true)?;
    assert!(
        output.status.success(),
        "zelo new --dep git failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let dir = parent.join("demoapp");
    let manifest = read(&dir.join("Cargo.toml"))?;
    assert!(
        manifest.contains("github.com/rohanps630/Zelo"),
        "repository from workspace.package: {manifest}"
    );
    let rev_line = manifest
        .lines()
        .find(|line| line.contains("rev = "))
        .unwrap_or_default();
    let rev = rev_line
        .split("rev = \"")
        .nth(1)
        .unwrap_or_default()
        .split('"')
        .next()
        .unwrap_or_default();
    assert_eq!(rev.len(), 40, "full HEAD sha in: {rev_line}");
    assert!(rev.chars().all(|c| c.is_ascii_hexdigit()), "{rev}");

    let workflow = read(&dir.join(".github/workflows/ci.yml"))?;
    assert!(
        workflow.contains("token"),
        "private-repo token note: {workflow}"
    );
    assert!(
        !workflow.contains("cannot build in CI"),
        "git mode builds in CI: {workflow}"
    );
    Ok(())
}

#[test]
fn refuses_a_non_empty_directory() -> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("refuse");
    let dir = parent.join("demoapp");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("keep.txt"), "precious")?;

    let output = run_new(&parent, "demoapp", false)?;
    assert!(!output.status.success(), "must refuse, got success");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("refusing to overwrite"), "{stderr}");
    assert_eq!(read(&dir.join("keep.txt"))?, "precious", "untouched");
    Ok(())
}

#[test]
fn web_flag_writes_the_web_crate() -> Result<(), Box<dyn std::error::Error>> {
    let parent = test_parent("web");
    let output = run_new_web(&parent, "demoapp", false, true)?;
    assert!(
        output.status.success(),
        "zelo new --web failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let dir = parent.join("demoapp");
    for relative in [
        "src/lib.rs",
        "web/Cargo.toml",
        "web/src/lib.rs",
        "web/index.html",
        "web/build.sh",
        "web/README.md",
    ] {
        assert!(dir.join(relative).exists(), "missing {relative}");
    }
    // Root crate stays the same app: lib carries it, bin stays thin.
    let lib = read(&dir.join("src/lib.rs"))?;
    assert!(lib.contains("pub struct CounterApp"), "{lib}");
    let main_rs = read(&dir.join("src/main.rs"))?;
    assert!(
        main_rs.contains("::main()"),
        "thin bin delegates to lib: {main_rs}"
    );

    let web_toml = read(&dir.join("web/Cargo.toml"))?;
    assert!(web_toml.contains("demoapp-web"), "{web_toml}");
    assert!(web_toml.contains("zelo-web"), "{web_toml}");
    assert!(web_toml.contains("path = \"..\""), "{web_toml}");

    let web_lib = read(&dir.join("web/src/lib.rs"))?;
    assert!(web_lib.contains("zelo_web::mount"), "{web_lib}");
    assert!(web_lib.contains("demoapp::CounterApp"), "{web_lib}");

    let readme = read(&dir.join("web/README.md"))?;
    assert!(readme.contains("Experimental"), "{readme}");
    Ok(())
}
