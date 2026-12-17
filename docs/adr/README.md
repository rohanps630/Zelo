# Architecture decision records

Short records for the decisions that shape the framework. Long
evidence lives in the linked phase docs; these records state the
decision, its status, and where the proof is. New decisions append
a numbered file here; existing records are amended by superseding
record, never silently rewritten.

## Existing accepted design docs (indexed here)

| Decision | Record | Status |
|---|---|---|
| Typography, fractional-DPR text policy, script/IME posture | [`../TYPOGRAPHY.md`](../TYPOGRAPHY.md) (+ [`../TYPOGRAPHY_CHECKLIST.md`](../TYPOGRAPHY_CHECKLIST.md)) | Accepted (Phase 5) |
| Scale & performance: keep full rebuild, quadratic root cause fixed, budgets | [`../PERFORMANCE.md`](../PERFORMANCE.md) | Accepted (Phase 6) |
| GPU scope: accelerate gradients/shadows/large repaints; CPU owns text/paths/decode; no auto-switching; one-rebuild device-loss policy | [`../GPU.md`](../GPU.md) | Accepted (Phase 8) |
| Application lifecycle & task ownership (`TaskSlot`/tokens, tagged wakeups, terminal shutdown) | [`../APP_LIFECYCLE.md`](../APP_LIFECYCLE.md) | Accepted (Phase 7) |
| Accessibility contract: roles/states/actions, semantic JSON, AT posture | [`../ACCESSIBILITY.md`](../ACCESSIBILITY.md) | Accepted (Phase 4); human AT sessions still NOT VERIFIED |
| Web semantic mirror: hidden DOM tree synced from AccessKit, canvas stays the renderer | [`../ACCESSIBILITY.md`](../ACCESSIBILITY.md) §web mirror + [`../WEB_CHECKLIST.md`](../WEB_CHECKLIST.md) | Accepted (Phases 3–4); browser steps 10/11/16 PASS scripted 2026-12-17 |
| Component contracts: controlled state, canonical forms, per-family rows | [`../COMPONENT_CONTRACTS.md`](../COMPONENT_CONTRACTS.md) | Accepted (Phase 7) |
| Platform support levels & menu-bar decision | [`../PLATFORMS.md`](../PLATFORMS.md) | Accepted (Phase 9) |

Rejected directions (no auto CPU/GPU switching, no DOM renderer, no
hooks/hidden reactive store, no renderer rewrite) are recorded in
`prompts/ZELO_VISION.md` §20 and stay rejected without new evidence.

## Short records in this directory

| # | Decision | Status |
|---|---|---|
| [0001](0001-cpu-first.md) | CPU-first rendering; GPU is opt-in acceleration | Accepted |
| [0002](0002-keyed-identity.md) | Identity by key, never by label; positional fallback for unkeyed | Accepted |
| [0003](0003-paint-ir.md) | Backend-independent `PaintIR`; paint-only pixel snapping | Accepted |
| [0004](0004-loc-ratchet.md) | 550-line per-file ratchet; extract before growing | Accepted |
| [0005](0005-catalog-home.md) | Catalog stays feature-gated inside the facade for 1.0 | Accepted (Phase 10) |
| [0006](0006-explicit-ergonomics.md) | Explicit ergonomics: typed element messages, field binding, ambient theme, generated agent references | Accepted (Phase A ergonomics) |
| [0007](0007-packaging.md) | Minimal `.app` bundler in the CLI; signing/notarization stays the author's | Accepted (Phase B) |
| [0008](0008-text-direction.md) | Plumb taffy's direction as `El::text_direction` (mirrored rows, physical padding unchanged) | Accepted (Phase B) |
| [0009](0009-async-bridge.md) | `TaskSlot::spawn` over the tagged-delivery path (thread-per-spawn desktop, spawn_local wasm) | Accepted (Phase B) |
| [0010](0010-anchored-overlays.md) | Self-sizing anchored overlays resolved after layout, inside `LayoutFlush` | Accepted (Phase B) |
| [0011](0011-widget-form-unification.md) | One core per widget; `*_auto` public, baked mode kit-internal, styled leaves the prelude | Accepted (Phase B) |
