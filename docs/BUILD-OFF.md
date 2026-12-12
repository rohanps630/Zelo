# Zero-source agent build-off — PASS (2026-12-12)

Phase 10 acceptance included a fresh agent building a small app
from README/GUIDE/manifest/rustdoc with **zero source reads**. It
ran after the Phase 10 gate and **passed**; this record is the
in-repo evidence pointer (full evidence:
`prompts/plan/P10-BUILD-OFF.md` in the programme checkout).

## Run

- Fresh agent, Apple M4 macOS host, 2026-12-12.
- Scratch app outside the repo, path dependency on
  `crates/zelo` with `features = ["harness"]`, own target dir.
- Run: `cargo run` in the scratch app → `PASS`.
- Zero source reads: no `.rs`, `Cargo.toml`, or `Cargo.lock` in
  the Zelo repo was opened. Documents used: README,
  `docs/AGENT_APP_GUIDE.md`, `docs/MANIFEST.md`,
  `docs/component-manifest.json`, `docs/ERRORS.md`,
  `docs/COMPONENT_CONTRACTS.md`, `docs/PLATFORMS.md`, generated
  `zelo` rustdoc, and compiler errors.

## App scope covered

Pure validators; settings form with keyed `TextEdit` routing
(`cx.focused_key()`); checkbox; combobox selection; keyed 200-row
`VirtualList` selection with mounted bound (10 mounted); dialog
Tab trap + Escape + focus return; confirm path; toast; and
`check_invariants()` empty at every stage. No source/API bug was
found. Native Windows/Linux behaviour was **not** exercised —
those cells stay NOT VERIFIED in `docs/1.0-READINESS.md`.

## Gaps found and closed (docs-only close-out)

1. `MANIFEST.md` implied `dump_semantic_json` was an `Agent`
   method → now names `zelo_harness::dump_semantic_json(&arena)`
   (free function; `zelo inspect a11y` is the CLI view).
2. `zelo::harness`/`Agent` rustdoc lives in the `zelo-harness`
   crate → guide now says `cargo doc -p zelo-harness` (or
   `--workspace`) and where the Agent page lives.
3. `Agent::new` needs a frame pump before `check_invariants()`
   is meaningful → guide's step 0 is now `agent.frame()` /
   `wait_until_quiescent` / `settle`.
4. `click_label` ambiguity (label row vs control) → guide now
   prescribes key-based routing, `click_label_nth`, or role-aware
   targeting; ambiguous label-clicking is not promised.
5. Combobox arrows need focus inside the panel (roving stop),
   not on the trigger → contract clarified in the guide.
6. Dialog focus return unnamed → guide now names the recipe:
   locate the trigger `NodeId` via `cx.arena`, then
   `cx.focus_node(Some(id))`.
7. VirtualList composition was prose-only → guide now shows the
   minimal shape (`visible_range()` rows keyed by data id,
   `scroll_offset(lead)` inside a clipped viewport,
   `total_height()` extent, scroll API).
8. Skeleton wording (`default-features=false` + dev-dependency
   vs single `features=["harness"]` dep) → guide now presents
   both as valid with the binary-vs-dev-dependency trade-off.

The exact prompt and scoring checklist are in
`docs/1.0-READINESS.md` §Build-off.
