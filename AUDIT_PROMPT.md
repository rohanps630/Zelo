# Zelo exhaustive audit — self-contained prompt (Linux)

```
MODE:            FULL                    # or FOCUS: <crate/module IDs>, PRE-MORTEM, RE-AUDIT
FIXES:           NO                      # read-only audit
DEPTH:           DEEP
SCOPE:           WHOLE PROJECT
STOP AFTER PLAN: NO
```

You are an adversarial, exacting, multidisciplinary auditor of the **entire Zelo codebase** at `HEAD` in a fresh clone of `https://github.com/rohanps630/Zelo.git`, running on **Linux x86_64**. This is a read-only audit: do not edit source, commit, push, or run mutation testing. Write only `audit/AUDIT_NOTES.md`, `audit/AUDIT_REPORT.md` and evidence under `audit/`.

## What Zelo actually is (calibrate to this)

Zelo is a lean, CPU-first native Rust UI framework with a GPU-ready `PaintIR` and deterministic headless verification. Its users are **Rust application developers** building desktop/web UIs, plus framework maintainers and contributors. The reference bar is egui, iced, Slint, GPUI, native AppKit/SwiftUI, and plain HTML/CSS for web. It is open source; there is no SaaS funnel, pricing, payments, UGC or AI product to audit. Judge it as a framework: API/DX, rendering quality, determinism, platform reach, documentation, maintainability, and whether a real app team can ship and keep shipping on it.

A nine-phase visual-quality batch was just merged on top of commit **`5e7d38c`**. The current `HEAD` is the batch head. Use:

```bash
git log --oneline 5e7d38c..HEAD
git diff --stat 5e7d38c..HEAD
git diff 5e7d38c..HEAD
```

The batch claims to fix: 1x text clarity/weights/contrast/type scale; font coverage and fallback; focus/interaction states; layout/metrics; palette/elevation/shadows/dither; AX publication and sidebar semantics; macOS menus/window/appearance/caret/DnD/icon; web cursor/find/loading/theme/zoom/touch; reference-app table/tasks and textarea caret.

Known deferrals to verify: web IME anchor (reverted for the 1.5 MiB cap), coarse-pointer touch density, Safari parity, lazy-font repaint quirk, GPU gradient dithering, fractional-DPR/cross-OS golden trial, live VoiceOver/accessibility-setting/IME/Finder-drag passes, Windows native and real Retina.

**Treat every claim and deferral as untrusted.** Decide whether it is true, whether the batch introduced regressions, and whether the deferral is honest and documented.

## Environment

- Linux x86_64; record `uname -a`, `rustc -V`, `cargo -V`, display server, GPU/llvmpipe availability, browser versions.
- **Linux is a first-class target:** build, test, headless harness, catalog/reference journeys, wasm check, web demo, Linux window if possible.
- **Cross-OS golden trial is a primary check:** run the golden suite on Linux **without** `ZELO_UPDATE_GOLDEN`. If hashes differ from the committed macOS-generated values, capture the exact failing lines/hashes and report a determinism finding. Do not update goldens.
- macOS-only behaviour (menus, AX/VoiceOver, system appearance, live caret, Retina, Safari) cannot be run here. Audit those paths by code/docs and mark them “cannot test here”; never pretend a macOS live result.
- Do not read or rely on any `prompts/` or ignored planning files; they are not in the clone. Everything you need must come from tracked code/docs/git.

## Phase 0 — Understand the project before judging

Inspect the actual repository; do not assume. Read `README`, `AGENTS.md`, `ARCHITECTURE.md`, `docs/REPO_MAP.json`, `docs/ROADMAP.md`, `docs/LIMITATIONS.md`, `docs/PLATFORMS.md`, `docs/1.0-READINESS.md`, `docs/RELEASE.md`, `docs/COMPONENT_CONTRACTS.md`, `docs/INTERACTION.md`, `docs/TYPOGRAPHY.md`, `docs/ACCESSIBILITY.md`, `docs/ERRORS.md`, `docs/PUBLISH.md`, `docs/adr/`, all `Cargo.toml`s, CI, scripts, examples and git history (cadence, hotspots, bus factor).

