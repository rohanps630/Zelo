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
use zelo::catalog::{Catalog, PageId};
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

/// The golden file this OS compares against. macOS (where goldens are
/// regenerated) uses `<name>`. Off macOS a sibling `<stem>.not-macos.txt`,
/// when present, pins that platform family's exact checksum instead: at
/// 2.0x the catalog renders one pixel one channel-step apart on Linux and
/// Windows (identical to each other; an x86_64 build under Rosetta matches
/// macOS, so it is an OS difference, not float arithmetic). Both stay exact;
/// CI uploads the off-macOS frame (`golden-actual-*`) when one drifts.
fn golden_path(name: &str) -> PathBuf {
    let primary = golden_dir().join(name);
    if cfg!(target_os = "macos") {
        return primary;
    }
    let alternate = golden_dir().join(name.replace(".txt", ".not-macos.txt"));
    if alternate.exists() {
        alternate
    } else {
        primary
    }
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
        let path = golden_path(&name);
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

// ---------- Multi-page grid golden (T31g) ----------

/// Coarse block-mean luminance grid: 32x32 physical-pixel blocks, each
/// the mean of (r+g+b)/3 over the block. Tolerance-based comparison
/// survives one-pixel AA drift while still catching layout/colour
/// regressions a hash alone cannot localize.
fn block_grid(pixels: &[u8], width: usize, height: usize) -> Vec<u8> {
    const BLOCK: usize = 32;
    let cols = width.div_ceil(BLOCK);
    let rows = height.div_ceil(BLOCK);
    let mut grid = Vec::with_capacity(cols * rows);
    for by in 0..rows {
        for bx in 0..cols {
            let (mut sum, mut count) = (0u64, 0u64);
            for y in (by * BLOCK)..((by + 1) * BLOCK).min(height) {
                for x in (bx * BLOCK)..((bx + 1) * BLOCK).min(width) {
                    let i = (y * width + x) * 4;
                    if let Some(px) = pixels.get(i..i + 3) {
                        sum += u64::from(px[0]) + u64::from(px[1]) + u64::from(px[2]);
                        count += 1;
                    }
                }
            }
            let mean = if count > 0 { sum / (count * 3) } else { 0 };
            grid.push(mean.min(255) as u8);
        }
    }
    grid
}

fn grid_to_hex(grid: &[u8]) -> String {
    grid.iter().map(|b| format!("{b:02x}")).collect()
}

fn grid_from_hex(hex: &str) -> Vec<u8> {
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

/// Worst absolute per-block difference; `u8::MAX` on shape mismatch.
fn grid_max_diff(expected: &[u8], actual: &[u8]) -> u8 {
    if expected.len() != actual.len() {
        return u8::MAX;
    }
    expected
        .iter()
        .zip(actual.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0)
}

struct PageCase {
    name: String,
    page: PageId,
    dark: bool,
    hover_label: Option<&'static str>,
    click_label: Option<&'static str>,
}

/// Case-name slug for a page title: lowercased, runs of non-alphanumerics
/// collapsed to one `-`, edges trimmed (e.g. `TextInput & Textarea` ->
/// `textinput-textarea`).
fn page_slug(title: &str) -> String {
    let mut slug = String::with_capacity(title.len());
    let mut pending_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(ch.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    slug
}

/// Every catalog page in both themes at 1.0 DPR (64 cases), plus the two
/// stateful interaction cases. Names stay unique: the stateful
/// `button-hover-dark` / `dialog-open-dark` differ from the plain
/// `button-dark` / `dialog-dark` page cases.
fn page_cases() -> Vec<PageCase> {
    let mut cases: Vec<PageCase> = Vec::with_capacity(PageId::ALL.len() * 2 + 2);
    for page in PageId::ALL {
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            cases.push(PageCase {
                name: format!("{}-{theme}", page_slug(page.title())),
                page,
                dark,
                hover_label: None,
                click_label: None,
            });
        }
    }
    cases.push(PageCase {
        name: "button-hover-dark".to_owned(),
        page: PageId::Button,
        dark: true,
        hover_label: Some("Primary"),
        click_label: None,
    });
    cases.push(PageCase {
        name: "dialog-open-dark".to_owned(),
        page: PageId::Dialog,
        dark: true,
        hover_label: None,
        click_label: Some("Open dialog"),
    });
    cases
}

#[test]
fn multi_page_grid_golden() -> Result<(), Box<dyn std::error::Error>> {
    let update = std::env::var("ZELO_UPDATE_GOLDEN").is_ok();
    let path = golden_dir().join("catalog-pages.txt");
    let mut lines: Vec<String> = Vec::new();
    let mut mismatches: Vec<String> = Vec::new();
    let expected_text = if update {
        String::new()
    } else {
        std::fs::read_to_string(&path).map_err(|error| {
            format!(
                "missing multi-page golden {}: {error}. Regenerate with ZELO_UPDATE_GOLDEN=1",
                path.display()
            )
        })?
    };
    let expected: std::collections::HashMap<&str, &str> = expected_text
        .lines()
        .filter_map(|line| line.split_once(' '))
        .collect();

    for case in &page_cases() {
        let mut agent = Agent::new(
            Runtime::new(Catalog::with_page(case.page, case.dark), VIEWPORT),
            1.0,
        );
        agent.wait_until_quiescent(8)?;
        if let Some(label) = case.click_label {
            let _ = agent.click_label_nth(label, 0);
            agent.wait_until_quiescent(8)?;
        }
        if let Some(label) = case.hover_label
            && let Some(point) = agent.label_center(label)
        {
            agent.target_mut().pointer_move(point);
            agent.wait_until_quiescent(8)?;
        }
        let surface = agent.target().surface();
        let (width, height) = (surface.width() as usize, surface.height() as usize);
        let pixels = masked_pixels(&agent);
        let hash = checksum(&pixels);
        let grid = block_grid(&pixels, width, height);
        let line = format!(
            "{} {width}x{height} {hash:016x} {}",
            case.name,
            grid_to_hex(&grid)
        );
        if update {
            lines.push(line);
            continue;
        }
        let Some(rest) = expected.get(case.name.as_str()) else {
            mismatches.push(format!("{}: missing from catalog-pages.txt", case.name));
            continue;
        };
        let expected_grid_hex = rest.rsplit(' ').next().unwrap_or("");
        let expected_grid = grid_from_hex(expected_grid_hex);
        let worst = grid_max_diff(&expected_grid, &grid);
        if worst > 2 {
            // Keep the actual frame for visual diffing (CI uploads it).
            let actual = Path::new(env!("CARGO_TARGET_TMPDIR")).join("golden-actual");
            std::fs::create_dir_all(&actual)?;
            std::fs::write(
                actual.join(format!("{}.png", case.name)),
                agent.encode_png()?,
            )?;
            mismatches.push(format!(
                "{}: worst block diff {worst} (tolerance 2); expected hash-line `{}`, rendered `{line}`",
                case.name, rest
            ));
        }
    }
    if update {
        std::fs::write(&path, format!("{}\n", lines.join("\n")))?;
        return Ok(());
    }
    assert!(
        mismatches.is_empty(),
        "multi-page golden drift (regenerate with ZELO_UPDATE_GOLDEN=1 only for a deliberate change):\n{}",
        mismatches.join("\n")
    );
    Ok(())
}

#[test]
fn perturbed_grid_fails_the_tolerance_check() {
    let grid = vec![100_u8; 64];
    let mut shifted = grid.clone();
    shifted[17] = 140;
    assert_eq!(grid_max_diff(&grid, &shifted), 40);
    assert!(
        grid_max_diff(&grid, &shifted) > 2,
        "perturbation must be detected"
    );
    assert_eq!(grid_max_diff(&grid, &grid), 0);
    assert_eq!(grid_max_diff(&grid, &grid[..10]), u8::MAX);
}
