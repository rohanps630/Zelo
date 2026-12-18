# Release checklist

What a maintainer runs before any version bump, tag, or publish.
Phase 10 froze the surface and recorded the publish decision
(not published for 1.0 — `docs/PUBLISH.md`); this checklist is the
mechanical path when that decision changes. Nothing here was run
against a remote: CI steps are configuration until a remote run is
observed.

## Gate (all must pass, one cargo build at a time)

The generated consumer tests invoke rustfmt, Clippy and a nested WASM
build. Install the components before running workspace tests on each toolchain.

```bash
rustup component add rustfmt clippy
rustup target add wasm32-unknown-unknown
rustup component add --toolchain 1.88 rustfmt clippy
rustup target add --toolchain 1.88 wasm32-unknown-unknown
```

- [ ] `python3 scripts/check_boundaries.py`
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings -D clippy::perf`
- [ ] `RUSTFLAGS="-D warnings" cargo check --lib -p zelo --no-default-features`
      (lean consumer build; the flag matches CI and catches feature-gated
      dead code)
- [ ] LOC ratchet: no `.rs` file over 550 lines
- [ ] `cargo test --workspace --no-fail-fast`
- [ ] `cargo +1.88 test --workspace --no-fail-fast` (MSRV)
- [ ] `cargo test --doc -p zelo`
- [ ] Manifest drift + prelude freeze + error-code tests
      (`--test manifest_drift --test prelude_freeze --test error_codes`)
- [ ] Golden suite unchanged (`git status` clean under
      `crates/zelo/tests/golden/`; regeneration needs a named pixel
      cause and its own reviewed commit)
- [ ] `cargo run -p zelo-cli -- check` (1728 frames, 0 violations)
- [ ] `cargo run -p zelo-cli -- doctor`
- [ ] `cargo run -p zelo-cli -- manifest` (validates ZELO-009 path)
- [ ] `cargo run -p zelo-cli -- inspect tree|a11y|focus` smoke
- [ ] `python3 scripts/check_docs_ratchet.py`
- [ ] GPU parity: `cargo test -p zelo-gpu gpu_cpu_parity` and the
      `audit_gpu` release suite with `ZELO_REQUIRE_GPU_TESTS=1`
      (macOS adapter host)
- [ ] Wasm: `cargo check -p zelo-web --target wasm32-unknown-unknown`
      (plain and `--features catalog`)
- [ ] `./scripts/build_web.sh` within the 1.5 MiB gz budget
- [ ] Reference journeys: `cargo run --release -p zelo --example
      reference -- --headless all` + PNG review
- [ ] CI YAML re-parsed; new steps present

## Versioning & publish (maintainer only)

- [ ] `CHANGELOG.md` Unreleased section finalized for the version
      (0.x policy at the top of that file applies)
- [ ] Workspace version bumped once (all crates inherit)
- [ ] `docs/PUBLISH.md` dry-run table re-run in dependency order
      derived from the package graph including optional dependencies
      (core → paint → cpu/platform → kit/harness → gpu → facade → web/cli)
- [ ] Tag/publish only on explicit maintainer instruction — phase
      branches are never pushed/merged/tagged by agents
- [ ] Downstream smoke: scratch crate depends on the published
      version and builds the README minimal app

## Honest cells that block a "1.0" claim

See `docs/1.0-READINESS.md`: human AT sessions, native IME rows
beyond M1, real GPU device loss, native Windows/Linux sessions,
and the remaining macOS cells (hot DPI, focus loss, dialogs,
touch) are NOT VERIFIED and must not be upgraded by this
checklist. (Web steps 10/11/16 closed scripted 2026-12-17; macOS
scripted resize/OS-close/dead-key-IME likewise — see the run
records.) (The agent build-off **PASSED** on
2026-12-12 — fresh agent, zero source reads, app compiled +
headless journey passed; see `docs/BUILD-OFF.md`.)
