//! Deterministic pixel baselines for the component catalog.
//!
//! The geometry invariants cannot see a one-pixel text shift, a wrong border
//! colour, or a dropped glyph, so this test hashes the presented surface and
//! compares it against a checked-in checksum. The harness registers the
//! bundled Inter font by default (`zelo-cpu`'s `bundled-font` feature), so
//! shaping and rasterisation are identical on every OS and the checksum
//! runs everywhere. The one OS-dependent string, the shortcut keycap ("⌘K" on
//! macOS, "Ctrl+K" elsewhere), is masked before hashing. Regenerate with
//! `ZELO_UPDATE_GOLDEN=1 cargo test -p zelo --test golden` and commit the
//! result.

use std::path::{Path, PathBuf};

use zelo::app::Runtime;
use zelo::catalog::Catalog;
use zelo_core::Size;
use zelo_harness::{Agent, HarnessTarget};

const VIEWPORT: Size = Size::new(900.0, 680.0);

/// Shortcut labels that differ by OS (`catalog::shell::shortcut_hint`).
const PLATFORM_HINTS: [&str; 2] = ["⌘K", "Ctrl+K"];

/// Logical width masked leftward from a hint's right edge: wider than
/// either label's keycap.
const HINT_MASK_WIDTH: f32 = 56.0;

/// The surface's RGBA bytes with each visible platform hint blanked. The
/// top-bar keycap is right-aligned, so its right edge is the same on every OS
/// and `HINT_MASK_WIDTH` leftward of it (plus a pixel of antialiasing) covers
/// either label. Hints outside the viewport fall off the surface.
fn masked_pixels(agent: &Agent<Runtime<Catalog>>) -> Vec<u8> {
    let surface = agent.target().surface();
    let (width, height) = (surface.width() as usize, surface.height() as usize);
    let scale = agent.scale_factor();
    let mut pixels = surface.pixels().to_vec();
    for (_, node) in agent.arena().iter() {
        let is_hint = node
            .label
            .as_deref()
            .is_some_and(|label| PLATFORM_HINTS.contains(&label));
        if !node.visible || !is_hint {
            continue;
        }
        let b = node.bounds;
        let right = b.x + b.width;
        let left = right - HINT_MASK_WIDTH;
        let x0 = ((left * scale).floor() - 1.0).max(0.0) as usize;
        let x1 = ((right * scale).ceil() + 1.0).max(0.0) as usize;
        let y0 = ((b.y * scale).floor() - 1.0).max(0.0) as usize;
        let y1 = (((b.y + b.height) * scale).ceil() + 1.0).max(0.0) as usize;
        for y in y0..y1.min(height) {
            let row = y * width;
            if let Some(span) = pixels.get_mut((row + x0.min(width)) * 4..(row + x1.min(width)) * 4)
            {
                span.fill(0);
            }
        }
    }
    // The stage scrollbar lane (rightmost ~14 logical px): thumb geometry
    // derives from measured content height, whose sub-pixel rounding can
    // vary by platform text metrics even with the bundled font.
    let lane_x0 = width.saturating_sub((14.0 * scale).ceil() as usize);
    for y in 0..height {
        let row = y * width;
        if let Some(span) = pixels.get_mut((row + lane_x0) * 4..(row + width) * 4) {
            span.fill(0);
        }
    }
    pixels
}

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
/// Renders the catalog at `scale_factor`: (golden file name, checksum line, PNG).
fn render_line(scale_factor: f32) -> Result<(String, String, Vec<u8>), Box<dyn std::error::Error>> {
    let mut agent = Agent::new(Runtime::new(Catalog::new(), VIEWPORT), scale_factor);
    agent.wait_until_quiescent(8)?;
    let surface = agent.target().surface();
    let name = format!("catalog-{scale_factor:.1}x.txt");
    let line = format!(
        "{}x{} {:016x}",
        surface.width(),
        surface.height(),
        checksum(&masked_pixels(&agent))
    );
    Ok((name, line, agent.encode_png()?))
}

#[test]
fn catalog_pixels_match_the_golden_checksums() -> Result<(), Box<dyn std::error::Error>> {
    let update = std::env::var("ZELO_UPDATE_GOLDEN").is_ok();
    std::fs::create_dir_all(golden_dir())?;

    let mut mismatches = Vec::new();
    for scale_factor in [1.0_f32, 1.5, 2.0] {
        let (name, line, png) = render_line(scale_factor)?;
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
        if expected.trim() != line {
            // Keep the actual frame so a cross-OS mismatch can be diffed
            // (CI uploads this directory when the job fails).
            let actual = Path::new(env!("CARGO_TARGET_TMPDIR")).join("golden-actual");
            std::fs::create_dir_all(&actual)?;
            std::fs::write(actual.join(name.replace(".txt", ".png")), png)?;
        }
        if expected.trim() != line {
            mismatches.push(format!(
                "{}: expected `{}`, rendered `{line}`",
                path.display(),
                expected.trim()
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "golden pixels changed (regenerate with ZELO_UPDATE_GOLDEN=1 only for a deliberate change):\n{}",
        mismatches.join("\n")
    );
    Ok(())
}
