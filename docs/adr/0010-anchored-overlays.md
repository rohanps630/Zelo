# ADR 0010 — Self-sizing anchored overlays resolved after layout

**Status:** Accepted (Phase B, Task B8).

## Context

Popovers, tooltips and menus are caller-sized today: the caller passes an
anchor `Rect` (captured from a previous frame's layout via
`cx.bounds_of`) and an expected size, and `place_overlay` clamps with
that guess (`crates/zelo-kit/src/widgets/placement.rs`). Arbitrary
content cannot be measured in `view()`, so self-sizing overlays either
hard-code sizes or accept one frame of stale placement. Menus already
work around this with exact `menu_size` arithmetic for their known row
heights; free-form content has no equivalent.

The missing piece is placement *after* layout: the overlay's own laid-out
size is known only once Phase 2 has run, and the anchor's bounds are the
current frame's, not last frame's.

## Decision

Build anchored overlays, resolved inside `LayoutFlush`:

- An element declares `El::anchor(anchor_key, side)` (the node is
  positioned absolute). The anchor target is resolved by `NodeKey` at
  runtime — never by a caller-captured rect.
- After the layout pass, still in `LayoutFlush` (never during
  `PaintReadOnly`), the runtime measures each anchored overlay's laid-out
  size, computes its clamped position with the same rules as
  `place_overlay` (below by default, flip when there is no room, clamp
  inside the viewport; `Above`/`Right`/`Left` mirror), writes the
  position into the node's absolute insets, and — only if a position
  actually changed — re-runs layout. At most two recomputes per frame,
  and only on frames where a clamped position moved; a settled overlay
  costs one arena scan, no extra pass.
- Caller-sized forms (`popover`, `popover_in_viewport`, `tooltip`, …)
  are unchanged and keep working.

Cost against `docs/PERFORMANCE.md`: the extra work exists only on frames
where an anchored overlay's clamped position changes (open, resize,
anchor move, content resize) — the same frames that already repaint the
overlay. Steady-state frames with a settled overlay pay one
`extras.anchor` scan of the arena during layout, which the layout pass
already amortizes; `perf_budgets` remains the guard and stays green.

Rejected alternative: positioning by paint offset after layout (no
second pass). It keeps hit-testing and invariant bounds on the
*provisional* layout rect, so the a11y tree, hit tests and invariant
checker would disagree about where the overlay is; the inset rewrite
keeps one source of truth (`node.bounds`).
