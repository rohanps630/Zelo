//! File templates written by `zelo new` (split out of `new.rs` for the
//! per-file LOC ratchet).

pub(super) const CARGO_TOML: &str = "\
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

pub(super) const MAIN_RS: &str = r##"use std::process::ExitCode;

use zelo::prelude::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Add,
    Clear,
}
pub struct CounterApp {
    pub count: u32,
    pub draft: TextEdit,
    pub dark: bool,
}
#[allow(clippy::new_without_default)]
impl CounterApp {
    pub fn new() -> Self {
        Self { count: 0, draft: TextEdit::single_line().with_label("Note"), dark: true }
    }
    pub fn with_dark(dark: bool) -> Self {
        Self { dark, ..Self::new() }
    }
}
impl App for CounterApp {
    fn theme(&self) -> Theme {
        Theme::for_dark(self.dark)
    }
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").p(theme.space_xl).gap(theme.space_md).children([
            text(format!("Count: {}", self.count)).fg(theme.text).font_size(theme.font_lg),
            button_auto(&theme, "Add one", ButtonVariant::Primary, true).on_press(Msg::Add),
            self.draft.view_auto(&theme, true).w(300.0),
            button_auto(&theme, "Clear", ButtonVariant::Secondary, true).on_press(Msg::Clear),
        ])
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.draft, &event).into()
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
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

pub(super) const SMOKE_RS: &str = r##"use zelo::harness::{Agent, check_invariants};
use zelo::prelude::*;

__APP_IMPORT__
#[test]
fn click_add_and_invariants_clean() -> Result<(), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(Runtime::new(CounterApp::new(), Size::new(420.0, 320.0)), 1.0);
    agent.frame();
    agent.click_label("Add one")?;
    assert_eq!(agent.target().app().count, 1);
    let viewport = Rect::new(0.0, 0.0, 420.0, 320.0);
    let violations = check_invariants(agent.arena(), viewport);
    assert!(violations.is_empty(), "{violations:?}");
    Ok(())
}

#[test]
fn generated_clear_resets_count_and_text() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = CounterApp::new();
    app.draft.set_text("draft");
    let mut agent = Agent::new(Runtime::new(app, Size::new(420.0, 320.0)), 1.0);
    agent.frame();
    agent.click_label("Add one")?;
    assert_eq!(agent.target().app().count, 1);
    agent.click_label("Clear")?;
    assert_eq!(agent.target().app().count, 0);
    assert!(agent.target().app().draft.text().is_empty());
    Ok(())
}

#[test]
fn scaffold_buttons_have_contrast_in_both_themes() -> Result<(), String> {
    for dark in [false, true] {
        let app = CounterApp::with_dark(dark);
        let mut agent = Agent::new(Runtime::new(app, Size::new(420.0, 320.0)), 1.0);
        agent.frame();
        for label in ["Add one", "Clear"] {
            let (_, node) = agent
                .arena()
                .iter()
                .find(|(_, node)| node.label.as_deref() == Some(label))
                .ok_or_else(|| format!("missing {label}"))?;
            let fg = node.fg_color.ok_or("missing button foreground")?;
            let bg = node.bg_color.ok_or("missing button background")?;
            assert!(fg.over(bg).contrast_ratio(bg) >= 4.5, "{label} dark={dark}");
        }
    }
    Ok(())
}
"##;

pub(super) const VERIFY_RS: &str = r##"use zelo::harness::{Agent, VerifyOptions, verify_app};
use zelo::prelude::*;

__APP_IMPORT__
#[test]
fn verify_report_is_clean() -> Result<(), String> {
    let report = verify_app(
        |cell| {
            Agent::new(
                Runtime::new(CounterApp::with_dark(cell.dark), cell.spec.size),
                cell.spec.scale_factor,
            )
        },
        &VerifyOptions::new(env!("CARGO_PKG_NAME")).write_pngs(true).strict_artifacts(true),
    );
    println!("verify report directory: {}", report.output_dir.display());
    report.assert_clean()
}

#[test]
fn main_screen_snapshot() -> Result<(), String> {
    let mut agent = Agent::new(Runtime::new(CounterApp::new(), Size::new(420.0, 320.0)), 1.0);
    let _ = agent.frame();
    let dir = std::path::Path::new("snapshots");
    // First run records the golden; later runs compare against it
    // (ZELO_UPDATE_GOLDEN=1 forces a rewrite).
    let update = !dir.join("main.txt").exists() || std::env::var("ZELO_UPDATE_GOLDEN").is_ok();
    zelo::harness::assert_snapshot_with(&agent, "main", dir, update)
}
"##;

pub(super) const INSPECT_RS: &str = r##"use zelo::harness::{Agent, InspectTopic, inspect};
use zelo::prelude::*;