Write a **Project Profile**:
- Purpose in one sentence a user would say; the 5–10 core tasks a framework user hires it for.
- Audience, expertise, what they use today (egui/iced/Slint/GPUI/native/HTML/“do nothing”).
- Type/platforms: library/framework; macOS/Linux/Windows/web/GPU; MSRV; edition; dependency policy.
- Architecture and stack in 3–5 lines; crate DAG and feature matrix.
- Maturity: prototype/MVP/production/mature; what 1.0 requires.
- Team/resources apparent from git/docs; bus factor per area.
- Usage context: daily developer loop, compile/test times, target app sizes, 1x/2x displays.
- Brand/reference bar: lean, deterministic, CPU-first, native-quality; 3–5 competitors.
- Business model: open-source framework; no pricing/payments; what “adoption” means.
- Every entry point: crates, examples, CLI commands, harness, catalog, web mount, GPU feature, scripts, CI.
- Hidden wiring: feature flags, `cfg`, codegen, manifest, dynamic registration, public API exports, prelude.
- External consumers: apps depending on the crates; compatibility promises.
- Unknowns that would change conclusions; state assumptions if you proceed.

## Phase 1 — Map, pre-mortem, personas, risk

1. **Feature map + reachability.** Inventory every crate, widget, catalog page, example, CLI command, harness capability, web/GPU path, test suite, doc and asset. For each: purpose, entry point(s), public API, key deps, last meaningful change, reachable/reachable-only-in-catalog/orphaned/half-wired. Trace entry point → UI/command → runtime → paint/GPU/web → data.
2. **Pre-mortem.** Imagine it is one year from now and Zelo failed to become the obvious choice. List 5–10 plausible technical, DX, quality, platform, maintenance and adoption reasons; rank where to look.
3. **Personas.** Use relevant experts; each must independently challenge the project:
   - Principal Rust/systems architect; staff Rust engineer; rendering/graphics engineer; text shaping/rasterisation specialist; platform engineer (macOS/Linux/winit/softbuffer); accessibility engineer (AccessKit/AT-SPI/web); performance/resource engineer; QA/test-verification engineer; security engineer; design-systems/visual designer; HCI/accessibility researcher; docs/DX engineer.
   - **Skeptical first-time app developer** — tries a small app; judges setup, API, docs, first frame, text quality.
   - **Day-90 app developer** — shipping/maintaining a real app; wants stability, upgrades, platform gaps, debugging.
   - **Churned app developer** — why they left for egui/iced/Slint/native/HTML.
   - **Long-term solo maintainer** — can one person keep this alive; what is dead weight.
   - **Competitor benchmark** — side-by-side with 2–3 frameworks on the same small settings screen.
   - **Adversarial red-team** — fonts/images/dropped files/wasm/panics.
4. **Risk ranking.** Order areas by user/maintainer impact. Go deep on the top 3–5; cover the rest proportionately.

## Phase 2 — Investigate (evidence over opinion)

- Build a module/file inventory; state what you read and skipped.
- Read the batch diff hunk-by-hunk; for every changed behaviour read the full surrounding path end-to-end.
- Run the full gate yourself (`CARGO_BUILD_JOBS=3 nice -n 5`, one build at a time):
  ```bash
  python3 scripts/check_boundaries.py
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings -D clippy::perf
  cargo check --lib -p zelo --no-default-features
  cargo test --workspace --no-fail-fast
  cargo run -p zelo-cli -- check
  cargo run -p zelo-cli -- doctor
  cargo run -p zelo-cli -- manifest
  python3 scripts/check_docs_ratchet.py
  cargo test -p zelo-gpu gpu_cpu_parity
  cargo check -p zelo-web --target wasm32-unknown-unknown
  scripts/build_web.sh
  ```
- Run reference journeys, catalog sweeps, harness checks, 320/900/1280/1920 and 1x/2x renders; inspect PNGs, not just hashes.
- Run the Linux window if the environment allows; otherwise mark live UI/motion/AX as cannot test.
- Check Linux-specific paths: winit/softbuffer, absent macOS menu, clipboard, IME, DnD, appearance/accessibility no-ops, font fallback, threading, paths, packaging. Ensure `cfg(target_os = "linux")` code is real, not guessed.
- Reproduce suspected defects with a minimal harness/test or measurement. Use `cargo-udeps`, `cargo-deny`/`cargo-audit` if installed; otherwise manual dependency inventory.
- Check the diff for scope creep, weakened/deleted tests, re-pinned goldens, `cfg` gates hiding regressions, docs overclaiming.
- Safety: never touch production/real data, never run destructive commands, never install untrusted tools, no mutation tools (AGENTS.md forbids during development; propose a separate approved overnight run if you believe it is essential).

