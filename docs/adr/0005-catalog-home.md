# ADR 0005 — Catalog stays feature-gated in the facade for 1.0

**Status:** Accepted (Phase 10, B1).

## Context

The component catalog (`zelo::catalog`, 32 pages) is the living
documentation and the `zelo check` sweep target. Options for 1.0:
(a) keep it as an opt-in feature of the `zelo` facade, or (b) extract
a `zelo-catalog` crate. Extraction touches the crate DAG, publish
metadata, dev-dependency wiring for every catalog test, and the
CLI's feature set — churn with no user-visible benefit during a
stabilization phase whose job is freezing, not moving.

## Decision

Keep the catalog feature-gated inside the facade for 1.0:
`zelo = { features = ["catalog"] }`. Default builds never link it
(the lean check `cargo check --lib -p zelo --no-default-features`
proves the surface without it). Revisit extraction only after 1.0,
with the manifest (`docs/MANIFEST.md`) as the stable contract that
makes a future move safe.

## Consequences

- Consumers opt in explicitly; demo code never leaks into apps.
- `zelo check`, goldens, and the manifest drift test keep one home.
- A future `zelo-catalog` extraction is a pure move guarded by the
  byte-pinned manifest and the unchanged golden suite.