__APP_IMPORT__
#[test]
#[ignore = "prints inspect dumps; run with: cargo test --test inspect -- --ignored --nocapture"]
fn print_inspect_topics() {
    let mut agent = Agent::new(Runtime::new(CounterApp::new(), Size::new(420.0, 320.0)), 1.0);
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

pub(super) const BENCH_RS: &str = r##"use zelo::harness::{Agent, BenchOptions, bench_app};
use zelo::prelude::*;

__APP_IMPORT__
#[test]
#[ignore = "prints the frame benchmark report; run with: cargo test --release --test bench -- --ignored --nocapture"]
fn print_bench_report() -> Result<(), String> {
    let report = bench_app(
        |opts| Agent::new(Runtime::new(CounterApp::new(), opts.viewport), opts.dpr),
        &BenchOptions::new(),
    )
    .map_err(|error| error.to_string())?;
    println!("{}", report.to_json());
    Ok(())
}
"##;

/// Import block for a binary-only project (module include) and for a
/// web-enabled project (library import, A01).
pub(super) const APP_IMPORT_BIN: &str = r##"#[path = "../src/main.rs"]
#[allow(dead_code)]
mod demo;

use demo::CounterApp;
"##;

pub(super) const APP_IMPORT_LIB: &str = "use __LIB__::CounterApp;\n";

/// Formatting config for generated projects: the compact scaffold style
/// stays stable under `cargo fmt --all -- --check` (A14).
pub(super) const RUSTFMT_TOML: &str = "use_small_heuristics = \"Max\"\n";

pub(super) const AGENTS_MD: &str = "\
# __NAME__ — a Zelo app\n\
\n\
Generated by `zelo new` against the framework checkout at `__CHECKOUT__`.\n\
`CLAUDE.md` just includes this file.\n\
\n\
## The loop\n\
\n\
1. Edit `src/main.rs`.\n\
2. Run `cargo test` (smoke + verify suites drive the real runtime headlessly).\n\
3. Run `cargo test --test verify -- --nocapture` and read the report at `VerifyReport::output_dir` (`target/zelo-verify/<sanitized-name>-<hash>/report.json`, printed by the test) for ranked codes, fixes and sites.\n\
4. Look at the PNGs in that same output directory (one per matrix cell).\n\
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

pub(super) const MAIN_THIN: &str = r##"use std::process::ExitCode;

fn main() -> ExitCode {
    __LIB__::main()
}
"##;

pub(super) const WEB_CARGO_TOML: &str = "\
[package]\n\
name = \"__NAME__-web\"\n\
version = \"0.1.0\"\n\
edition = \"2024\"\n\
\n\
[lib]\n\
crate-type = [\"cdylib\", \"rlib\"]\n\
\n\
[dependencies]\n\
__APP_CRATE__ = { path = \"..\", package = \"__NAME__\", default-features = false }\n\
__WEB_DEP_LINE__\n\
wasm-bindgen = \"0.2.130\"\n\
\n\
# Standalone like the root crate: builds inside any workspace tree.\n\
[workspace]\n";

pub(super) const WEB_LIB_RS: &str = r##"use __LIB__::CounterApp;

/// Browser entry point: mounts the app on `#zelo-canvas`.
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() -> Result<(), wasm_bindgen::JsValue> {
    // The handle owns the frame loop; forgetting it keeps the app alive
    // for the page's lifetime.
    let handle = zelo_web::mount(CounterApp::new())
        .map_err(|error| wasm_bindgen::JsValue::from_str(&error))?;
    std::mem::forget(handle);
    Ok(())
}
"##;

pub(super) const INDEX_HTML: &str = r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>Zelo app (web)</title>
    <style>
      html, body { margin: 0; height: 100%; overflow: hidden; background: #111419; }
      #zelo-canvas { display: block; width: 100vw; height: 100vh; height: 100dvh; }
    </style>
  </head>
  <body>
    <canvas id="zelo-canvas" aria-label="Zelo application"></canvas>
    <script type="module">
      // Build with ./build.sh (wasm-pack), then serve this directory:
      //   python3 -m http.server --directory . 8000
      try {
        const { default: init } = await import("./pkg/__WASM_PKG__.js");
        await init();
      } catch (error) {
        console.error("Zelo web app failed to start:", error);
        const report = document.createElement("pre");
        report.textContent = `Zelo web app failed to start: ${error}`;
        report.setAttribute("role", "alert");
        report.style.cssText = "margin: 2rem; padding: 1rem; color: #fff; background: #7f1d1d; white-space: pre-wrap";
        document.body.replaceChildren(report);
      }
    </script>
  </body>
</html>
"##;

pub(super) const BUILD_SH: &str = r##"#!/usr/bin/env bash
# Build the web bundle with wasm-pack (modelled on the framework's
# scripts/build_web.sh): produces pkg/<name>_web.js + .wasm next to
# index.html, then serve this directory statically.
set -euo pipefail
cd "$(dirname "$0")"

if ! command -v wasm-pack >/dev/null 2>&1; then
  echo "wasm-pack not found; install it (https://rustwasm.github.io/wasm-pack/installer/) and re-run." >&2
  exit 1
fi

wasm-pack build . --target web --release --out-dir pkg
echo "Serve it with: python3 -m http.server --directory . 8000"
"##;

pub(super) const WEB_README: &str = "\
# __NAME__-web\n\
\n\
Status: **Experimental** — not production-ready (the same status\n\
`zelo-web` carries in the framework docs).\n\
\n\
Build: `./build.sh` (needs wasm-pack), then serve this directory:\n\
`python3 -m http.server --directory . 8000`.\n";