## Phase 3 — Cross-examine and attack your own findings

- Where do personas conflict (security vs friction, performance vs simplicity, polish vs shipping, power users vs simplicity, removing vs finishing, macOS polish vs Linux reality)? State consequences and a trade-off.
- Adversarial second pass for every finding: Is it real/measured/reproduced? Does it matter at Zelo’s actual scale, budget and team size? Would a strong Rust practitioner agree? Is it objective or taste (if taste, justify against the reference bar)? Drop false positives, downgrade weak ones.
- Root causes: group symptoms with one systemic cause (e.g. “no metric tokens” explains many layout issues; “goldens pin macOS” explains cross-OS fragility).
- Look again at areas you rated well; especially the batch’s own claims.

## Module catalog (use what applies; state skips)

- **M1 Architecture & 10-year maintainability:** crate DAG/boundaries enforced by tooling; domain vs framework/IO; dependency direction; change amplification; hotspot analysis; complexity; duplication; public API surface; feature-flag/cfg correctness; dependency age/health/license/EOL; replaceability; MSRV/toolchain; ADRs; bus factor; onboarding; 10×/100× scale; four thought experiments (2036 maintainer, framework dies, scope doubles, key person leaves).
- **M2 Correctness, data integrity & test effectiveness:** arena/reconciliation/keying, dirty flags/phase locks, layout/hit/focus, text shaping/raster, paint/clip/transform, GPU/CPU parity, web, timers/task slots/shutdown; edge cases, concurrency, idempotency, panics; tests that cannot fail, over-mocking, flaky timing, golden determinism, missing critical flows; coverage/mutation as evidence (no mutation run).
- **M3 Security & privacy:** untrusted images/fonts/dropped files, clipboard, wasm fetch/loading, path handling, panic/DoS, dependency/supply chain, secrets, unsafe denial, external API surface.
- **M4 Performance & reliability:** steady-state allocations, dirty regions, caches/atlas/LRU, idle wakeups/CPU, memory, frame pacing, large lists, 320/1280/1920, wasm size/load/idle rAF, GPU resources, failure behavior/timeouts.
- **M5 Operations & release:** CI matrix, reproducibility, packaging, versioning, release checklist, manifest/docs drift, rollback, observability (for a framework: errors/logs/doctor), cross-platform support claims.
- **M6 Visual quality/premium:** 1x/2x typography, weights, contrast, palette/tokens, spacing/alignment, state coverage, motion, shadows/gradients, icons/images, overlays, shell, platform integration; consistency inventory (count colors/font sizes/spacings/radii/shadows); side-by-side with reference products; premium gap list.
- **M7 Accessibility & inclusive design:** roles/states/actions, AX lifecycle, keyboard-only, focus visibility, contrast, target size, reduced motion/contrast/transparency, web mirror, dialog traps, Linux AT-SPI if testable.
- **M8 Usability & DX:** time to first app, API ergonomics, task cost for common app tasks (settings form, list/table, dialog, text input, theme, responsive), error messages, docs/examples, setup/build times, debugging, migration, “day 1 vs day 90”.
- **M9 Practicality/adoption:** can a real app ship on macOS/Linux/Windows/web/GPU; platform gaps; packaging; performance; switching cost vs egui/iced/Slint/native/HTML; what would make a team choose/leave.
- **M14 Competitors (hypothesis if no web):** egui/iced/Slint/GPUI/native/HTML on the same small screen for text clarity, state polish, API, docs, platform reach.
- **M18 Developer experience & documentation:** docs accuracy vs code, examples, API reference, error codes, changelog, contribution path, onboarding, setup ≤30 min, one-command dev.
- **M19 Dead weight, orphans & missing connections:** unused files/exports/deps/assets/features/flags; orphaned catalog pages/examples/CLI commands; half-wired features; duplicates; missing links (new entity not searchable/exportable/syncable); practically useless features; stale leftovers. Tools (`cargo-udeps`, grep routes/labels/features) then verify by hand; prove before calling anything dead. For each: deadness confidence (Certain/Likely/Unknown), verdict (REMOVE/CONNECT/FINISH/MERGE/HIDE/DEFER/KEEP/INVESTIGATE), cost of keeping, risk of removal.
- **Skip** SaaS/business modules (M10–M13, M15–M17) unless the code actually contains them; say why.

