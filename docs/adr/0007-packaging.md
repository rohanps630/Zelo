# ADR 0007 — Packaging: a minimal `.app` bundler in the CLI, signing stays the author's

**Status:** Accepted (Phase B, Task B5; new `zelo bundle`, no new dependencies).

## Context

A Zelo app that wants to ship on macOS needs a `.app` bundle: a directory
with `Contents/MacOS/<binary>`, an `Info.plist`, and optionally an icon.
Today the framework offers nothing: the app author hand-writes the plist,
copies binaries by hand, and rediscovers the layout each time.
`WindowOptions::app_name` already documents that `CFBundleName` /
`CFBundleDisplayName` is what AppKit shows as the menu/Dock name, so the
naming contract exists — only the file-writing step is missing.

The options:

1. **Point at `cargo-bundle` / `cargo-packager`.** Both are reasonable
   external tools and handle metadata, icons, installers and (for
   packager) signing. But they are not installed by default, they carry
   their own config schema to learn, and a new Zelo user who just wants
   "run my app as a bundle on this Mac" faces a tool-acquisition step
   before the first success. We also must not depend on them (no new
   third-party dependencies in this workspace).
2. **Own a minimal bundler in `zelo-cli`.** Writing the skeleton is small
   and dependency-free: create the directory layout, copy the built
   binary, write one plist. Icon generation delegates to the platform's
   own `iconutil` when present and skips with a message otherwise.
   Signing, notarization, DMG/installer creation and store submission
   stay outside — they need the author's certificates and accounts by
   definition, and `docs/PACKAGING.md` documents the exact commands.
3. **Do nothing.** Leaves every app author hand-rolling the same
   skeleton, with the plist keys (the part that is easy to get subtly
   wrong, e.g. the executable name) rediscovered by trial and error.

## Decision

Build the minimal bundler (option 2), scoped deliberately narrow:

- `zelo bundle --bin <name> [--icon <png>]` copies the already-built
  binary (`target/release/<bin>`, else `target/debug/<bin>`, honouring
  `CARGO_TARGET_DIR`) into `target/bundle/<AppName>.app`.
- `Info.plist` carries `CFBundleName`/`CFBundleDisplayName` derived from
  the binary name (matching the `WindowOptions::app_name` guidance to
  keep the two in sync), `CFBundleExecutable`, a placeholder
  reverse-DNS identifier (`app.zelo.<bin>`) the author should change,
  package type and minimum system version. `CFBundleIconFile` is emitted
  only when an icon was actually converted.
- Icons are converted only with the platform `iconutil` when present;
  otherwise the bundle is written without one and the CLI says so.
  No signing, notarization, keychain or certificate access of any kind.
- Windows and Linux packaging are documented options only
  (`docs/PACKAGING.md`, marked NOT VERIFIED); external packagers remain
  the authors' choice there.

Consequences: the CLI gains ~150 lines of file assembly whose failure
modes are mundane IO errors; the bundle skeleton is deliberately
unsigning-ready but unsigned, and `docs/PACKAGING.md` carries the
signing/notarization commands as text for the author to run.
