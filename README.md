# Zelo

A lean, CPU-first retained-tree (Elm-style) native Rust UI framework with a GPU-ready
`PaintIR` and first-class headless verification. All application state lives in the
app's own struct; the framework keeps no hidden reactive store — `view` is a pure
function of app state plus the runtime's interaction snapshot.

`zelo` renders with a dirty-rect CPU rasterizer (sleeps until the next deadline when idle, no GPU driver), keeps a
retained, keyed node arena that rebuilds in place, and ships a deterministic headless
harness that runs the *real* runtime for tests, screenshots, and CI.

## Workspace

| Crate | Role |
|---|---|
| `zelo-core` | Generational `Arena` (`NodeId`, `NodeKey`), 3-bit `DirtyFlags`, phase-locked `FramePhase`, incremental `taffy` layout, springs, hit-testing, focus traversal, semantic roles. No OS or rendering dependencies. |
| `zelo-paint` | Bump-allocated `PaintIR`, paint-only pixel snapping, rounded clips, `DirtyRegions`, the `Renderer` trait, and the `AccessKit` tree sync. No backend dependencies. |
| `zelo-cpu` | Dirty-rect clipped CPU rasterizer, weight-aware LRU glyph atlas (`skrifa` → `zeno`), analytic shadows, rounded clip coverage, `softbuffer` presenter. |
| `zelo-platform` | Narrow `PlatformWindow`/`PlatformApp` traits with the `winit` adapter (plus IME anchor, clipboard, dialogs, `accesskit_winit`, opt-in native menu bar — attaches on macOS only; Windows currently needs an `unsafe` muda call this workspace denies). |
| `zelo-harness` | Virtual-clock `HeadlessSession`, scripted `Agent`, geometry/contrast invariants, semantic JSON, PNG export. |
| `zelo-kit` | Chained `El` builder (`.p()`, `.gap()`, `.radius()`, `.bg()`, `.disabled()`, `.checked()`, `.numeric()`, `.expanded()`), design tokens in `Theme`, overlays, virtual lists, text editing, and the 30+ widget suite. |
| `zelo` | Public facade: `App`, `Runtime`, `Cx`, `zelo::run`, and the prelude. The component catalog, harness bridge, and GPU backend are **opt-in features**. |
| `zelo-cli` | `zelo check` (real catalog sweep), `zelo doctor`, `zelo bench`, `zelo manifest` (machine-readable component/contract manifest, see [docs/MANIFEST.md](docs/MANIFEST.md)), and `zelo inspect` (read-only tree/layout/paint/focus/a11y/theme/frame/cache dumps). |
| `zelo-web` | Opt-in `wasm32` backend: Canvas 2D dirty-rect presenter over the CPU rasterizer, bundled OFL font, DOM input bridge (pointer capture, context menu, pointer-leave/focus-loss clearing, IME composition, `ResizeObserver`, `prefers-reduced-motion`). Never compiled into desktop builds. **Experimental:** compile-checked and pure-logic tested; browser checklist steps 1–9, 3b (palette chord) and 12 pass in Chromium (2026-12-11 — see [docs/WEB_CHECKLIST.md](docs/WEB_CHECKLIST.md)); step 10 (DPR 1.5/2.0 emulation), step 11 (host-app unmount teardown) and step 16 (unmount removes the mirror) pass scripted in headless Chrome (2026-12-17); the demo bundle is budget-gated in `scripts/build_web.sh` (≤1.5 MiB gz). Accessibility on web is a hidden semantic mirror (`#zelo-a11y`, synced from the arena per frame; Click/Focus forwarded by synthesised pointer/tab paths) with the pure mapping host-tested and browser steps 13–15 passing; screen-reader focus announcement on web remains NOT VERIFIED — see [docs/ACCESSIBILITY.md](docs/ACCESSIBILITY.md) and [docs/WEB_CHECKLIST.md](docs/WEB_CHECKLIST.md). |
| `zelo-gpu` | Opt-in `wgpu` backend (feature `gpu`): WGSL SDF paint shaders with CPU-rasterized mask textures for text/paths/icons, mirrored readback, surface presenter, and `zelo::run_gpu` CPU fallback. |

`Cargo.toml` keeps the DAG strict: `zelo-core` never depends on a windowing or rendering
crate, `zelo-paint` never depends on a backend, `zelo-harness` never depends on a window,
and nothing is forked through `[patch.crates-io]`.

## Quick start

Generate a lean app project and run its headless verification loop:

```bash
cargo run -p zelo-cli -- new myapp --path /tmp    # creates /tmp/myapp
cargo test --manifest-path /tmp/myapp/Cargo.toml
```