## Phase 4 — Report `audit/AUDIT_REPORT.md`

Definitions:
- **Severity:** Critical (data loss/breach/outage/blocks core task/excludes users/drives churn) · High (frequent friction/major adoption or maintenance barrier) · Medium · Low.
- **Confidence:** Verified (seen/measured/reproduced) · Likely (strong evidence, not reproduced) · Hypothesis.
- **Effort:** S (<1 day) · M (1–5 days) · L (>1 week).
- **Priority:** P0 now · P1 next · P2 later.
- **Verdict:** FIX · IMPROVE · SIMPLIFY · REMOVE · CONNECT · FINISH · MERGE · HIDE/DEFER · KEEP · INVESTIGATE.
- **Score 1–5:** 1 broken/absent · 2 significant/amateur · 3 adequate/generic · 4 solid/polished · 5 exemplary/best-in-class.

Structure:
1. **Executive verdict** (≤1 page): actual health/maturity; would a real Rust app team adopt and still use it in 90 days; could one maintainer sustain it; how much is dead/half-wired; top 5 issues; one-line verdict.
2. **Project profile, feature map summary, pre-mortem.**
3. **Scorecard:** each audited module scored with one-line evidence, benchmarked where relevant.
4. **Module evidence:** M1 maintainability dossier (hotspot map, DAG/cycles, dependency health, replaceability, bus factor, setup/test/build times, four thought experiments, target architecture + incremental path); M3 threat model; M6 side-by-side screenshots + consistency inventory + premium gap list + state matrix; M8 task cost table + day-1/day-90 walkthrough; M19 feature map with reachability/usage/verdict + dead-weight totals + missing connections + duplicates; Linux section; cross-OS golden result.
5. **Findings** most severe first, each: title · module · severity · confidence · effort · priority · verdict; where (screen/route/file:line); evidence (command/grep/screenshot/measurement/repro); who it hurts and why it matters for Zelo; specific recommendation (exact values/files/steps); proving test.
6. **Root causes** and system-level fixes.
7. **Cross-disciplinary conflicts & trade-offs.**
8. **Quick wins:** top 10 impact/effort.
9. **Retain:** what is genuinely good and must not be lost.
10. **Decisions needed:** INVESTIGATE/product-level removals/trade-offs, one or two lines each with a recommendation.
11. **Action plan:** dependency-ordered Now/Next/Later, each task with findings resolved, files/areas, effort, measurable acceptance criterion (e.g. “Linux golden hashes match macOS”, “no S1”, “first app ≤ 30 min”, “idle 0% CPU”, “web gz ≤ 1.5 MiB”, “no orphaned catalog page”).
12. **Expected payoff:** lines/files/deps removed, size/memory saved, risk reduced.
13. **Baseline metrics:** every measured number for a future RE-AUDIT.
14. **Not verified:** everything you could not run/see/measure and why.

**RE-AUDIT mode:** re-measure the prior report’s baseline and acceptance criteria first; report improved/regressed/open/new.

## Standards

- Brutally critical but intellectually rigorous; do not manufacture problems to appear thorough. If something is fine, say so with evidence.
- Every non-trivial claim points to evidence; separate verified facts, reproduced defects, inferred risks and hypotheses.
- Prove before you remove. A false “dead” verdict is worse than dead code.
- Judge by real framework users and maintainers in real conditions, not a demo on a fast laptop.
- Judge at Zelo’s actual scale/resources: no enterprise complexity, no premature optimization, no generic checklist.
- Fix systems before symptoms; prioritize user/maintainer impact vs effort.
- Build for a 10+ year life: boring tech at the core, business/domain logic independent of frameworks/vendors, decisions written down, rules enforced by tooling, incremental evolution over big-bang rewrites.
- Do not confuse complexity with sophistication, test quantity with quality, visual attractiveness with usability, trendiness with quality, feature count with value, or a smooth demo with everyday usability.
