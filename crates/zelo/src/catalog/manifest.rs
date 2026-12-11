//! Machine-readable component/contract manifest (Phase 10, A1).
//!
//! The manifest is **generated** from two in-tree sources so it cannot
//! silently drift from the code it describes:
//!
//! - the catalog page rows come straight from [`super::PageId::ALL`]
//!   (title, category, description, and the accessibility badges each
//!   page declares via `PageId::access`);
//! - the component-family rows come from the curated [`COMPONENTS`]
//!   table below, whose `constructors` are prelude names and whose
//!   `roles` were measured from the trees the `*_auto` forms actually
//!   emit (the drift test in `crates/zelo/tests/manifest_drift.rs`
//!   re-measures them and pins the checked-in
//!   `docs/component-manifest.json` byte-for-byte).
//!
//! `zelo manifest` prints this JSON; agents and CI consume it without
//! reading source. See `docs/MANIFEST.md` for the schema.

use super::PageId;

/// Manifest schema version. Bump only on a breaking schema change;
/// additive fields keep the version.
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Platforms every kit widget row is emitted on: the widgets are pure
/// `El` builders, identical on desktop, web, and the headless harness.
const PLATFORMS: [&str; 3] = ["desktop", "web", "headless"];

mod components;

pub use components::COMPONENTS;

/// One component family: its public constructors, the semantic roles
/// its emitted tree carries, the accessibility states/actions it
/// advertises, who owns its state, and the catalog page + tests that
/// exercise it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComponentRow {
    /// Family name (kebab-case slug).
    pub name: &'static str,
    /// Public prelude constructor(s) for the family.
    pub constructors: &'static [&'static str],
    /// [`zelo_core::SemanticRole`] variant names the emitted tree carries.
    pub roles: &'static [&'static str],
    /// Accessibility states the family advertises.
    pub states: &'static [&'static str],
    /// Accessibility actions the family advertises.
    pub actions: &'static [&'static str],
    /// State ownership: Zelo widgets are stateless builders, so the
    /// app owns every value ("controlled") unless noted.
    pub ownership: &'static str,
    /// One-line props/events summary.
    pub props_events: &'static str,
    /// Catalog page title that demonstrates the family.
    pub page: &'static str,
    /// Owning test file(s) / suites.
    pub tests: &'static str,
}

/// Why a manifest document is invalid. Every variant maps to the
/// stable `ZELO-009` code (`docs/ERRORS.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    /// Document does not start/end like a JSON object.
    Malformed,
    /// `"schema_version": 1` is missing or unsupported.
    UnsupportedSchemaVersion,
    /// The `components` array is missing.
    MissingComponents,
    /// The `pages` array is missing.
    MissingPages,
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "manifest is not a JSON object document",
            Self::UnsupportedSchemaVersion => {
                "manifest schema_version is missing or unsupported (expected 1)"
            }
            Self::MissingComponents => "manifest has no components array",
            Self::MissingPages => "manifest has no pages array",
        })
    }
}

impl std::error::Error for ManifestError {}

/// Structural validation of a manifest document against schema v1.
/// This is deliberately shallow (key presence + object shape); the
/// drift test pins the generated content itself.
pub fn validate_manifest_json(text: &str) -> Result<(), ManifestError> {
    let trimmed = text.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Err(ManifestError::Malformed);
    }
    if !trimmed.contains(&format!("\"schema_version\": {MANIFEST_SCHEMA_VERSION}")) {
        return Err(ManifestError::UnsupportedSchemaVersion);
    }
    if !trimmed.contains("\"components\"") {
        return Err(ManifestError::MissingComponents);
    }
    if !trimmed.contains("\"pages\"") {
        return Err(ManifestError::MissingPages);
    }
    Ok(())
}

fn json_escape(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

fn quoted(out: &mut String, value: &str) {
    out.push('"');
    json_escape(out, value);
    out.push('"');
}

fn string_array(out: &mut String, values: &[&str]) {
    out.push('[');
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        quoted(out, value);
    }
    out.push(']');
}