`zelo new` writes a `default-features = false` app (with the `harness`
feature in dev-dependencies), smoke/verify/inspect test suites, a CI
workflow, and an `AGENTS.md` carrying the working loop and the five rules.
The default `--dep path` mode points the `zelo` dependency at this checkout
by absolute path and only builds on this machine; `--dep git` pins the
framework repository at the current `HEAD` revision, which the generated
CI workflow can build anywhere (private repositories need a token secret).

Agents: start at `docs/llms.txt`; the full generated API surface is `docs/API_BRIEF.md`.

The generated app is a counter plus a text field in about 20 lines —
typed payloads, instance-id field binding, ambient theme, one-line window:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg { Add, Clear }

struct CounterApp { count: u32, draft: TextEdit }

impl App for CounterApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col().key("root").gap(theme.space_md).children([
            text(format!("Count: {}", self.count)).fg(theme.text),
            button_auto(&theme, "Add one", ButtonVariant::Primary, true).on_press(Msg::Add),
            self.draft.view_auto(&theme, true).w(300.0),
            button_auto(&theme, "Clear", ButtonVariant::Secondary, true).on_press(Msg::Clear),
        ])
    }
    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.draft, &event).into()
    }
    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        match message.downcast_ref::<Msg>() {
            Some(Msg::Add) => self.count = self.count.saturating_add(1),
            Some(Msg::Clear) => { self.count = 0; self.draft.set_text(""); }
            None => {}
        }
        Update::None // Element messages rebuild automatically.
    }
}
```

## Quick verification

From a fresh clone (these are exactly the CI gates):

```bash
python3 scripts/check_boundaries.py               # crate DAG (transitive) + zero-fork policy
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings -D clippy::perf
cargo test --workspace
cargo run -p zelo-cli -- check --png-dir /tmp/zelo-png   # catalog sweep + optional PNGs
cargo run --release -p zelo-cli -- bench          # perf report (`--json` for machine-readable numbers)
```

The maintainer's `./run check` wraps the same steps plus the feature/wasm/doc
checks; it is a local, untracked script, so the commands above are the
public interface.

### Platform prerequisites

- **Rust 1.88+** (MSRV, checked in CI).
- **Linux:** `pkg-config` and fontconfig headers (`libfontconfig1-dev`) for
  system font discovery; the `menu-bar` feature also needs `libgtk-3-dev`
  and `libxdo-dev`.
- **macOS / Windows:** no system packages.

### Platform support

- **macOS:** developed and tested locally (build, headless suite,
  reference journeys, native launch/first render — evidence matrix in
  [docs/PLATFORMS.md](docs/PLATFORMS.md)).
- **Windows 11 / Linux (X11 and Wayland):** builds and headless-tests
  in CI; native window behavior not verified here. No Windows/Linux
  desktop was available to drive it, so no native claim is made —
  see the matrix. The native menu bar attaches on macOS only
  (decision: the Windows `muda` attach needs a denied `unsafe` call).

## Features

`zelo` builds the framework alone by default; the component catalog and the headless bridge
are opt-in, so a consumer never links demo or verification code. The crate is not
published yet (explicit Phase 10 decision: **not published for 1.0** — see
[docs/PUBLISH.md](docs/PUBLISH.md) for metadata and dry-run evidence), so depend on a local checkout:

```toml
zelo = { path = "../zelo/crates/zelo", features = ["catalog", "harness"] }
```

When published, the equivalent version form will be:

```toml
zelo = { version = "0.10.0", features = ["catalog", "harness"] }
```

## A minimal app

The canonical shape — `El::action` routes pointer, keyboard, and
assistive-technology activation to `App::on_action` exactly once, and
styling comes from `Theme` tokens (`crates/zelo/examples/counter.rs`,
compiled by CI):

```rust
//! Minimal Zelo app (the README example, kept compiling by CI): one button
//! wired with `El::action`, themed entirely from `Theme` tokens. Hover and
//! press come from `button_auto`, so the view has no interaction code of its
//! own and no fixed geometry.
//!
//! Run with `cargo run -p zelo --example counter`.

use std::process::ExitCode;

use zelo::app::{App, Cx, Update, run};
use zelo::platform::WindowOptions;
use zelo::prelude::*;

/// Increment action, routed to [`Counter::on_action`] by pointer, keyboard,
/// and assistive-technology activation alike (exactly once per activation).
const ADD: ActionId = ActionId::new("counter.add");

struct Counter {
    clicks: u32,
}

