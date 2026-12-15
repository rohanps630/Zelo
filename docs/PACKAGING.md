# Packaging

What Zelo owns is a minimal bundler (ADR 0007); signing, notarization and
installers are the author's. Windows and Linux are **NOT VERIFIED** here —
the options below are documented starting points, not tested paths.

## macOS: `zelo bundle`

```bash
cargo build --release
cargo run -p zelo-cli -- bundle --bin myapp            # target/release/myapp
cargo run -p zelo-cli -- bundle --bin myapp --icon icon.png
```

This writes `target/bundle/<AppName>.app` with `Contents/MacOS/<bin>`, an
`Info.plist` (`CFBundleName`/`CFBundleDisplayName` derived from the binary
name — keep them in sync with `WindowOptions::app_name` in code),
`CFBundleExecutable`, package type, version `0.1.0`, and a placeholder
bundle identifier `app.zelo.<bin>` that you **should change** to your own
reverse-DNS id before shipping. The icon converts only when the platform
`iconutil` is present (Xcode command line tools); otherwise the bundle is
written icon-less with a printed note. The bundle is **unsigned**;
macOS Gatekeeper will refuse it until you sign it.

### Signing and notarization (yours to run)

These need your Apple Developer certificate and App Store Connect tooling;
Zelo never touches keychains or certificates. The usual sequence:

```bash
# 1. Sign the bundle (replace the identity with yours):
codesign --force --deep --options runtime --sign "Developer ID Application: YOUR NAME (TEAMID)" \
  target/bundle/MyApp.app

# 2. Verify the signature:
codesign --verify --deep --strict --verbose=2 target/bundle/MyApp.app

# 3. Zip for notarization, submit, and wait for the result:
ditto -c -k --keepParent target/bundle/MyApp.app MyApp.zip
xcrun notarytool submit MyApp.zip --apple-id YOUR_APPLE_ID --team-id TEAMID --wait

# 4. Staple the ticket onto the bundle:
xcrun stapler staple target/bundle/MyApp.app
```

Never commit certificates, passwords, or notary credentials anywhere.

## Windows — NOT VERIFIED

Options to evaluate when packaging Windows (**NOT VERIFIED** on this
programme; no Windows host was available):

- `cargo-packager` (external tool): builds `.msi`/`.exe` installers from
  cargo metadata; the usual choice for scripted Windows packaging.
- `cargo-bundle`: produces an `.app`-style bundle layout; more relevant
  to macOS-shaped distribution.
- Hand-rolled: copy the built `.exe` plus any runtime assets into a
  folder and zip it — workable for direct distribution, no installer.

Signing (``signtool``) and SmartScreen reputation are the author's.

## Linux — NOT VERIFIED

Options (**NOT VERIFIED**; no Linux desktop was available):

- `cargo-packager`: `.deb`/`.rpm`/AppImage outputs from one config.
- A plain zip/tarball of the binary plus a `.desktop` file for manual installs.
- Flatpak/AppImage are larger commitments (separate manifests/runtimes)
  and are out of scope for a minimal bundler.

There is no `zelo bundle` output for Windows/Linux yet (ADR 0007 scopes
the in-tree bundler to the macOS skeleton); use an external packager
there, and keep this file's status honest until someone runs it.
