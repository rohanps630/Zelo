# Platform support matrix

What was actually built, tested, and driven on each desktop OS — and
what was not. This replaces any loose "Windows/Linux supported" claim:
a cell says exactly how far the evidence goes.

**Cell meanings**

- **PASS** — actually run, with host/date/command named. Anything less
  than a real run is not a PASS.
- **BUILD/CI CONFIG** — configured in `.github/workflows/ci.yml` (or
  built locally) but **not observed**: no successful remote run has
  been watched and/or no machine of that OS was available. "CI
  configured" is not "tested". (Remote runs began being observed in
  Dec 2026 — see the build table: Linux cells upgraded to PASS,
  Windows recorded as observed-failing.)
- **NOT VERIFIED** — the named host/seam was not available to drive it;
  the reason is stated. A headless test of the pure mapping is called
  out separately and never upgrades a native cell.
- **NOT SUPPORTED** — a deliberate decision, with the reason.

**Evidence date/host for every PASS below:** Apple M4 Mac mini, macOS
26.7.3 (25G342), 2026-12-11, rustc 1.100 (pinned) and `cargo +1.88`,
scratch target outside the checkout. There is no Windows or Linux
desktop on this host. Exception: the Linux **PASS** cells below are
remote-CI observations (ubuntu-latest Gates runs green 2026-12-15
and 2026-12-17, PRs #18/#19), and the Windows cells record the
observed 2026-12-17 failure — neither was driven on this host.

## Build and headless verification

| OS | Build/check | Headless workspace suite | Reference `--headless` journeys |
|---|---|---|---|
| macOS | **PASS** — `cargo test/check` on this Mac, 2026-12-11 (1.100 + 1.88) | **PASS** — `cargo test --workspace --no-fail-fast`: **662 passed / 0 failed / 3 ignored** on both 1.100 and 1.88, 2026-12-11 | **PASS** — `cargo run --release -q -p zelo --example reference -- --headless all`: 5 journeys ok, 17 PNGs written, 2 viewed (Settings 1280 dark: filled form + Summary + saved toast; Records 320 dark: sorted selection + focus ring + toast) |
| Windows 11 | **BUILD/CI CONFIG (observed FAILING)** — `windows-latest` Gates job ran remotely 2026-12-17 and failed at the Test step; no Windows host here | **BUILD/CI CONFIG (observed FAILING)** — same run: `focus_topic_names_the_focused_node` failed on a test-only path-separator assert (`tests/inspect.rs` vs backslash `file!()` paths); fix on the verification branch, green rerun pending | **BUILD/CI CONFIG** — Phase 9 headless-journey step is in the same job (did not get a clean remote pass yet) |
| Linux X11 | **PASS** (build/headless/journeys only, remote-observed) — `ubuntu-latest` Gates job green 2026-12-15 and 2026-12-17; no Linux host here, native cells below unchanged | **PASS** (remote-observed) — same green runs; the job is display-server agnostic (claims nothing about X11 vs Wayland natively) | **PASS** (remote-observed) — Phase 9 `--headless all` step inside the same green job |
| Linux Wayland | **PASS** (build/headless/journeys only, remote-observed) — same Ubuntu job as X11 (one job serves both rows; CI cannot tell them apart) | **PASS** (remote-observed) — same job | **PASS** (remote-observed) — same step |

## Native window behaviour

| OS | Launch / first render | Resize | DPR 1.25 / 1.5 / 2.0 | Monitor change | Focus loss | Close veto | Shutdown |
|---|---|---|---|---|---|---|---|
| macOS | **PASS** — release `reference` binary launched on this Mac 2026-12-11, stayed running, screenshot viewed: frontmost "Reference" window rendering the Settings screen at its initial state. (Process then ended by harness SIGTERM, not an OS close.) | **PASS** scripted-native 2026-12-17 (dev Mac): AX set-size 1100×792 → 700×500 on the reference window, layout reflowed single-column, no blank frame (region screenshots); a corner *drag* was not driven (same winit `Resized` path); headless mapping **PASS** (`geometry` + `platform_events` tests) | **NOT VERIFIED** natively (no hot DPI change driven); headless **PASS** — logical size preserved and scale replaced at 1.25/1.5/2.0 in `zelo-platform` geometry tests and `platform_events` runtime pins; harness/`zelo check` sweeps cover 1.0/1.5/2.0 rendering | **NOT VERIFIED** — single-display session, no hot-plug driven; headless scale-chain test **PASS** (1.0→1.25→1.5→2.0→…→1.0 with no stale scale, no size drift) | Headless **PASS** (`lifecycle`: press/hover cleared, release does not activate); native **NOT VERIFIED** | Headless **PASS** (`lifecycle` + `platform_events`: veto applies to one request, never latches); native OS-close **PASS** scripted 2026-12-17 (AX close-button click exits 0 on an untouched window, 2 runs); native veto on a dirty form **NOT VERIFIED** (post-typing close clicks twice left the app running until SIGTERM — veto vs missed click unattributed) | Headless **PASS** (`platform_events` dispatch + Phase 7 terminal-shutdown tests); native exit **PASS** scripted 2026-12-17 (clean exit 0 via the OS close button) |
| Windows 11 | **NOT VERIFIED** — no Windows host in this programme | **NOT VERIFIED** — no host (headless mapping tests run on macOS only as evidence) | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host |
| Linux X11 | **NOT VERIFIED** — no Linux host in this programme | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host |
| Linux Wayland | **NOT VERIFIED** — no Linux host in this programme | **NOT VERIFIED** — no Linux host | **NOT VERIFIED** — no Linux host | **NOT VERIFIED** — no Linux host | **NOT VERIFIED** — no Linux host | **NOT VERIFIED** — no Linux host | **NOT VERIFIED** — no Linux host |

## Platform services and input

| OS | Clipboard | File dialog | Menu bar | IME / AltGr / dead keys | Touch |
|---|---|---|---|---|---|
| macOS | Pure seams **PASS** (primary-modifier, init-retry cooldown, cache cap unit tests); native round-trip **PASS** for edit-menu copy/paste/cut through a focused field (fix-batch Phase 7 live session, 2026-12-12) | Headless seam **PASS** (no session → `DialogUnavailable` instead of blocking); native dialog **NOT VERIFIED** (synchronous dialog never driven) | Default App/Edit/Window menu on every window (custom `menu_bar` spec replaces it): live-verified menu items, accelerators, Edit-menu click, Cmd+W/M/Q (Phase 7, 2026-12-12) | Pure decision table **PASS** (`should_commit_text`: Option/AltGr commit, Cmd/Ctrl chords and composing suppress); native dead-key composition **PASS** scripted 2026-12-17 (Option+E → `é` exactly once in the reference Name field via synthetic key events, case preserved; row M1); rows M2–M6 (CJK composition, RTL click) still NOT VERIFIED (see `TYPOGRAPHY_CHECKLIST.md`) | Pure tracker **PASS** (first-touch ownership); native **NOT VERIFIED** — no touchscreen on this Mac |
| Windows 11 | **NOT VERIFIED** — no host (unit seams are platform-neutral code, unobserved there) | **NOT VERIFIED** — no host | **NOT SUPPORTED** — decision: `muda`'s Windows attach (`Menu::init_for_hwnd`) is an `unsafe` call this workspace denies outright; the menu is built but not attached until muda grows a safe surface API | **NOT VERIFIED** — no host; AltGr table is pure-logic only | **NOT VERIFIED** — no host |
| Linux X11 | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT SUPPORTED** — decision: built but not attached off macOS (`init_platform` is a no-op on Linux; the CI job installs GTK 3/libxdo only so the feature *builds*) | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host |
| Linux Wayland | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host | **NOT SUPPORTED** — same decision as X11 | **NOT VERIFIED** — no host | **NOT VERIFIED** — no host |

## Support levels (the exact claim)

- **macOS:** developed and tested locally — build, full headless
  suite, reference headless journeys, and native launch/first render
  are PASS above. Scripted native sessions (2026-12-17) also PASS:
  programmatic resize (AX set-size, not a corner drag), OS close on
  an untouched window with clean exit, and dead-key IME `é` (M1).
  Menu clicks and edit-clipboard round-trips PASS live since
  2026-12-12. Still NOT VERIFIED natively: corner-drag resize,
  monitor/DPI hot-change, focus loss, dirty-form close veto, file
  dialogs, IME rows M2–M6, touch.
- **Windows 11 / Linux (X11 and Wayland):** *builds and headless-tests
  in CI; native window behavior not verified here.* That is the whole
  claim. No Windows or Linux user should read this matrix as
  "supported" beyond build + headless suite.
- **Menu bar:** macOS-only by decision. Since fix-batch Phase 7 the
  default menu needs no feature opt-in (`menu-bar` is a compatibility
  no-op); a custom `WindowOptions::menu_bar` spec still replaces it.
  On Windows/Linux the spec is accepted and resolves actions purely,
  but no native menu is attached — Windows would need the denied
  `unsafe` muda call, and Linux attach is not implemented. Revisit
  only when muda offers a safe attach API on those platforms.
- **Suspend/resume:** no seam exists (`PlatformEvent` has no
  `Suspended`/`Resumed`; Phase 7 debt G8). Timers keep their deadlines
  across OS suspend; `FocusChanged(false)` is only a focus hint.

## Multi-monitor / DPI: intended behaviour

Moving a window between monitors (or any OS DPI change) must keep the
logical surface size and replace the scale factor outright — never
combine a stale physical size with the new scale. The winit adapter
implements this in `zelo-platform`'s pure `geometry` module:

- `Resized(physical)` → logical = physical / current scale (unchanged).
- `ScaleFactorChanged(new_scale)` → logical size **preserved** (the
  last one the backend sent), scale replaced. This matters because
  during that callback `inner_size()` is still the old physical size
  on Windows/X11/Wayland — winit applies the OS-suggested new size
  only after the handler returns — while on macOS it already reflects
  the new backing scale. The pre-Phase-9 mapping divided
  `inner_size()` by the new scale, transiently halving/doubling the
  logical surface on every platform except macOS; winit's immediately
  following `Resized` corrected the final state, but apps received
  the wrong intermediate size first. The tracked-logical mapping is
  pinned headlessly (geometry tests + `platform_events` runtime pins,
  fault-proven). Actual monitor hot-plug remains NOT VERIFIED on
  every OS until driven on a multi-monitor host.
- Sub-1.0 scale reports clamp to 1.0 at the runtime viewport (the
  renderer requires scale ≥ 1.0); the next honest scale replaces the
  clamp outright.

## What would upgrade a cell

- A remote CI run actually observed → BUILD/CI CONFIG cells on
  Windows/Linux become PASS for build/headless/journeys only.
  (Done for Linux 2026-12-17; Windows pending a green rerun after
  the separator-assert fix.)
- A manual session on a Windows 11 / Linux X11 / Linux Wayland
  desktop (launch, resize, DPI ladder, monitor move, close veto,
  clipboard, dialog, IME/AltGr, touch) recorded like the macOS smoke
  above → the corresponding native cells.
- A human IME session (macOS Japanese/Chinese, Windows IME/AltGr,
  Linux IBus) → the Phase 5 checklist rows, which stay NOT VERIFIED
  until then.
