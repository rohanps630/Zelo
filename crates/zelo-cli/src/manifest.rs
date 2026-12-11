//! `zelo manifest` — emit the machine-readable component/contract
//! manifest (Phase 10, A1) and validate it against schema v1 before
//! printing. The document is generated in
//! `zelo::catalog::manifest`; this module only owns the CLI surface
//! and the stable error code for an invalid document.

use zelo::catalog::manifest::{component_manifest_json, validate_manifest_json};

/// Stable code for an invalid manifest document (`docs/ERRORS.md`),
/// derived from the facade table so the two cannot drift.
pub const INVALID_MANIFEST_CODE: &str = zelo::app::ErrorCode::InvalidManifest.code();

/// Pure validation step, split out so tests can pin the failure path
/// without spawning the binary.
fn checked_manifest() -> Result<String, String> {
    let json = component_manifest_json();
    validate_manifest_json(&json)
        .map_err(|error| format!("[{INVALID_MANIFEST_CODE}] invalid manifest: {error}"))
        .map(|()| json)
}

pub fn run_manifest() -> Result<(), Box<dyn std::error::Error>> {
    let json = checked_manifest()?;
    print!("{json}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_manifest_passes_validation() {
        let json = checked_manifest();
        assert!(json.is_ok(), "generated manifest must validate: {json:?}");
        let text = json.unwrap_or_default();
        assert!(text.contains("\"schema_version\": 1"));
        assert!(text.contains("\"components\""));
        assert!(text.contains("\"pages\""));
    }

    #[test]
    fn invalid_manifest_error_carries_the_stable_code() {
        // The failure shape `run_manifest` prints on a bad document:
        // ZELO-009 plus the actionable validation error.
        let rendered = format!(
            "[{INVALID_MANIFEST_CODE}] invalid manifest: {}",
            validate_manifest_json("{\"schema_version\": 99}")
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
        );
        assert!(rendered.starts_with("[ZELO-009]"));
        assert!(rendered.contains("schema_version"));
    }
}
