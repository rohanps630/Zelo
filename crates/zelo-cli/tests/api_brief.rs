//! Task 8B pins for the generated API brief: the checked-in
//! `docs/API_BRIEF.md` equals `zelo api` output (drift), every prelude
//! export and public `El`/`Cx`/`App`/`TextEdit`/`Theme` method parsed
//! from source appears in it (coverage), and it stays within 24,576
//! bytes (budget).

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn brief_path() -> PathBuf {
    root().join("docs/API_BRIEF.md")
}

fn read(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(std::fs::read_to_string(path)?)
}

fn generated() -> Result<String, Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_zelo"))
        .arg("api")
        .output()?;
    assert!(
        output.status.success(),
        "zelo api failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn checked_in_brief_matches_the_generator() -> Result<(), Box<dyn std::error::Error>> {
    let checked_in = read(&brief_path())?;
    let generated = generated()?;
    assert_eq!(
        checked_in.trim(),
        generated.trim(),
        "docs/API_BRIEF.md drifted from `zelo api`; regenerate with:\n\
         cargo run -p zelo-cli -- api > docs/API_BRIEF.md"
    );
    Ok(())
}

#[test]
fn brief_stays_within_budget() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read(brief_path())?.len();
    assert!(
        bytes <= 24_576,
        "API_BRIEF.md is {bytes} bytes (budget 24576); compress grouped lines"
    );
    Ok(())
}

/// Identifier tokens of `text`, in order.
fn idents(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            current.push(ch);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Names of every `pub fn` / `pub const fn` in `path`, ignoring any
/// inline `#[cfg(test)] mod tests { ... }` tail.
fn pub_fn_names(path: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let text = read(path)?;
    let cut = text.find("#[cfg(test)]\nmod tests {").unwrap_or(usize::MAX);
    let body = &text[..cut.min(text.len())];
    let mut names = Vec::new();
    for marker in ["pub fn ", "pub const fn "] {
        for (index, _) in body.match_indices(marker) {
            let rest = &body[index + marker.len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    Ok(names)
}

fn dir_rs(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "rs")
            && path.file_name().is_some_and(|n| n != "tests.rs")
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn names_in_files(files: &[PathBuf]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut names = Vec::new();
    for file in files {
        names.extend(pub_fn_names(file)?);
    }
    Ok(names)
}

fn prelude_names() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let lib = read(&root().join("crates/zelo/src/lib.rs"))?;
    let start = lib.find("pub mod prelude").unwrap_or(usize::MAX);
    let rest = &lib[start.min(lib.len())..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    let excluded = [
        "pub",
        "use",
        "self",
        "crate",
        "app",
        "core",
        "cpu",
        "kit",
        "paint",
        "platform",
        "zelo",
        "zelo_core",
        "zelo_cpu",
        "zelo_kit",
        "zelo_paint",
        "zelo_platform",
    ];
    let mut names: Vec<String> = idents(&rest[..end])
        .into_iter()
        .filter(|token| !excluded.contains(&token.as_str()))
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

fn app_trait_names() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let src = read(&root().join("crates/zelo/src/app.rs"))?;
    let start = src
        .find("pub trait App")
        .unwrap_or(usize::MAX)
        .min(src.len());
    let rest = &src[start..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    let body = &rest[..end];
    let mut names = Vec::new();
    for (index, _) in body.match_indices("fn ") {
        let name: String = body[index + 3..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            names.push(name);
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

#[test]
fn every_public_item_appears_in_the_brief() -> Result<(), Box<dyn std::error::Error>> {
    let brief = read(&brief_path())?;
    let mut required: Vec<(String, String)> = Vec::new();
    let collect = |label: &str, names: Vec<String>, required: &mut Vec<(String, String)>| {
        for name in names {
            required.push((label.to_owned(), name));
        }
    };

    collect("prelude", prelude_names()?, &mut required);
    let kit = root().join("crates/zelo-kit/src");
    let mut el_files = vec![kit.join("el.rs")];
    el_files.extend(dir_rs(&kit.join("el"))?);
    collect("El", names_in_files(&el_files)?, &mut required);
    let app_dir = root().join("crates/zelo/src/app");
    let mut cx_files = vec![app_dir.join("cx.rs")];
    cx_files.extend(dir_rs(&app_dir.join("cx"))?);
    collect("Cx", names_in_files(&cx_files)?, &mut required);
    collect("App", app_trait_names()?, &mut required);
    let mut textedit_files = vec![kit.join("text_edit.rs")];
    textedit_files.extend(dir_rs(&kit.join("text_edit"))?);
    collect("TextEdit", names_in_files(&textedit_files)?, &mut required);
    collect("Theme", pub_fn_names(&kit.join("theme.rs"))?, &mut required);

    let mut missing: Vec<String> = required
        .iter()
        .filter(|(_, name)| !brief.contains(name.as_str()))
        .map(|(label, name)| format!("{label}::{name}"))
        .collect();
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "items missing from docs/API_BRIEF.md (add rows to crates/zelo-cli/src/api.rs): {missing:?}"
    );
    Ok(())
}