/// The full component/contract manifest as pretty JSON (schema v1),
/// generated from [`super::PageId::ALL`] and [`COMPONENTS`]. Stable
/// key order and formatting: `docs/component-manifest.json` is this
/// exact output, pinned by the manifest drift test.
#[must_use]
pub fn component_manifest_json() -> String {
    let mut out = String::with_capacity(16 * 1024);
    out.push_str("{\n");
    out.push_str(&format!(
        "  \"schema_version\": {MANIFEST_SCHEMA_VERSION},\n"
    ));
    out.push_str("  \"generated_from\": \"zelo::catalog::manifest (PageId::ALL + COMPONENTS)\",\n");
    out.push_str("  \"components\": [\n");
    for (index, row) in COMPONENTS.iter().enumerate() {
        out.push_str("    {\"name\": ");
        quoted(&mut out, row.name);
        out.push_str(", \"constructors\": ");
        string_array(&mut out, row.constructors);
        out.push_str(", \"semantic_roles\": ");
        string_array(&mut out, row.roles);
        out.push_str(", \"a11y_states\": ");
        string_array(&mut out, row.states);
        out.push_str(", \"a11y_actions\": ");
        string_array(&mut out, row.actions);
        out.push_str(", \"state_ownership\": ");
        quoted(&mut out, row.ownership);
        out.push_str(", \"props_events\": ");
        quoted(&mut out, row.props_events);
        out.push_str(", \"catalog_page\": ");
        quoted(&mut out, row.page);
        out.push_str(", \"platforms\": ");
        string_array(&mut out, &PLATFORMS);
        out.push_str(", \"owning_tests\": ");
        quoted(&mut out, row.tests);
        out.push('}');
        if index + 1 < COMPONENTS.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ],\n");
    out.push_str("  \"pages\": [\n");
    let pages = PageId::ALL;
    for (index, page) in pages.iter().enumerate() {
        let id = format!("{page:?}");
        out.push_str("    {\"id\": ");
        quoted(&mut out, &id);
        out.push_str(", \"title\": ");
        quoted(&mut out, page.title());
        out.push_str(", \"category\": ");
        quoted(&mut out, page.category().title());
        out.push_str(", \"description\": ");
        quoted(&mut out, page.description());
        out.push_str(", \"access_badges\": ");
        string_array(&mut out, page.access());
        out.push('}');
        if index + 1 < pages.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_manifest_validates_and_covers_every_page() {
        let json = component_manifest_json();
        assert_eq!(validate_manifest_json(&json), Ok(()));
        assert_eq!(COMPONENTS.len(), 36);
        for page in PageId::ALL {
            assert!(
                json.contains(&format!("\"title\": \"{}\"", page.title())),
                "manifest must carry page {}",
                page.title()
            );
            assert!(
                json.contains(page.description()),
                "manifest must carry the description of {}",
                page.title()
            );
        }
    }

    #[test]
    fn invalid_manifests_are_rejected_by_shape() {
        assert_eq!(
            validate_manifest_json("not json"),
            Err(ManifestError::Malformed)
        );
        assert_eq!(
            validate_manifest_json("{\"schema_version\": 99, \"components\": [], \"pages\": []}"),
            Err(ManifestError::UnsupportedSchemaVersion)
        );
        assert_eq!(
            validate_manifest_json("{\"schema_version\": 1, \"pages\": []}"),
            Err(ManifestError::MissingComponents)
        );
        assert_eq!(
            validate_manifest_json("{\"schema_version\": 1, \"components\": []}"),
            Err(ManifestError::MissingPages)
        );
    }

    #[test]
    fn family_names_and_constructors_are_unique() {
        let mut names: Vec<&str> = COMPONENTS.iter().map(|row| row.name).collect();
        names.sort_unstable();
        let total = names.len();
        names.dedup();
        assert_eq!(names.len(), total, "family names are unique");
        let mut ctors: Vec<&str> = COMPONENTS
            .iter()
            .flat_map(|row| row.constructors.iter().copied())
            .collect();
        let total = ctors.len();
        ctors.sort_unstable();
        ctors.dedup();
        assert_eq!(ctors.len(), total, "constructors appear in one family");
        assert_eq!(total, 79, "78 widget fns + VirtualList type");
    }

    #[test]
    fn every_family_points_at_a_real_catalog_page() {
        for row in COMPONENTS {
            assert!(
                PageId::ALL.iter().any(|page| page.title() == row.page),
                "{} points at catalog page {:?}",
                row.name,
                row.page
            );
        }
    }
}
