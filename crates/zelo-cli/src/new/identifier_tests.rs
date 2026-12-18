use super::{run_new, validate_generated_identifiers};

#[test]
fn rust_2024_keywords_are_rejected_after_crate_name_normalization() {
    for name in ["type", "gen", "async", "abstract", "Self"] {
        assert!(
            validate_generated_identifiers(name, false).is_err(),
            "must reject {name}"
        );
    }
    assert!(validate_generated_identifiers("_", false).is_err());
    assert!(validate_generated_identifiers("safe-app", false).is_ok());
}

#[test]
fn invalid_normalized_identifiers_are_rejected_before_filesystem_generation() {
    let parent = std::env::temp_dir().join(format!("zelo-new-invalid-name-{}", std::process::id()));
    let project = parent.join("gen");
    let _ = std::fs::remove_dir_all(&parent);

    assert!(run_new("gen", Some(&parent), super::DepMode::Path, true).is_err());
    assert!(
        !parent.exists(),
        "validation must happen before directory creation"
    );
    assert!(!project.exists());
}

#[test]
fn web_dependency_name_collisions_are_rejected() {
    for name in [
        "zelo",
        "zelo-web",
        "zelo_web",
        "wasm-bindgen",
        "wasm_bindgen",
        "std",
    ] {
        assert!(
            validate_generated_identifiers(name, true).is_err(),
            "must reject generated web dependency collision {name}"
        );
    }
    assert!(validate_generated_identifiers("zelo", false).is_ok());
}
