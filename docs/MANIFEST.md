# Component/contract manifest

`docs/component-manifest.json` is the machine-readable contract for
the public widget surface: one row per component family and one row
per catalog page. Agents and CI read it instead of scanning source.

## Commands

```bash
cargo run -p zelo-cli -- manifest          # print the manifest JSON
cargo run -p zelo-cli -- manifest > docs/component-manifest.json   # regenerate the checked-in copy
```

The CLI validates the generated document (schema v1) before printing;
an invalid document fails with `[ZELO-009] invalid manifest: …`
(see `docs/ERRORS.md`). `zelo inspect manifest` prints the same
document (Phase 10 inspection tools).

## Schema (v1)

Top level: `schema_version` (integer, currently `1`), `generated_from`,
`components` (array), `pages` (array).

Component row:

| Field | Meaning |
|---|---|
| `name` | kebab-case family slug (e.g. `text-field`) |
| `constructors` | public prelude constructor(s) implementing the family |
| `semantic_roles` | `SemanticRole` variant names the emitted tree carries |
| `a11y_states` | accessibility states advertised (checked, expanded, numeric, …) |
| `a11y_actions` | AccessKit action names advertised |
| `state_ownership` | controlled/uncontrolled contract |
| `props_events` | one-line props + events summary |
| `catalog_page` | catalog page title demonstrating the family |
| `platforms` | `desktop` / `web` / `headless` (widgets are pure `El` builders) |
| `owning_tests` | test suites that own the row |

Page row: `id` (the `PageId` variant name), `title`, `category`,
`description`, `access_badges` — all generated from `PageId`.

## Generation: what is generated, what is curated

Generated (cannot drift by construction):

- All `pages` rows, from `PageId::ALL` in
  `crates/zelo/src/catalog/page.rs`.
- The JSON document itself, from
  `zelo::catalog::manifest::component_manifest_json()`
  (`crates/zelo/src/catalog/manifest.rs`), with stable key order.

Curated (drift-tested, see below):

- The `COMPONENTS` family table: constructor lists, semantic roles,
  a11y states/actions, ownership, props/events, owning tests. Roles
  were measured from the trees the canonical `*_auto` forms emit.

## Drift tests (the evidence)

`crates/zelo/tests/manifest_drift.rs` pins the manifest to the code:

1. **Byte pin** — the checked-in `docs/component-manifest.json` must
   equal fresh generator output exactly.
2. **Coverage** — every catalog page title and every one of the 78
   prelude widget constructors (plus the `VirtualList` type) appears
   in the manifest; every family points at a real catalog page.
3. **Role emission** — each family's canonical form is mounted into
   a real arena and its primary semantic role(s) asserted against
   the manifest row.
4. **State emission** — representative checked/expanded/numeric
   states are asserted on the mounted nodes.
5. **Validation** — malformed documents are rejected with the
   `ManifestError` variants that map to `ZELO-009`.

Unit tests inside `manifest.rs` additionally pin family/constructor
uniqueness (36 families, 79 constructor names) and page coverage.

## Harness / runtime side

The manifest describes the static surface. The live runtime
counterpart is the harness semantic dump: the free function
`zelo_harness::dump_semantic_json(&arena)` (it is **not** an `Agent`
method — reach it from an agent via `agent.arena()`, or with the
facade's re-export `zelo::harness::dump_semantic_json(agent.arena())`
when the `harness` feature is on). It states what a mounted app
actually emits right now; `zelo inspect a11y` prints that summary
from the CLI (Phase 10). Agents verify with the pair: manifest for
the contract, semantic dump for the instance.

## Agent build-off

Acceptance for Phase 10 includes a fresh agent building a small app
from README/GUIDE/manifest/rustdoc with zero source reads. The
prompt and checklist live in `docs/1.0-READINESS.md`; the run
**PASSED** (fresh agent, zero source reads, app compiled and its
headless journey passed) — evidence and the doc gaps it found (and
this close-out fixed) are recorded in `docs/BUILD-OFF.md`.
