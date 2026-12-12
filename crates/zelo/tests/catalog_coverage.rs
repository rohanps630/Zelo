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

use zelo_core::SemanticRole;
use zelo_core::SemanticRole as R;

/// Constructors deliberately not called by the catalog, with reasons.
/// Keep this list honest and short; everything else must be covered.
const EXCEPTIONS: [(&str, &str); 19] = [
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
        "state-free helper; the catalog uses TextEdit::view_auto directly",
    ),
    ("textarea", "state-free helper; see text_input"),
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
    (
        "collapsible",
        "styled form superseded by collapsible_auto on every page; see select_menu",
    ),
    (
        "split_pane",
        "styled form superseded by split_pane_auto on every page; see select_menu",
    ),
    (
        "context_menu_in_viewport",
        "styled form superseded by context_menu_auto_in_viewport on every page; \
         see select_menu",
    ),
    (
        "popover",
        "anchor-relative form superseded by popover_in_viewport in the catalog \
         shell; the plain form remains for callers who place overlays themselves",
    ),
    (
        "tooltip",
        "anchor-relative form superseded by tooltip_in_viewport in the catalog \
         shell; see popover",
    ),
    (
        "field_with",
        "superseded by field_with_width on every catalog page (Phase 4, C1): the \
         catalog pins every field to the shared column; the plain form remains \
         for callers who size the control themselves",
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
    let catalog_source: String = catalog_files
        .iter()
        .map(|f| strip_comments_and_strings(&read(f)))
        .collect();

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

/// Blanks out `//`/`/* */` comments and string/char literals so a
/// constructor name appearing only in prose or a literal cannot pass
/// the coverage gate (T31j).
fn strip_comments_and_strings(source: &str) -> String {
    #[derive(PartialEq)]
    enum State {
        Normal,
        LineComment,
        BlockComment(usize),
        Str,
        RawStr(usize),
        CharLit,
    }
    let chars: Vec<char> = source.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut state = State::Normal;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match state {
            State::Normal => {
                if c == '/' && next == Some('/') {
                    state = State::LineComment;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if c == '/' && next == Some('*') {
                    state = State::BlockComment(1);
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if c == '"' {
                    state = State::Str;
                    out.push(' ');
                    i += 1;
                } else if c == 'r' && (next == Some('"') || next == Some('#')) {
                    // Raw string r"..." or r#'...'#: count hashes.
                    let mut hashes = 0usize;
                    let mut j = i + 1;
                    while chars.get(j) == Some(&'#') {
                        hashes += 1;
                        j += 1;
                    }
                    if chars.get(j) == Some(&'"') {
                        state = State::RawStr(hashes);
                        out.extend(std::iter::repeat_n(' ', j - i + 1));
                        i = j + 1;
                    } else {
                        out.push(c);
                        i += 1;
                    }
                } else if c == '\'' && is_char_literal(&chars, i) {
                    state = State::CharLit;
                    out.push(' ');
                    i += 1;
                } else {
                    out.push(c);
                    i += 1;
                }
            }
            State::LineComment => {
                out.push(if c == '\n' { '\n' } else { ' ' });
                if c == '\n' {
                    state = State::Normal;
                }
                i += 1;
            }
            State::BlockComment(depth) => {
                if c == '/' && next == Some('*') {
                    state = State::BlockComment(depth + 1);
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if c == '*' && next == Some('/') {
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                    state = if depth <= 1 {
                        State::Normal
                    } else {
                        State::BlockComment(depth - 1)
                    };
                } else {
                    out.push(if c == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
            State::Str => {
                if c == '\\' {
                    out.push(' ');
                    if next.is_some() {
                        out.push(' ');
                        i += 2;
                    } else {
                        i += 1;
                    }
                } else if c == '"' {
                    out.push(' ');
                    state = State::Normal;
                    i += 1;
                } else {
                    out.push(if c == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
            State::RawStr(hashes) => {
                if c == '"' && (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) && hashes > 0 {
                    out.extend(std::iter::repeat_n(' ', hashes + 1));
                    i += hashes + 1;
                    state = State::Normal;
                } else if c == '"' && hashes == 0 {
                    out.push(' ');
                    i += 1;
                    state = State::Normal;
                } else {
                    out.push(if c == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
            State::CharLit => {
                out.push(' ');
                i += 1;
                if c == '\\' {
                    if next.is_some() {
                        out.push(' ');
                        i += 1;
                    }
                } else if c == '\'' {
                    state = State::Normal;
                }
            }
        }
    }
    out.into_iter().collect()
}

/// Heuristic char-literal detector: `'` + (escape | single char) + `'`.
fn is_char_literal(chars: &[char], start: usize) -> bool {
    match chars.get(start + 1) {
        Some('\\') => chars.get(start + 3) == Some(&'\''),
        Some(_) => {
            chars.get(start + 2) == Some(&'\'')
                && chars
                    .get(start + 3)
                    .is_none_or(|c| !c.is_ascii_alphanumeric())
        }
        None => false,
    }
}

#[test]
fn stripper_blanks_comments_and_literals() {
    let src = "let x = widget_a(1); // widget_b( mentioned\n/* widget_c( */ let s = \"widget_d(\";";
    let stripped = strip_comments_and_strings(src);
    assert!(stripped.contains("widget_a("), "{stripped}");
    assert!(!stripped.contains("widget_b("), "{stripped}");
    assert!(!stripped.contains("widget_c("), "{stripped}");
    assert!(!stripped.contains("widget_d("), "{stripped}");
    let src2 = "let r = r#\"widget_e(\"#; call_thing();";
    let stripped2 = strip_comments_and_strings(src2);
    assert!(!stripped2.contains("widget_e("), "{stripped2}");
    assert!(stripped2.contains("call_thing"), "{stripped2}");
}

/// Per-page accessibility expectations (Phase 4, A3): page -> role ->
/// name -> state for each page's key control, checked against the
/// arena and the AccessKit tree. Tuple: (index into `PageId::ALL` in
/// sidebar order, role, label, checked, expanded, disabled, numeric)
/// with `""` label = any node of the role and `-1/0/1` state codes
/// (unset/false/true; disabled and numeric are `1` = yes, `0` = no).
const A11Y_EXPECTATIONS: &[(u8, SemanticRole, &str, i8, i8, i8, i8)] = &[
    (0, R::Button, "Discard", -1, -1, 0, 0),
    (1, R::Heading, "Text", -1, -1, 0, 0),
    (2, R::Heading, "Badge", -1, -1, 0, 0),
    (3, R::ProgressBar, "", -1, -1, 0, 1),
    (4, R::Heading, "Image", -1, -1, 0, 0),
    (5, R::Heading, "Divider", -1, -1, 0, 0),
    (6, R::Button, "Primary", -1, -1, 0, 0),
    (6, R::Button, "Disabled", -1, -1, 1, 0),
    (7, R::Switch, "Toggle", 0, -1, 0, 0),
    (7, R::Switch, "Switch", 0, -1, 0, 0),
    (8, R::Checkbox, "Checkbox", 1, -1, 0, 0),
    (8, R::Checkbox, "Disabled option", 0, -1, 1, 0),
    (8, R::Radio, "Radio A", 1, -1, 0, 0),
    (9, R::Slider, "Volume", -1, -1, 0, 1),
    (9, R::Slider, "Volume · disabled", -1, -1, 1, 1),
    (10, R::Slider, "Range · focused", -1, -1, 0, 1),
    (10, R::Slider, "Range · disabled", -1, -1, 1, 1),
    (11, R::TextInput, "", -1, -1, 0, 0),
    (11, R::Button, "Fill sample", -1, -1, 0, 0),
    (12, R::Button, "Quantity decrease", -1, -1, 0, 1),
    (12, R::Container, "Quantity", -1, -1, 0, 0),
    (13, R::ComboBox, "Choose an option", -1, 0, 0, 0),
    (13, R::ComboBox, "Choose an option · disabled", -1, -1, 1, 0),
    (14, R::ComboBox, "Pick a framework", -1, 0, 0, 0),
    (15, R::Slider, "Hue", -1, -1, 0, 1),
    (16, R::TableRow, "alpha.rs", 0, -1, 0, 0),
    (17, R::Text, "List row 0", -1, -1, 0, 0),
    (18, R::TreeItem, "src", -1, -1, 0, 0),
    (19, R::Button, "Open dialog", -1, -1, 0, 0),
    (20, R::Button, "Show toast", -1, -1, 0, 0),
    (21, R::Button, "Open menu", -1, 0, 0, 0),
    (22, R::Button, "Short hint", -1, -1, 0, 0),
    (23, R::Button, "Open popover", -1, 0, 0, 0),
    (24, R::Button, "Open drawer", -1, 0, 0, 0),
    (25, R::Button, "Open context menu", -1, -1, 0, 0),
    (26, R::Tab, "Notes", 0, -1, 0, 0),
    (27, R::Button, "Scroll to top", -1, -1, 0, 0),
    (28, R::Slider, "Outer split", -1, -1, 0, 1),
    (29, R::Button, "Start worker", -1, -1, 0, 0),
    (30, R::Button, "Section More details", -1, 1, 0, 0),
    (31, R::Button, "Section Shipping", -1, 1, 0, 0),
    (31, R::Button, "Section Returns", -1, 0, 0, 0),
];

#[test]
fn every_catalog_page_announces_its_key_control() -> Result<(), Box<dyn std::error::Error>> {
    use accesskit::Action;
    use zelo::app::Runtime;
    use zelo::catalog::{Catalog, PageId};
    use zelo::paint::access::{access_node_id, access_role, build_tree_update};
    use zelo_core::Size;
    use zelo_harness::Agent;

    for (index, page) in PageId::ALL.iter().enumerate() {
        let expected: Vec<_> = A11Y_EXPECTATIONS
            .iter()
            .filter(|entry| usize::from(entry.0) == index)
            .collect();
        assert!(!expected.is_empty(), "{page:?} has no a11y expectation");
        let mut agent = Agent::new(
            Runtime::new(Catalog::with_page(*page, true), Size::new(1100.0, 760.0)),
            1.0,
        );
        agent.wait_until_quiescent(8)?;
        let arena = agent.arena();
        let root = arena.root().ok_or("catalog arena has no root")?;
        let update = build_tree_update(arena, root, 1.0, arena.focused());
        for &&(_, role, label, checked, expanded, disabled, numeric) in &expected {
            let label = (!label.is_empty()).then_some(label);
            let checked = (checked >= 0).then_some(checked == 1);
            let expanded = (expanded >= 0).then_some(expanded == 1);
            let disabled = disabled == 1;
            let found = arena.iter().find(|(_, node)| {
                node.visible
                    && node.role == role
                    && label.is_none_or(|name| {
                        node.label.as_deref() == Some(name)
                            || (node.role == R::Text && node.text.as_deref() == Some(name))
                    })
            });
            let (id, node) = found.ok_or_else(|| {
                let present: Vec<String> = arena
                    .iter()
                    .filter(|(_, node)| node.visible && node.role == role)
                    .filter_map(|(_, node)| node.label.clone().or_else(|| node.text.clone()))
                    .take(8)
                    .collect();
                format!("{page:?}: no {role:?} labelled {label:?}; present: {present:?}")
            })?;
            if let Some(want) = checked {
                assert_eq!(node.checked, Some(want), "{page:?} {label:?} checked");
            }
            if let Some(want) = expanded {
                assert_eq!(node.expanded, Some(want), "{page:?} {label:?} expanded");
            }
            assert_eq!(node.disabled, disabled, "{page:?} {label:?} disabled");
            assert_eq!(
                node.numeric.is_some(),
                numeric == 1,
                "{page:?} {label:?} numeric"
            );
            let access = update
                .nodes
                .iter()
                .find(|(node_id, _)| *node_id == access_node_id(id))
                .map(|(_, node)| node)
                .ok_or_else(|| format!("{page:?} {label:?} missing from access tree"))?;
            assert_eq!(access.role(), access_role(role), "{page:?} {label:?} role");
            if let Some(name) = label {
                assert_eq!(access.label(), Some(name), "{page:?} name {label:?}");
            }
            if disabled {
                assert!(
                    !access.supports_action(Action::Click),
                    "{page:?} {label:?} no Click"
                );
                assert!(
                    !access.supports_action(Action::Focus),
                    "{page:?} {label:?} no Focus"
                );
            } else if role.is_control() && role != R::TextInput {
                assert!(
                    access.supports_action(Action::Click),
                    "{page:?} {label:?} Click"
                );
            }
        }
    }
    Ok(())
}
