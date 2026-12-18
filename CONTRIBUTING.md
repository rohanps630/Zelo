# Contributing

Thanks for considering a change. The short version: keep the DAG,
keep the lints, prove behavior with a failing-then-passing test.

## Gate

CI (`.github/workflows/ci.yml`) is the public gate. Run its steps
locally before submitting:

```bash
rustup target add wasm32-unknown-unknown
python3 scripts/check_boundaries.py
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings -D clippy::perf
cargo check --lib -p zelo --no-default-features
cargo test --workspace --no-fail-fast
cargo run -p zelo-cli -- check
cargo run -p zelo-cli -- doctor
cargo check -p zelo-web --target wasm32-unknown-unknown
```

`AGENTS.md` is the full operating guide (invariants, where things
live, testing discipline); `docs/LIMITATIONS.md` lists known gaps so
you do not "fix" a deliberate decision by accident.

## Rules that bite

- Workspace lints deny `unsafe`, `unwrap`, `expect`, `panic`, `dbg!`
  — including in tests. Use `Result`, `assert!`, `assert_eq!`, `matches!`.
- No file over 550 lines. Extract (pure move first) before growing a
  near-limit file; put new tests in new files.
- Every fix ships a regression test that fails before the fix and a
  planted-fault proof (break it, watch it fail, restore by hand).
  Never weaken an existing test to get green.
- Never run mutation testing as part of development; proposed
  mutants are listed for a separate, approved run.
- MSRV is Rust 1.88: a clean build on a newer toolchain does not
  prove MSRV safety. Avoid APIs stabilized after 1.88.
- Public API changes go in `CHANGELOG.md` (Unreleased) with a
  migration note.
