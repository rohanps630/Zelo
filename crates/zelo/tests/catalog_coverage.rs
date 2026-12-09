//! Coverage gate: every widget constructor exported from `zelo::prelude`
//! must be exercised by catalog code (mounted on some page or in the
//! shell), or be a documented exception.
//!
//! The constructor list is generated from the source — the `zelo_kit`
//! re-export list in `zelo::prelude` intersected with the `pub fn` names
//! defined in `zelo-kit` — never a hand-kept copy, so a newly exported
//! constructor fails here until it lands on a page (or is excepted with a
//! reason). "Exercised" means the catalog source calls it; the headless
//! journeys in `catalog_headless` prove the mounted pages actually work.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Constructors deliberately not called by the catalog, with reasons.
/// Keep this list honest and short; everything else must be covered.
const EXCEPTIONS: [(&str, &str); 13] = [
    (
        "button",
        "unstyled base constructor; the catalog demos button_auto/button_styled, \
         which are built on it (kit-tested)",
    ),
    (
        "combobox",
        "unstyled wrapper over combobox_styled; the page demos the styled form",
    ),
    (
        "number_input",
        "unstyled wrapper over number_input_styled; the page demos the styled form",
    ),
    (
        "text_input",
        "always-unfocused variant; kit docs direct runtime apps to TextEdit::view_state, \
         which the catalog uses",
    ),
    ("textarea", "always-unfocused variant; see text_input"),
    (
        "select_menu",
        "styled form superseded by select_menu_auto on every page (hover is \
         paint-only); the styled form remains for state-reading apps",
    ),
    (
        "tabs",
        "styled form superseded by tabs_auto on every page; see select_menu",
    ),
    (
        "accordion",
        "styled form superseded by accordion_auto on every page; see select_menu",
    ),
    (
        "combobox_styled",
        "styled form superseded by combobox_auto on every page; see select_menu",
    ),
    (
        "number_input_styled",
        "styled form superseded by number_input_auto on every page; see select_menu",
    ),
    (
        "scrollbar_interactive",
        "styled form superseded by scrollbar_interactive_auto on every page; \
         see select_menu",
    ),
    (
        "toast_styled",
        "styled form superseded by toast_auto on every page; see select_menu",
    ),
    (
        "scrollbar",
        "non-interactive thumb used inside scroll_view_stateful; every catalog \
         scrollbar that must respond to the pointer uses scrollbar_interactive_auto",
    ),
];

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// All `pub fn` names defined under `dir` (non-recursive files given).
fn pub_fn_names(files: &[PathBuf]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for file in files {
        for line in read(file).lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("pub fn ") {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    names.insert(name);
                }
            }
        }
    }
    names
}

/// Identifiers in the first `pub use <module>::{ ... };` block of `source`.
fn use_block_names(source: &str, module: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let Some(start) = source.find(&format!("pub use {module}::{{")) else {
        return names;
    };
    let rest = &source[start..];
    let Some(end) = rest.find("};") else {
        return names;
    };
    for token in rest[..end].split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        let token = token.trim();
        if !token.is_empty()
            && token
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        {
            names.insert(token.to_owned());
        }
    }
    names
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_prelude_widget_constructor_appears_in_the_catalog() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let zelo_lib = read(&manifest.join("src/lib.rs"));
    let prelude_kit = use_block_names(&zelo_lib, "zelo_kit");

    let kit_src = manifest.join("../zelo-kit/src");
    let mut kit_files = vec![
        kit_src.join("lib.rs"),
        kit_src.join("widgets.rs"),
        kit_src.join("el.rs"),
    ];
    collect_rs(&kit_src.join("widgets"), &mut kit_files);
    let defined = pub_fn_names(&kit_files);

    let constructors: BTreeSet<String> = prelude_kit.intersection(&defined).cloned().collect();
    assert!(
        constructors.len() > 30,
        "generated constructor list looks wrong ({} names)",
        constructors.len()
    );

    let mut catalog_files = Vec::new();
    collect_rs(&manifest.join("src/catalog"), &mut catalog_files);
    // The shell/pages are not the only catalog surface: the coverage
    // claim is about the catalog app, whose code all lives above.
    let catalog_source: String = catalog_files.iter().map(|f| read(f)).collect();

    let exception_names: BTreeSet<&str> = EXCEPTIONS.iter().map(|(name, _)| *name).collect();
    let mut uncovered: Vec<String> = Vec::new();
    for name in &constructors {
        if exception_names.contains(name.as_str()) {
            continue;
        }
        let call = format!("{name}(");
        let path = format!("{name}::");
        // Validators are passed as `zelo_kit::required` fn values.
        let value_ref = format!("::{name}");
        if !catalog_source.contains(&call)
            && !catalog_source.contains(&path)
            && !catalog_source.contains(&value_ref)
        {
            uncovered.push(name.clone());
        }
    }
    assert!(
        uncovered.is_empty(),
        "prelude widget constructors used by no catalog page: {uncovered:?}\n\
         mount each on a page, or add a documented exception in catalog_coverage.rs"
    );

    for (name, _reason) in EXCEPTIONS {
        assert!(
            constructors.contains(name),
            "stale exception {name}: no longer a prelude constructor"
        );
    }
}
