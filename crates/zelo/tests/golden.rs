//! Deterministic pixel baselines for the component catalog.
//!
//! The geometry invariants cannot see a one-pixel text shift, a wrong border
//! colour, or a dropped glyph, so this test hashes the presented surface and
//! compares it against a checked-in checksum. Regenerate deliberately with
//! `ZELO_UPDATE_GOLDEN=1 cargo test -p zelo --test golden` on the reference
//! machine, and commit the result.

use std::path::{Path, PathBuf};

use zelo::app::Runtime;
use zelo::catalog::Catalog;
use zelo_core::Size;
use zelo_harness::{Agent, HarnessTarget};

const VIEWPORT: Size = Size::new(900.0, 680.0);

/// FNV-1a over the raw RGBA bytes: cheap, stable, and sensitive to one pixel.
fn checksum(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
}

/// One line per DPR: `<width>x<height> <checksum>`.
fn render_line(scale_factor: f32) -> Result<(String, String), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(Runtime::new(Catalog::new(), VIEWPORT), scale_factor);
    agent.wait_until_quiescent(8)?;
    let surface = agent.target().surface();
    let name = format!("catalog-{scale_factor:.1}x.txt");
    let line = format!(
        "{}x{} {:016x}",
        surface.width(),
        surface.height(),
        checksum(surface.pixels())
    );
    Ok((name, line))
}

#[test]
fn catalog_pixels_match_the_golden_checksums() -> Result<(), Box<dyn std::error::Error>> {
    // Baselines are generated on the macOS reference machine; system-UI font
    // shaping differs across OSes, so other platforms skip the exact hash
    // instead of flaking (geometry invariants still run everywhere).
    if !cfg!(target_os = "macos") && std::env::var("ZELO_UPDATE_GOLDEN").is_err() {
        return Ok(());
    }
    let update = std::env::var("ZELO_UPDATE_GOLDEN").is_ok();
    std::fs::create_dir_all(golden_dir())?;

    for scale_factor in [1.0_f32, 1.5, 2.0] {
        let (name, line) = render_line(scale_factor)?;
        let path = golden_dir().join(&name);
        if update {
            std::fs::write(&path, format!("{line}\n"))?;
            continue;
        }
        let expected = std::fs::read_to_string(&path).map_err(|error| {
            format!(
                "missing golden {}: {error}. Regenerate with ZELO_UPDATE_GOLDEN=1",
                path.display()
            )
        })?;
        assert_eq!(
            expected.trim(),
            line,
            "{} changed: regenerate with ZELO_UPDATE_GOLDEN=1 only for a deliberate change",
            path.display()
        );
    }
    Ok(())
}
