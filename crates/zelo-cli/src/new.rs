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

mod templates;

use templates::*;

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
pub fn run_new(
    name: &str,
    parent: Option<&Path>,
    dep: DepMode,
    web: bool,
) -> Result<PathBuf, String> {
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
    let (dep_line, dev_dep_line, web_dep_line) = match dep {
        DepMode::Path => {
            let path = format!("{checkout_text}/crates/zelo");
            let web_path = format!("{checkout_text}/crates/zelo-web");
            (
                format!("zelo = {{ path = \"{path}\", default-features = false }}"),
                format!(
                    "zelo = {{ path = \"{path}\", default-features = false, features = [\"harness\"] }}"
                ),
                format!("zelo-web = {{ path = \"{web_path}\", default-features = false }}"),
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
                format!(
                    "zelo-web = {{ git = \"{repository}\", rev = \"{rev}\", default-features = false }}"
                ),
            )
        }
    };

    let lib_name = name.replace('-', "_");
    let main_rs = if web {
        MAIN_THIN.replace("__LIB__", &lib_name)
    } else {
        MAIN_RS.to_owned()
    };
    let gitignore = if web {
        "/target\nweb/pkg\n"
    } else {
        "/target\n"
    };
    let mut files: Vec<(PathBuf, String)> = vec![
        (
            dir.join("Cargo.toml"),
            CARGO_TOML
                .replace("__NAME__", name)
                .replace("__DEP_LINE__", &dep_line)
                .replace("__DEV_DEP_LINE__", &dev_dep_line),
        ),
        (dir.join("src/main.rs"), main_rs),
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
        (dir.join(".gitignore"), gitignore.to_owned()),
    ];
    if web {
        files.push((dir.join("src/lib.rs"), MAIN_RS.to_owned()));
        files.push((
            dir.join("web/Cargo.toml"),
            WEB_CARGO_TOML
                .replace("__NAME__", name)
                .replace("__WEB_DEP_LINE__", &web_dep_line),
        ));
        files.push((
            dir.join("web/src/lib.rs"),
            WEB_LIB_RS
                .replace("__LIB__", &lib_name)
                .replace("__WASM_PKG__", &format!("{lib_name}_web")),
        ));
        files.push((
            dir.join("web/index.html"),
            INDEX_HTML.replace("__WASM_PKG__", &format!("{lib_name}_web")),
        ));
        files.push((dir.join("web/build.sh"), BUILD_SH.to_owned()));
        files.push((
            dir.join("web/README.md"),
            WEB_README.replace("__NAME__", name),
        ));
    }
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
