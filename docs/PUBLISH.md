# Publish decision & metadata (Phase 10, B3)

## Decision

**Not published for 1.0.** Zelo stays at `0.10.0`, distributed as a
path/git checkout (the README recipe). Nothing was published in
Phase 10, and publishing remains a maintainer decision after the
NOT VERIFIED cells in `docs/1.0-READINESS.md` (human AT sessions,
native IME, real device loss, native Windows/Linux) are closed or
explicitly accepted. The metadata below makes a future publish
mechanical; it does not claim publish-readiness.

## Metadata

Defined once in the root `Cargo.toml` `[workspace.package]` and
inherited by every crate (`*.workspace = true`):

- `description` — crates with a crate-specific line (`zelo`
  inherits the workspace line; `zelo-gpu`/`zelo-web` keep their own)
- `repository` — `https://github.com/rohanps630/Zelo`
- `readme` — `README.md` (verified inside packaged crates)
- `keywords` — `gui`, `ui`, `widgets`, `accessibility`, `desktop`
- `categories` — `gui`
- pre-existing: `version`, `edition`, `rust-version`, `license`,
  `authors`

## Dry-run evidence (2026-12-12, this worktree)

Commands: `cargo package --list -p <crate> --allow-dirty` and
`cargo publish -p <crate> --dry-run --allow-dirty`, one crate at a
time, scratch target dir. Nothing was uploaded (dry run).

| Crate | `package --list` | `publish --dry-run` |
|---|---|---|
| `zelo-core` | PASS | PASS (packaged, built, upload aborted by dry run) |
| `zelo-paint` | PASS | FAIL — `no matching package named 'zelo-core' found` |
| `zelo-cpu` | PASS | FAIL — same unpublished `zelo-core` dep |
| `zelo-platform` | PASS | FAIL — same |
| `zelo-kit` | PASS | FAIL — same |
| `zelo-harness` | PASS | FAIL — same |
| `zelo-gpu` | PASS | FAIL — same |
| `zelo` | PASS | FAIL — same |
| `zelo-web` | PASS | FAIL — `no matching package named 'zelo' found` |
| `zelo-cli` | PASS | FAIL — `no matching package named 'zelo' found` |

Interpretation (not hidden): workspace path dependencies rewrite to
version dependencies when packaged, and those versions are not on
crates.io yet — publishing requires the dependency order derived from
the actual package graph, including optional dependencies
(core → paint → cpu/platform → kit/harness → gpu → facade → web/cli)
with real uploads in between, which Phase 10 explicitly does not
do. The facade declares `zelo-gpu` as an optional dependency, so
`zelo-gpu` must publish before `zelo`. With `CARGO_NET_OFFLINE=true` every dry run additionally fails
at the registry index (`attempting to make an HTTP request, but
--offline was specified`); the table above is the online result.

## When publishing is approved

1. Bump/reconcile versions per `CHANGELOG.md` policy (0.x rules).
2. Publish in DAG order above, waiting for index propagation.
3. Re-run each crate's dry run in order; then verify a downstream
   consumer builds from `version = "0.10.0"` in a scratch crate.
4. Keep the path recipe in README until the published build is
   the verified one.
