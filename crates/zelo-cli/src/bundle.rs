//! `zelo bundle --bin <name> [--icon <png>]` — assemble a minimal macOS
//! `.app` skeleton around an already-built binary (ADR 0007). Signing and
//! notarization are deliberately the author's (see `docs/PACKAGING.md`).

use std::path::{Path, PathBuf};

/// Bundles `bin` (found under the target dir's `release/` then `debug/`)
/// into `target/bundle/<AppName>.app` and returns the bundle path.
pub fn run_bundle(bin: &str, icon: Option<&Path>) -> Result<PathBuf, String> {
    if bin.is_empty() || bin.contains('/') || bin.contains('\\') || bin == "." || bin == ".." {
        return Err(format!("invalid --bin name {bin:?}"));
    }
    if let Some(icon) = icon
        && !icon.exists()
    {
        return Err(format!("icon {} does not exist", icon.display()));
    }
    let target_dir = match std::env::var("CARGO_TARGET_DIR") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from("target"),
    };
    let source = [bin.to_owned(), format!("{bin}.exe")]
        .iter()
        .flat_map(|name| {
            [
                target_dir.join("release").join(name),
                target_dir.join("debug").join(name),
            ]
        })
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            format!(
                "built binary {bin} not found under {} (release/ or debug/); \
                 run `cargo build --release` first",
                target_dir.display()
            )
        })?;

    let (bundle_name, display_name) = app_names(bin);
    let bundle = target_dir.join("bundle").join(format!("{bundle_name}.app"));
    let contents = bundle.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    for dir in [&macos, &resources] {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    }
    let dest = macos.join(bin);
    std::fs::copy(&source, &dest).map_err(|error| {
        format!(
            "cannot copy {} to {}: {error}",
            source.display(),
            dest.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }

    let has_icon = match icon {
        Some(icon) => convert_icon(icon, &resources),
        None => false,
    };
    let plist = plist_for(bin, &display_name, &bundle_name, has_icon);
    std::fs::write(contents.join("Info.plist"), plist)
        .map_err(|error| format!("cannot write Info.plist: {error}"))?;
    Ok(bundle)
}

/// `(bundle dir name, display name)`: `my-app` → (`MyApp`, `My App`).
fn app_names(bin: &str) -> (String, String) {
    let mut bundle = String::new();
    let mut display = String::new();
    for word in bin.split(['-', '_']).filter(|word| !word.is_empty()) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            let capitalized: String = first.to_uppercase().collect::<String>() + chars.as_str();
            bundle.push_str(&capitalized);
            if !display.is_empty() {
                display.push(' ');
            }
            display.push_str(&capitalized);
        }
    }
    if bundle.is_empty() {
        bundle.push_str(bin);
        display.push_str(bin);
    }
    (bundle, display)
}

fn plist_for(bin: &str, display_name: &str, bundle_name: &str, has_icon: bool) -> String {
    let identifier = format!(
        "app.zelo.{}",
        bin.to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            })
            .collect::<String>()
    );
    let icon_entry = if has_icon {
        "    <key>CFBundleIconFile</key>\n    <string>AppIcon</string>\n"
    } else {
        ""
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20   <key>CFBundleName</key>\n\
         \x20   <string>{}</string>\n\
         \x20   <key>CFBundleDisplayName</key>\n\
         \x20   <string>{}</string>\n\
         \x20   <key>CFBundleExecutable</key>\n\
         \x20   <string>{}</string>\n\
         \x20   <key>CFBundleIdentifier</key>\n\
         \x20   <string>{}</string>\n\
         \x20   <key>CFBundlePackageType</key>\n\
         \x20   <string>APPL</string>\n\
         \x20   <key>CFBundleShortVersionString</key>\n\
         \x20   <string>0.1.0</string>\n\
         \x20   <key>CFBundleVersion</key>\n\
         \x20   <string>0.1.0</string>\n\
         \x20   <key>LSMinimumSystemVersion</key>\n\
         \x20   <string>11.0</string>\n\
         {}\
         </dict>\n\
         </plist>\n",
        xml_escape(bundle_name),
        xml_escape(display_name),
        xml_escape(bin),
        xml_escape(&identifier),
        icon_entry,
    )
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The ten standard macOS `.iconset` entries and their exact pixel sizes.
/// Passing one raw PNG to all ten makes macOS scale it itself and produces
/// blurry/mis-sized variants; resizing per entry keeps every raster crisp.
const ICONSET_ENTRIES: [(&str, u32); 10] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
];

/// Converts `icon` (any PNG) to `Resources/AppIcon.icns` via the platform
/// `iconutil`, when present. Returns whether an icon file was written.
fn convert_icon(icon: &Path, resources: &Path) -> bool {
    let available = std::process::Command::new("iconutil")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !available {
        eprintln!(
            "iconutil not found; skipping icon (install Xcode command line tools to convert it)"
        );
        return false;
    }
    let iconset = resources.join("AppIcon.iconset");
    let _ = std::fs::remove_dir_all(&iconset);
    if std::fs::create_dir_all(&iconset).is_err() {
        eprintln!("cannot create {}; skipping icon", iconset.display());
        return false;
    }
    for (name, pixels) in ICONSET_ENTRIES {
        let dest = iconset.join(name);
        let resized = std::process::Command::new("sips")
            .arg("-z")
            .arg(pixels.to_string())
            .arg(pixels.to_string())
            .arg(icon)
            .arg("--out")
            .arg(&dest)
            .output()
            .is_ok_and(|output| output.status.success() && dest.exists());
        if !resized {
            // `sips` is macOS-only; keep the previous behaviour elsewhere.
            let _ = std::fs::copy(icon, &dest);
        }
    }
    let dest = resources.join("AppIcon.icns");
    let converted = std::process::Command::new("iconutil")
        .arg("-c")
        .arg("icns")
        .arg(&iconset)
        .arg("-o")
        .arg(&dest)
        .output()
        .is_ok_and(|output| output.status.success() && dest.exists());
    let _ = std::fs::remove_dir_all(&iconset);
    if !converted {
        eprintln!(
            "iconutil could not convert {}; bundling without an icon",
            icon.display()
        );
    }
    converted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iconset_entries_cover_all_ten_standard_sizes() {
        assert_eq!(ICONSET_ENTRIES.len(), 10);
        let expected = [
            ("icon_16x16.png", 16),
            ("icon_16x16@2x.png", 32),
            ("icon_32x32.png", 32),
            ("icon_32x32@2x.png", 64),
            ("icon_128x128.png", 128),
            ("icon_128x128@2x.png", 256),
            ("icon_256x256.png", 256),
            ("icon_256x256@2x.png", 512),
            ("icon_512x512.png", 512),
            ("icon_512x512@2x.png", 1024),
        ];
        assert_eq!(ICONSET_ENTRIES, expected);
        for (index, (name, pixels)) in ICONSET_ENTRIES.iter().enumerate() {
            assert!(name.starts_with("icon_") && name.ends_with(".png"));
            assert!(*pixels > 0, "{name} has a real raster size");
            assert!(
                ICONSET_ENTRIES[index + 1..]
                    .iter()
                    .all(|(other, _)| other != name),
                "{name} is listed once"
            );
        }
    }
}
