//! Exercise the compiler and the generated wasm-bindgen entry point. A
//! desktop-only check cannot detect a shadowed sysroot path in that macro.
use super::{assert_cargo_ok, generate, test_parent};

fn check_consumers(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    for web in [false, true] {
        let parent = test_parent(&format!("sysroot-{name}-{web}"));
        let dir = generate(&parent, name, web)?;
        assert_cargo_ok(
            &dir,
            &["check", "--all-targets"],
            "generated desktop targets",
        )?;
        if web {
            std::fs::copy(dir.join("Cargo.lock"), dir.join("web/Cargo.lock"))?;
            assert_cargo_ok(
                &dir,
                &[
                    "check",
                    "--manifest-path",
                    "web/Cargo.toml",
                    "--target",
                    "wasm32-unknown-unknown",
                ],
                "generated web entry point",
            )?;
        }
    }
    Ok(())
}

#[test]
fn core_app_does_not_shadow_wasm_bindgen_core() -> Result<(), Box<dyn std::error::Error>> {
    check_consumers("core")
}

#[test]
fn alloc_app_builds_for_desktop_and_web() -> Result<(), Box<dyn std::error::Error>> {
    check_consumers("alloc")
}
