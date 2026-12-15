//! `zelo new <name>` — scaffold a lean app project against this checkout
//! (Task 8). Two dependency modes:
//!
//! - `--dep path` (default): `zelo` points at this checkout by absolute
//!   path. Builds only on this machine, so the generated CI workflow says
//!   so and cannot pass until the dependency is switched.
//! - `--dep git`: `zelo` points at the repository from the root
//!   `Cargo.toml` `[workspace.package]` at the current checkout's HEAD
//!   revision, so the generated CI workflow can build anywhere.

use std::path::{Path, PathBuf};

/// Where the generated project's `zelo` dependency points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum DepMode {
    /// This checkout, by absolute path (local machines only).
    Path,
    /// The framework repository at this checkout's HEAD revision.
    Git,
}

impl std::fmt::Display for DepMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Path => "path",
            Self::Git => "git",
        })
    }
}

/// Creates the project `<parent>/<name>` (or `./<name>`) and returns its
/// directory. Refuses an existing non-empty directory.
pub fn run_new(name: &str, parent: Option<&Path>, dep: DepMode) -> Result<PathBuf, String> {
    validate_name(name)?;
    let dir = match parent {
        Some(parent) => parent.join(name),
        None => PathBuf::from(name),
    };
    if dir.exists() {
        if !dir.is_dir() {
            return Err(format!(
                "cannot create project at {}: path exists and is not a directory",
                dir.display()
            ));
        }
        let mut entries = std::fs::read_dir(&dir)
            .map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
        if entries.next().is_some() {
            return Err(format!(
                "refusing to overwrite non-empty directory {}",
                dir.display()
            ));
        }
    }

    let checkout = checkout_root();
    let checkout_text = checkout
        .to_str()
        .ok_or_else(|| format!("checkout path {} is not valid UTF-8", checkout.display()))?
        .to_owned();
    let (dep_line, dev_dep_line) = match dep {
        DepMode::Path => {
            let path = format!("{checkout_text}/crates/zelo");
            (
                format!("zelo = {{ path = \"{path}\", default-features = false }}"),
                format!(
                    "zelo = {{ path = \"{path}\", default-features = false, features = [\"harness\"] }}"
                ),
            )
        }
        DepMode::Git => {
            let repository = repository_url(&checkout)?;
            let rev = head_rev(&checkout)?;
            (
                format!(
                    "zelo = {{ git = \"{repository}\", rev = \"{rev}\", default-features = false }}"
                ),
                format!(
                    "zelo = {{ git = \"{repository}\", rev = \"{rev}\", default-features = false, features = [\"harness\"] }}"
                ),
            )
        }
    };

    let files: Vec<(PathBuf, String)> = vec![
        (
            dir.join("Cargo.toml"),
            CARGO_TOML
                .replace("__NAME__", name)
                .replace("__DEP_LINE__", &dep_line)
                .replace("__DEV_DEP_LINE__", &dev_dep_line),
        ),
        (dir.join("src/main.rs"), MAIN_RS.to_owned()),
        (dir.join("tests/smoke.rs"), SMOKE_RS.to_owned()),
        (dir.join("tests/verify.rs"), VERIFY_RS.to_owned()),
        (dir.join("tests/inspect.rs"), INSPECT_RS.to_owned()),
        (dir.join("tests/bench.rs"), BENCH_RS.to_owned()),
        (dir.join(".github/workflows/ci.yml"), workflow(dep)),
        (
            dir.join("AGENTS.md"),
            AGENTS_MD
                .replace("__NAME__", name)
                .replace("__CHECKOUT__", &checkout_text),
        ),
        (dir.join("CLAUDE.md"), "@AGENTS.md\n".to_owned()),
        (dir.join(".gitignore"), "/target\n".to_owned()),
    ];
    for (path, content) in &files {
        if let Some(parent_dir) = path.parent() {
            std::fs::create_dir_all(parent_dir)
                .map_err(|error| format!("cannot create {}: {error}", parent_dir.display()))?;
        }
        std::fs::write(path, content)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    }
    Ok(dir)
}

fn validate_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let valid_first = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    let valid_rest = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid_first || !valid_rest {
        return Err(format!(
            "invalid project name {name:?}: use letters, digits, '-' and '_', \
             starting with a letter or '_'"
        ));
    }
    Ok(())
}

/// This checkout's root, resolved from the CLI's compile-time manifest dir.
fn checkout_root() -> PathBuf {
    let joined = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    std::fs::canonicalize(&joined).unwrap_or(joined)
}

/// `repository` from `[workspace.package]` in the root `Cargo.toml`.
fn repository_url(checkout: &Path) -> Result<String, String> {
    let manifest = checkout.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)
        .map_err(|error| format!("cannot read {}: {error}", manifest.display()))?;
    let mut in_package = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[workspace.package]";
            continue;
        }
        if in_package
            && trimmed.starts_with("repository")
            && let Some(start) = trimmed.find('"')
            && let Some(end) = trimmed.rfind('"')
            && end > start
        {
            return Ok(trimmed[start + 1..end].to_owned());
        }
    }
    Err(format!(
        "no repository in [workspace.package] of {}; use --dep path instead",
        manifest.display()
    ))
}

