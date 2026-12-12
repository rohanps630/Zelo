# ADR 0003 — Backend-independent paint IR, paint-only snapping

**Status:** Accepted (crate DAG in `AGENTS.md`; `ARCHITECTURE.md`).

## Context

The framework targets multiple presenters (CPU rasterizer, `wgpu`,
web Canvas 2D) over one retained tree. If widgets emitted
backend-specific draw calls, every widget would need one
implementation per backend, and headless verification would depend
on a real surface.

## Decision

`view()` plans an `El` tree; the runtime reconciles it into the
arena, lays out in logical `f32`, then emits a backend-independent
`PaintIR` (`PaintCommand`s into a bump-allocated `PaintArena`) in
the strictly read-only paint phase. Backends consume the same IR.
Pixel snapping happens only at paint time (`zelo-paint`):
layout stays logical, edges snap to physical pixels during
emission, per-backend `Renderer` trait implementations present.

## Consequences

- One widget implementation serves CPU, GPU, web, and the headless
  harness; parity tests compare backends over the identical IR.
- Steady-state paint is zero-allocation (bump arena); frames are
  phase-locked (mutations only in InputMutation/LayoutFlush).
- New paint features land in the IR + each backend deliberately,
  never as per-widget backend branches.
