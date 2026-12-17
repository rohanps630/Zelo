#!/usr/bin/env bash
# Packages a built Zelo binary into a minimal macOS .app bundle
# (Phase 7/J14): Info.plist keys (display name, icon) are what AppKit
# shows in the menu bar and Dock, so a bare `cargo run` binary name
# must never be the user-facing identity.
#
# Usage: scripts/package_app.sh <binary> <AppDisplayName> <dest.app> [bundle-id]
# The icon defaults to assets/Zelo.icns next to this script.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
binary="${1:?usage: package_app.sh <binary> <AppDisplayName> <dest.app> [bundle-id]}"
app_name="${2:?app display name required}"
dest="${3:?destination .app path required}"
bundle_id="${4:-org.zelo.app}"
icon="${ZELO_APP_ICON:-$ROOT/assets/Zelo.icns}"
exe="$(basename "$binary")"

mkdir -p "$dest/Contents/MacOS" "$dest/Contents/Resources"
cp "$binary" "$dest/Contents/MacOS/$exe"
chmod +x "$dest/Contents/MacOS/$exe"
if [ -f "$icon" ]; then
  cp "$icon" "$dest/Contents/Resources/Zelo.icns"
fi

# P2-15: Info.plist values are XML text — escape the five XML entities so
# a display name like `A & B` or a quote in the executable name still
# round-trips through an XML parser. Matches `bundle.rs`'s `xml_escape`.
xml_escape() {
  local value="$1"
  value="${value//&/&amp;}"
  value="${value//</&lt;}"
  value="${value//>/&gt;}"
  value="${value//\"/&quot;}"
  value="${value//\'/&apos;}"
  printf '%s' "$value"
}

cat > "$dest/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDisplayName</key><string>$(xml_escape "$app_name")</string>
	<key>CFBundleName</key><string>$(xml_escape "$app_name")</string>
	<key>CFBundleExecutable</key><string>$(xml_escape "$exe")</string>
	<key>CFBundleIconFile</key><string>Zelo</string>
	<key>CFBundleIdentifier</key><string>$(xml_escape "$bundle_id")</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>0.10.0</string>
	<key>LSMinimumSystemVersion</key><string>13.0</string>
	<key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
echo "Packaged: $dest (display name: $app_name, icon: $icon)"