/// HEAD revision of `checkout`, via `git rev-parse HEAD`.
fn head_rev(checkout: &Path) -> Result<String, String> {
    let output = std::process::Command::new("git")
        .args(["-C", &checkout.to_string_lossy(), "rev-parse", "HEAD"])
        .output()
        .map_err(|error| {
            format!(
                "cannot run `git rev-parse HEAD` in {}: {error}",
                checkout.display()
            )
        })?;
    if !output.status.success() {
        return Err(format!(
            "`git rev-parse HEAD` failed in {}: {}",
            checkout.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let rev = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if rev.is_empty() {
        return Err(format!(
            "`git rev-parse HEAD` returned nothing in {}",
            checkout.display()
        ));
    }
    Ok(rev)
}

fn workflow(dep: DepMode) -> String {
    let header = match dep {
        DepMode::Path => {
            "\
# Generated by `zelo new --dep path`: the `zelo` dependency points at a
# local checkout by absolute path, so this workflow cannot build in CI.
# Switch Cargo.toml to `--dep git` (or point it at a published/path
# dependency) before relying on CI.
"
        }
        DepMode::Git => {
            "\
# Generated by `zelo new --dep git`.
# If this repository is private, CI needs a token with read access to the
# framework repository — configure it as a secret; never commit one.
"
        }
    };
    format!(
        "{header}name: ci\non: [push, pull_request]\njobs:\n  check:\n    strategy:\n      fail-fast: false\n      matrix:\n        os: [macos-latest, ubuntu-latest]\n    runs-on: ${{{{ matrix.os }}}}\n    steps:\n      - uses: actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4 (v4.4.0)\n      - uses: dtolnay/rust-toolchain@df2a88e9fe4098bad09cb42c3dec7187f15861fc # master\n        with:\n          toolchain: \"1.88\"\n          components: rustfmt, clippy\n      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2 (v2.9.3)\n      - name: Linux system libraries\n        if: runner.os == 'Linux'\n        run: |\n          sudo apt-get update\n          sudo apt-get install -y pkg-config libfontconfig1-dev libgtk-3-dev libxdo-dev\n      - run: cargo fmt --all -- --check\n      - run: cargo clippy --all-targets -- -D warnings\n      - run: cargo test\n"
    )
}

const CARGO_TOML: &str = "\
[package]
name = \"__NAME__\"
version = \"0.1.0\"
edition = \"2024\"

[dependencies]
__DEP_LINE__

[dev-dependencies]
__DEV_DEP_LINE__

# An empty workspace table, so this project still builds when generated
# inside another workspace's directory tree (including a target/ dir).
[workspace]
";

const MAIN_RS: &str = r##"use std::process::ExitCode;

use zelo::prelude::*;
/// Typed payloads a control can deliver (D1); the instance is the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Add,
    Clear,
}

/// Counter plus text field: the whole app shape in one file.
pub struct CounterApp {
    pub count: u32,
    pub draft: TextEdit,
}

impl CounterApp {
    #[must_use]
    pub fn new() -> Self {
        Self { count: 0, draft: TextEdit::single_line().with_label("Note") }
    }
}
impl App for CounterApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(theme.space_xl).gap(theme.space_md).children([
            text(format!("Count: {}", self.count)).fg(theme.text).font_size(theme.font_lg),
            button("Add one").on_press(Msg::Add),
            self.draft.view_auto(&theme, true).w(300.0),
            button("Clear").on_press(Msg::Clear),
        ])
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.draft, &event).into()
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        // Element messages rebuild automatically (D2), so `None` is enough.
        if message.downcast_ref::<Msg>() == Some(&Msg::Add) {
            self.count = self.count.saturating_add(1);
        } else if message.downcast_ref::<Msg>() == Some(&Msg::Clear) {
            self.count = 0;
            self.draft.set_text("");
        }
        Update::None
    }
}

pub fn main() -> ExitCode {
    let options = WindowOptions::new("Counter").size(420.0, 320.0);
    match run(options, CounterApp::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("counter error: {error}");
            ExitCode::FAILURE
        }
    }
}
"##;

const SMOKE_RS: &str = r##"use zelo::harness::{Agent, check_invariants};
use zelo::prelude::*;

#[path = "../src/main.rs"]
mod demo;

use demo::CounterApp;

#[test]
fn click_add_and_invariants_clean() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(
        Runtime::new(CounterApp::new(), Size::new(420.0, 320.0)),
        1.0,
    );
    agent.frame();
    agent.click_label("Add one")?;
    assert_eq!(agent.target().app().count, 1);
    let viewport = Rect::new(0.0, 0.0, 420.0, 320.0);
    let violations = check_invariants(agent.arena(), viewport);
    assert!(violations.is_empty(), "{violations:?}");
    Ok(())
}
"##;

const VERIFY_RS: &str = r##"use zelo::harness::{Agent, VerifyOptions, verify_app};
use zelo::prelude::*;

