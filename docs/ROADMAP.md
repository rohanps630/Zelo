# Zelo Roadmap

> Agents: update checkboxes when an exit gate is verified green.

## Phase 0 — Foundation & CI Gates
- [x] 8-crate workspace + strict `Cargo.toml` lints (`unsafe_code`, `unwrap_used`, `expect_used`, `panic` denied)
- [x] Cross-OS GitHub Actions CI + Agent-First docs (`AGENTS.md`, `docs/REPO_MAP.json`)
- [x] Local exit gate verified (`cargo fmt`, `cargo clippy`, `cargo test`)

## Phase 1 — Base Foundation & Headless Pipeline (In Progress)
- [x] Modular `zelo-core`: generational `Arena`, 3-bit `DirtyFlags`, phase-locked `FramePhase`, deferred `EntityStore` + scoped subscriptions, incremental `FlexLayout`, `MotionRegistry` springs, `hit_test` + focus traversal, WCAG color contrast
- [x] `zelo-paint`: bump-allocated `PaintArena`/`PaintList`, `RoundedRect` + `TextRun`, paint-only pixel snapping, `emit_arena` dirty-rect diffing
- [x] `zelo-cpu`: dirty-rect clipped rounded-rect + fallback 5x7 bitmap `TextRun` rasterizer
- [x] `zelo-kit`: chained pure-Rust `El` builder (`col`, `row`, `button`, `text`, `.p()`, `.gap()`, `.bg()`, `.fg()`, `.radius()`, `.border()`) mounting into `Arena`
- [x] `zelo-harness`: WCAG `LowContrast` + geometry invariants, `render_arena()`, 1x/1.5x/2x DPR end-to-end PNG test
- [ ] Upgrade layout/text backends to `taffy` v0.16 + `parley` + `skrifa`->`zeno` LRU glyph atlas + `accesskit` v0.25

## Phase 2 — Native Window, Input & Live Accessibility
- [ ] Implement `winit` + `softbuffer` + `accesskit_winit` + `arboard` + `rfd` in `zelo-platform`
- [ ] Pointer capture/hover/drag, keyboard `Action` keymaps, live-resize cache bypass
- [ ] Exit gate: <100 ms cold start, 0.0% idle CPU, <30 MB idle RAM, VoiceOver/NVDA live focus

## Phase 3 — Virtualization & Rich Text Editing
- [ ] 100k-row virtualized list/table/tree with recycled `NodeId` slots and anchor pinning
- [ ] `Parley`-backed single/multiline text editor with IME preedit rect and streaming block shaping
- [ ] Exit gate: 100k scroll <0.5 ms/frame CPU; 150 tok/s streaming flat frame time

## Phase 4 — `zelo-kit` Widgets, Theming & `zelo-cli`
- [ ] Overlay/portal stacking with focus traps + 30–40 core widgets + standalone `zelo-icons`
- [ ] `zelo new`, `zelo dev`, `zelo check` CLI commands
- [ ] Exit gate: full widget gallery passes 100% `zelo-harness` invariants in light/dark at 1x/1.5x/2x DPR

## Phase 5 — Production Hardening & Release
- [ ] Automated perf regression suite, layout/editor fuzzing, opt-in native macOS/Win32 window adapters, `crates.io` publish
