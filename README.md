# Zelo

A lean, CPU-first reactive native Rust UI framework with a GPU-ready `PaintIR` and first-class headless verification.

## Quick Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

See [ARCHITECTURE.md](ARCHITECTURE.md) for the crate layout and design invariants, and [docs/ROADMAP.md](docs/ROADMAP.md) for current milestones.
