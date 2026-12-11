# ADR 0001 — CPU-first rendering

**Status:** Accepted (vision §6; measured scope in [`../GPU.md`](../GPU.md), Phase 8).

## Context

A retained-tree UI framework needs a renderer that works everywhere
the app does: headless CI, windowless utilities, machines without a
usable GPU driver. A GPU-only design excludes those and couples the
whole test story to driver availability.

## Decision

The CPU rasterizer (`zelo-cpu`) is the reference backend and a
first-class product surface, not a fallback. The `wgpu` backend
(`zelo-gpu`, facade feature `gpu`) is opt-in acceleration chosen
once at startup (`run_gpu` probes once, then commits). There is no
automatic CPU/GPU switching, backend migration, or per-widget
backend choice — permanently rejected (vision §6.4).

## Consequences

- Headless verification, goldens, and CI never need a GPU.
- GPU scope is narrowed by measurement (Phase 8): gradients,
  shadows, and large full repaints accelerate; text shaping/masks,
  path masks, and image decode stay CPU-owned.
- Parity is proven against the CPU reference (192 page×theme×DPR
  combos); a real forced device loss remains NOT VERIFIED.