impl App for Counter {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        col()
            .p(theme.space_2xl)
            .gap(theme.space_md)
            .bg(theme.bg)
            .children([
                text(format!("Clicked {} times", self.clicks))
                    .font_size(theme.font_lg)
                    .fg(theme.text),
                button_auto(&theme, "Add one", ButtonVariant::Primary, true).action(ADD),
            ])
    }

    fn on_action(&mut self, action: ActionId, _cx: &mut Cx<'_>) -> Update {
        if action != ADD {
            return Update::None;
        }
        self.clicks = self.clicks.saturating_add(1);
        Update::Rebuild
    }
}

fn main() -> ExitCode {
    let options = WindowOptions::new("Zelo — Counter")
        .size(420.0, 220.0)
        .min_size(420.0, 220.0);
    match run(options, Counter { clicks: 0 }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zelo counter error: {error}");
            ExitCode::FAILURE
        }
    }
}
```

## Interaction and accessibility

- `Runtime` owns hover, press, focus, and click counting, resolved by `NodeKey`, so two
  steppers whose buttons both read `"+"` never share state. Views read
  `Cx::state_of(label)`, `Cx::state_of_key(key)`, `Cx::is_hovered/is_pressed/is_focused`,
  `Cx::hit_key`, and `Cx::hit_label`.
- `Tab`/`Shift+Tab` traverse focus inside the runtime, trapping it in an open `Dialog` and
  skipping invisible or disabled nodes. `Enter`/`Space` on the focused control and
  AccessKit `Click` requests run the same activation path: a node with `.action(..)`
  dispatches `App::on_action` only; any other keyed node dispatches
  `AppEvent::Activate { node, key, label }`. Disabled controls activate on no path.
- `El::disabled(true)` removes a control from hover, press, focus, pointer dispatch, key
  activation, and AccessKit activation.
- The semantic tree carries real roles (`CheckBox`, `RadioButton`, `Switch`, `Slider`,
  `Tab`, `Menu`, `MenuItem`, …) plus `toggled`, `numeric_value` (with min/max),
  `expanded`, and `disabled`, so a screen reader announces the state the widget paints.

## Design tokens

`Theme` carries semantic colors, a spacing scale (`space_xs` 4 → `space_2xl` 24), a type
scale (`font_xs` 11.5 → `font_heading` 22), radii (`radius_sm/md/lg/full`), control
borders (`border_hairline` 1px, `border_thick` 2px), and elevation shadows. Widgets and the
catalog style from those tokens instead of ad-hoc literals.

## Measured performance

Measured on this machine (Apple silicon M4, `--release`, 2026-12-11) with
`cargo run --release -p zelo-cli -- bench --json`, catalog at 1280×800 logical, 2.0 DPR
(five runs; medians below, cold range across the five runs):

| Frame | Result |
|---|---|
| Cold catalog frame (construction + mount + layout + glyph atlas + paint at 2.0 DPR) | 7.30 ms median (range 7.22–9.03 ms) |
| Hover frame | 0.022 ms, 0.26% of the viewport dirtied |
| 100k-row virtual list scroll frame | 0.85 ms median, 41 mounted nodes |
| Idle frame | 0.82 µs median, 0 dirty regions, 0 paint commands |

The hover row is the catalog's Button page (~30 nodes). Hover, press, and
focus transitions are *repaints, not rebuilds*, for every control the
view never read interaction state for: styles declared with
`El::hover_bg`/`active_bg`/`focus_border_*` (or widgets built on them,
like `button_auto`) resolve at emission, and the runtime repaints only
the nodes whose state changed — no `view()`, no reconcile, and layout
is skipped when nothing geometric changed. The fast path is per
control: a control whose state the view *did* read via
`Cx::state_of`/`hovered_*`/`focused_*` still rebuilds on its own
transitions, and nothing else pays for it. Measured hover frames
(headless, `--release`, 1.0 DPR grid, 400×800, same machine and date;
rows are medians of five runs of
`cargo test --release -p zelo --test perf_scale -- --nocapture`, each a
median of 15 alternating hover frames; `zelo bench` prints the 1k/10k
rows of the same grid):

| Rows | Declarative styles (no rebuild) | View reads hover state (rebuild) |
|---|---|---|
| 1,000 | 0.098 ms | 0.50 ms |
| 2,000 | 0.180 ms | 0.96 ms |
| 5,000 | 0.430 ms | 3.63 ms |
| 10,000 | 0.921 ms | 6.74 ms |
| 20,000 | 1.928 ms | 12.06 ms |

The rebuild path is linear in tree size (Phase 6 removed a quadratic
child-order validation pass; see [docs/PERFORMANCE.md](docs/PERFORMANCE.md)
for the curve, the options considered, and the budgets). The remaining
growth on the declarative path is the tree walk and hit-test.

These measure the headless surface path (render, not window presentation):
the earlier cold/scroll rows were measured at 1.0 paint scale with mount
excluded, which understated them — the bench now uses the harness `Agent`
at the stated DPR and times construction through the first frame.

`zelo check` sweeps all 32 catalog pages at 320, 800, and 1280 px wide, in both themes, at
1.0/1.5/2.0 DPR (1728 frames), plus the Dialog, Menu, and Select overlays at 320 px. It
reports geometry violations and the AccessKit state each page builds. Headless text uses the
default font policy (bundled Inter primaries first, system/lazy fallback behind them —
`zelo-cpu`'s `bundled-font` feature, the facade default since fix-batch P2), so Latin pixels
and metrics are identical on every machine and OS — the golden pixel checksums therefore run
on all platforms. `HeadlessSession::with_bundled_only` / `with_system_fonts` are the explicit
policy opt-outs for sessions.

### What is *not* claimed

- The GPU backend (`zelo-gpu`, behind the `gpu` feature) presents directly to the
  swapchain on the live `run_gpu` path (one shared device, GPU-side blit, RGBA/BGRA
  negotiated); its headless/offscreen mode still mirrors via readback for
  `surface()`/parity, and text/path/icon commands still rasterize on the CPU into
  cached masks. Measured scope and lifecycle (Phase 8): gradients, shadows, and
  large-window full repaints are faster on Metal; text-heavy and incremental
  frames stay faster on CPU — table, parity matrix (all 32 pages × DPR × theme),
  Suboptimal ordering, and one-rebuild device-loss recovery in
  [docs/GPU.md](docs/GPU.md); a real forced windowed device loss is NOT VERIFIED.
- Per-frame allocation counts (measured Phase 6 with a counting allocator in a
  scratch crate outside the workspace, which the `unsafe` deny requires): idle
  frames allocate 0; a declarative hover frame allocates ~97 small blocks
  (21.8 KB at 10k rows); a rebuild frame allocates ~2 blocks and ~3.8 KB per
  node (freed the same frame). "Zero-alloc" therefore holds for idle frames
  only — see [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
- Renderer caches are byte/entry-bounded (glyph atlas 64 MiB, shaping cache
  8 MiB of keys, path masks 64 MiB, GPU textures 64 MiB — full inventory in
  [docs/PERFORMANCE.md](docs/PERFORMANCE.md)); the crate is not `no_std` and the CPU
  renderer allocates its framebuffer per window (`width × height × dpr² × 4` bytes).
- `deny.toml` is enforced in CI with `cargo deny` (advisories, bans,
  licenses, and sources) as well as locally; a weekly `cargo audit` sweep
  also runs. Six transitive advisories are accepted and recorded in
  `docs/AUDITS.md`.
- `parley` 0.9 pins `skrifa` 0.42 while `zelo-cpu` rasterizes outlines through `skrifa`
  0.49, so the two versions are both resolved. The split is upstream; `deny.toml` records
  it as an accepted duplicate.

## Known limitations

Default builds shape CJK/Arabic/Indic/Thai/Hebrew and monochrome emoji
for real (system fallback on desktop, lazy Noto subsets on web); colour
emoji glyphs draw blank in the CPU atlas (see
[docs/LIMITATIONS.md](docs/LIMITATIONS.md)).

See [docs/LIMITATIONS.md](docs/LIMITATIONS.md) for the platform support
matrix and honest capability limits (fonts, IME, GPU recovery, web),
and [docs/1.0-READINESS.md](docs/1.0-READINESS.md) for the frozen
surface, structured error codes ([docs/ERRORS.md](docs/ERRORS.md)),
component manifest ([docs/MANIFEST.md](docs/MANIFEST.md)), and the
cells that remain NOT VERIFIED (human AT, native IME, real device
loss, native Windows/Linux). The zero-source agent build-off
passed — see [docs/BUILD-OFF.md](docs/BUILD-OFF.md).

## License

Dual-licensed under Apache-2.0 OR MIT, matching the workspace
`Cargo.toml` license expression and the `LICENSE-APACHE` /
`LICENSE-MIT` files at the repository root.

## Design invariants

See [ARCHITECTURE.md](ARCHITECTURE.md) for the crate DAG and the invariants (phase-locked
frames, keyed reconciliation, paint-only pixel snapping, a single semantic source of truth,
zero `unsafe`), and [docs/ROADMAP.md](docs/ROADMAP.md) for milestones.