#[path = "../src/main.rs"]
mod demo;

use demo::CounterApp;

#[test]
fn verify_report_is_clean() -> Result<(), String> {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(CounterApp::new(), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new(env!("CARGO_PKG_NAME")).write_pngs(false),
    );
    report.assert_clean()
}

#[test]
fn main_screen_snapshot() -> Result<(), String> {
    let mut agent = Agent::new(
        Runtime::new(CounterApp::new(), Size::new(420.0, 320.0)),
        1.0,
    );
    let _ = agent.frame();
    let dir = std::path::Path::new("snapshots");
    // First run records the golden; later runs compare against it
    // (ZELO_UPDATE_GOLDEN=1 forces a rewrite).
    let update = !dir.join("main.txt").exists()
        || std::env::var("ZELO_UPDATE_GOLDEN").is_ok();
    zelo::harness::assert_snapshot_with(&agent, "main", dir, update)
}
"##;

const INSPECT_RS: &str = r##"use zelo::harness::{Agent, InspectTopic, inspect};
use zelo::prelude::*;

#[path = "../src/main.rs"]
mod demo;

use demo::CounterApp;

#[test]
#[ignore = "prints inspect dumps; run with: cargo test --test inspect -- --ignored --nocapture"]
fn print_inspect_topics() {
    let mut agent = Agent::new(
        Runtime::new(CounterApp::new(), Size::new(420.0, 320.0)),
        1.0,
    );
    let _ = agent.frame();
    for topic in [
        InspectTopic::Tree,
        InspectTopic::Layout,
        InspectTopic::Focus,
        InspectTopic::A11y,
        InspectTopic::Diagnostics,
    ] {
        println!("{}", inspect(&agent, topic));
    }
}
"##;

const BENCH_RS: &str = r##"use zelo::harness::{Agent, BenchOptions, bench_app};
use zelo::prelude::*;

#[path = "../src/main.rs"]
mod demo;

use demo::CounterApp;

#[test]
#[ignore = "prints the frame benchmark report; run with: cargo test --release --test bench -- --ignored --nocapture"]
fn print_bench_report() {
    let report = bench_app(
        |opts| Agent::new(Runtime::new(CounterApp::new(), opts.viewport), opts.dpr),
        &BenchOptions::new(),
    );
    println!("{}", report.to_json());
}
"##;

const AGENTS_MD: &str = "\
# __NAME__ — a Zelo app\n\
\n\
Generated by `zelo new` against the framework checkout at `__CHECKOUT__`.\n\
`CLAUDE.md` just includes this file.\n\
\n\
## The loop\n\
\n\
1. Edit `src/main.rs`.\n\
2. Run `cargo test` (smoke + verify suites drive the real runtime headlessly).\n\
3. Read `target/zelo-verify/<name>/report.json` for ranked codes, fixes and sites.\n\
4. Look at the PNGs in `target/zelo-verify/<name>/` (one per matrix cell).\n\
\n\
Benchmarks: `cargo test --release --test bench -- --ignored --nocapture`\nprints cold/hover/scroll/idle timings.\nFor quick eyes-on dumps: `cargo test --test inspect -- --ignored --nocapture`\n\
prints the tree/layout/focus/a11y/diagnostics JSON for the settled app.\n\
\n\
## Never guess an API\n\
\n\
Check the brief first: `__CHECKOUT__/docs/API_BRIEF.md` (every prelude export\n\
and public `El`/`Cx`/`App`/`TextEdit`/`Theme` method, one line each).\n\
The compact machine-readable version: `__CHECKOUT__/docs/llms.txt`.\n\
If something is not in the brief, it does not exist yet — do not invent it.\n\
\n\
## Five rules\n\
\n\
1. Key dynamic lists: every row gets `.key(<stable id>)`; unkeyed lists\n\
   shift identity by slot when they change size.\n\
2. `*_auto` widgets: state-free controls paint hover/press/focus\n\
   declaratively; reach for styled forms only when tree shape depends on it.\n\
3. `on_press` for data: a control that carries a payload (a row id, a\n\
   command) delivers a typed message to `on_message` — never encode data\n\
   in action strings or labels.\n\
4. `edit_field` for text: `cx.edit_field(&mut self.draft, &event).into()`\n\
   routes typing by the field's instance id; no key paths, no label routing.\n\
5. `cx.theme()`: read the ambient theme from `Cx` in `view()` and handlers;\n\
   widgets take `&Theme` explicitly.\n\
\n\
## Errors\n\
\n\
Every framework mistake maps to a `ZELO-NNN` code with guidance:\n\
`__CHECKOUT__/docs/ERRORS.md`. Match the code from `report.json` or\n\
`Runtime::diagnostics()` there before changing code.\n\
\n\
## Dependencies\n\
\n\
`zelo new --dep path` (the default) points `zelo` at the local checkout by\n\
absolute path and only builds on this machine; its generated CI workflow\n\
says so. `zelo new --dep git` pins the framework repository at the current\n\
checkout's HEAD revision, which CI can build (private repos need a token\nsecret — never commit one).\n";
