# GPU scope decision (Phase 8 ADR)

> Status: accepted for Phase 8. The backend is chosen **once at startup**
> (`zelo::run` CPU vs `zelo::run_gpu` GPU); there is no automatic
> CPU/GPU switching, no per-widget selection, and no duplicate feature
> set built for parity (vision §6.4). This ADR records what the GPU
> backend is *for*, from measurement — not from assumption.

## Machine and method

- Host: Apple M4 (10-core GPU, Metal 4), macOS 26.7.3 (25G342);
  `wgpu` adapter name reported by the bench: `Apple M4`.
- Command: `cargo run --release -p zelo --features gpu,catalog,harness --example gpu_bench`
  (rustc 1.100 pinned, release profile, DPR 1.0 for every row below).
  Table re-measured 2026-12-17 on this host with the same method,
  after the epoch-counter texture-cache LRU landed (see attribution
  probe below); the Phase 8 numbers it replaces are quoted there.
  Run three times; the table is the median across runs of each run's
  p50/p95. Steady scenarios: 31 timed `Agent::frame` calls after 3
  warm-ups (15 for the 10k-text and large-window scenes, 21 for
  images); the drive step (tick flip + rebuild, pointer move, scroll
  event) is untimed. Cold scenarios time construction plus the first
  frame (9 runs; 5 for text-2000).
- Both backends drive the same public `Runtime` + harness `Agent`
  path. The GPU numbers are the **headless** `GpuRenderer`: offscreen
  target plus a CPU-mirror readback every frame. The windowed
  direct-present path (`run_gpu`) skips readback and staging, so these
  GPU frame times are an upper bound for the windowed path, never a
  claim about it.
- Architectural asymmetry that dominates the results: the CPU backend
  repaints only dirty rectangles; the GPU backend renders the whole
  frame every frame and issues one draw (plus bind-group selection)
  per paint command. Scenes below are labelled by which regime they
  measure.

## Measured table (ms, median of 3 bench runs)

| Scenario | CPU p50 | CPU p95 | GPU p50 | GPU p95 | Result |
|---|---:|---:|---:|---:|---|
| cold-catalog-button (1280×800, construction + frame) | 3.366 | 4.552 | 17.853 | 20.455 | CPU (~5×; per-construction device/shader startup) |
| cold-text-2000 (1920×1080, first frame) | 14.689 | 16.251 | 216.852 | 234.958 | CPU (~15×; per-run mask rasterize + texture upload) |
| hover-catalog-button (incremental) | 0.013 | 0.014 | 1.465 | 2.715 | CPU (dirty rect vs full frame + readback) |
| scroll-virtual-list-100k (viewport repaint) | 0.213 | 0.216 | 1.831 | 1.922 | CPU (~9×) |
| steady-text-2000 (tick repaint) | 0.188 | 0.222 | 4.984 | 5.175 | CPU (~27×) |
| steady-text-10000 (tick repaint) | 1.209 | 1.283 | 39.446 | 41.493 | CPU (~33×; see cache note) |
| steady-gradients-1000 (full repaint) | 15.287 | 15.372 | 2.062 | 3.361 | **GPU (~7.4×)** |
| steady-shadows-1000 (full repaint) | 22.209 | 22.420 | 3.956 | 4.061 | **GPU (~5.6×)** |
| steady-images-500 (tick repaint) | 0.064 | 0.067 | 1.972 | 2.074 | CPU (incremental; sampling parity is pinned by `audit_gpu`) |
| large-window-2560×1440 (tick repaint, 2000 rects) | 8.225 | 8.328 | 4.265 | 4.375 | **GPU (~1.9×)** |

All GPU steady numbers above are still inside a 60 fps frame budget
except text-10000, whose cost is structural (below), not a budget
assertion: this ADR makes no latency budget for the GPU backend.

### Attribution probe (landed as epoch-counter LRU)

Replacing the texture-cache `touch` move-to-front scan with an O(1)
push-only probe (reverted immediately) moved steady-text-10000 GPU
p50 from ~79 ms to ~38 ms and steady-text-2000 from ~6.5 ms to
~4.8 ms. So roughly half the 10k-text cost was the cache's O(n)
recency maintenance per lookup; the rest is per-command draws,
uniform packing/upload (1280 bytes reserved per draw), and the
full-frame headless readback. The probe prediction held when the
real epoch-counter LRU landed: the 2026-12-17 re-measure above shows
steady-text-10000 GPU p50 78.825 → 39.446 ms and steady-text-2000
6.496 → 4.984 ms, with the scope decision unchanged (the text path
stays far behind the CPU's dirty-rect paint either way). One honest
counter-signal in the same re-measure: the cold rows worsened vs the
Phase 8 table on this host/method (cold-text-2000 GPU p50 121.045 →
216.852 ms; cold-catalog-button 14.357 → 17.853 ms). The cause is
not attributed here — candidates include the min-epoch eviction
scan under cold churn and machine state — and it changes no scope
decision (CPU won both cold rows before and after). Revisit if cold
first-frame latency ever becomes a budget.

## First-frame, memory, and cache evidence

- **Lazy allocation:** a direct-present renderer allocates a 1×1
  (4-byte) mirror and keeps it unallocated across resizes until a
  fallback/readback frame actually needs it (`gpu_bench` diagnostic:
  `direct_present_mirror_bytes_before_use=4`; pinned by
  `direct_present_renderer_allocates_no_mirror_until_needed`).
  Headless mode's mirror is the full frame by design.
- **Texture cache:** one byte-budgeted LRU shared by mask and image
  textures, budget 64 MiB (`cache.rs`); eviction is least-recently-used
  and drops the evicted texture's bind group in the same path. The
  recency update is O(1) per lookup (epoch counter; the min-epoch
  victim scan runs only on eviction — probe above).
- **Uniforms:** pooled CPU packing buffer and pooled GPU uniform
  buffer, grown on demand to the largest frame seen (10,000 draws ×
  1280-byte stride ≈ 12.8 MiB for the text-10000 scene, derived from
  the stride constant); shaded bind groups are created once per draw
  index and rebuilt only when the buffer is recreated.
- **Shaders:** one compiled shader module per device, shared by every
  target format's pipeline pair (pinned by
  `shader_module_is_created_once_for_all_formats`); pipelines are
  built lazily per format.
- **Cold cost** is dominated, for GPU, by per-construction device and
  pipeline setup (cold-catalog ~14 ms median construction+frame,
  p95 of the first-ever construction in a process is higher) and, for
  text, by CPU mask rasterisation plus per-mask upload. A windowed
  `run_gpu` app pays device creation once at startup; the bench's
  per-run construction is the honest cold-start number for a fresh
  renderer, not for a long-lived window.

## Scope decision

Accelerated subset (GPU shaded path, measured win on full repaints):
SDF rounded rects/borders, linear gradients, analytic box shadows,
texture sampling for images, and the GPU-side present blit
(compositing). This is where pixels are shaded per fragment and the
CPU's analytic rasteriser pays per pixel.

CPU-owned subset (in both backends, by design): text shaping and
glyph-mask rasterisation, path/icon mask rasterisation, and image
decode/storage. Text therefore does not get faster by choosing the
GPU backend today: masks are CPU-rasterized and uploaded either way,
and steady text-heavy frames additionally pay the GPU's full-frame
render, per-command draw issue, and (headless) readback, while the
CPU repaints only the dirty rectangles. Text-heavy incremental UIs
are a CPU-backend workload; gradient/shadow/large-window
full-repaint workloads are the GPU backend's measured niche.

Obligations that follow:

- **Pixel parity, not performance parity.** The GPU backend must
  match the CPU reference pixels within the documented block-mean
  tolerance (page/DPR/theme matrix in the Phase 8 parity suite);
  it is not required to match CPU frame times on CPU-owned subsets.
- **No automatic switching.** A text-heavy app does not get rescued
  by the framework picking per-frame; the developer chooses at
  startup (`run` vs `run_gpu`) with this table as the guide.
- **CPU stays first-class** (vision §6.1): no CPU feature is removed
  or degraded to justify the GPU path.

Revisit this decision when any of these land: an O(1) texture-cache
recency update, batched/instanced GPU draws, dirty-region GPU
rendering, a native glyph-atlas path replacing CPU masks, or
windowed direct-present measurements (no readback) on large
windows. Each changes the text/incremental rows above; the bench
command is the regression check.

## Reference app

The reference app (`crates/zelo/examples/reference/`) was **not**
GPU-timed as a binary: its scripted journeys are CPU-headless and
its windowed entry is `zelo::run`. The catalog pages and composite
scenes above exercise the same widget and paint paths its screens
compose (forms, 100k-row virtual list, overlays, gradients via the
theme), so the subset decision applies to it unchanged. A direct
`--gpu` timing path for the reference binary remains future work.

## Parity matrix (Phase 8b)

`catalog_page_dpr_theme_parity_matrix` (`crates/zelo/tests/audit_gpu.rs`,
mod `parity`) renders **all 32 catalog pages × light/dark × DPR
1.0/1.5/2.0** (192 combinations, 900×680 logical, Apple M4/Metal,
release) on both backends and compares GPU offscreen readback with
the CPU reference. It runs in CI on macOS under
`ZELO_REQUIRE_GPU_TESTS=1` (the pre-existing "GPU integration
regressions" step) and skips cleanly only when no adapter exists and
the env var is unset. The existing `gpu_cpu_parity` tests keep their
per-pixel tolerances unchanged.

Documented tolerances for this matrix (the acceptance contract):

- Worst **full** 32×32 block mean-luminance difference ≤ 6/255.
  Observed worst across the 192 combinations: **5** (toggle-and-switch
  at 1.5 DPR, both themes); a planted pipeline-swap fault produced
  worst blocks of 12–143 and failed the matrix.
- Strongly-differing pixels (any channel delta > 40) ≤ 0.1% at
  integer DPRs and ≤ 1% at 1.5 DPR. Observed maxima: 0.05% at
  1.0/2.0; 0.58% at 1.5, where nearest-sampled masks at fractional
  offsets legitimately move glyph-edge pixels while block means stay
  ≤5.
- Partial blocks at the surface's right/bottom edge are excluded
  from the block worst (they still count toward the strong-diff
  bound): at the clipped stage corner on the surface edge the two
  rasterisers' edge coverage diverges by a few pixels — worst
  observed combination 444 differing pixels of 2.45M, all in the
  last rows — which a half-area edge block would amplify past any
  sane tolerance. This exclusion is the one deliberate blind spot:
  a regression confined to the outermost <32 px strip could evade
  the block metric while remaining visible in the PNGs written on
  any other failure. Both PNGs are written to
  `CARGO_TARGET_TMPDIR/gpu-parity` on mismatch.

## Present ordering: Suboptimal (V6-13, fixed)

`configure` may invalidate an acquired swapchain texture, so a
suboptimal frame must be presented **before** the surface is
reconfigured. `PresentPlanner` (`present_policy.rs`) records the debt
when a suboptimal frame is acquired; the presenter presents that
frame untouched and calls `configure` at the top of the next
acquisition. Explicit configures (resize, size-mismatch) pay the
debt via `note_configured`, so it is never paid twice. Policy tests
cover every acquisition outcome — normal, Suboptimal (ordering log
asserts present-then-configure), Outdated/Lost (reconfigure+retry,
no frame to lose), Timeout/Occluded (skip), Validation and the
test-only OutOfMemory input (fatal). wgpu 29 has no OutOfMemory
acquisition variant; OOM surfaces via validation/device-lost paths,
which classify fatal/loss respectively.

## Device/surface loss recovery (V6-14)

One policy (`LossRecovery`) is shared by renderer and presenter:
first loss → one rebuild attempt; a successful GPU frame re-arms it;
a second loss with no intervening success, or a failed rebuild,
latches the fallback permanently. No path retries in a loop.

| Mode | On loss | Post-loss state the app sees |
|---|---|---|
| Headless renderer | Rebuild adapter/device once, retry the same frame | Transparent on success (pixels unchanged); on rebuild failure one `Err` reaches the frame transaction (`last_error`), then frames render on the CPU fallback (`is_gpu() == false`, `loss_fallback_latched() == true`) |
| Direct-present renderer | Drop dead device + caches, flag shared cell, render this frame on CPU | Correct CPU pixels this frame; mirror reflects the CPU frame |
| Presenter (shared or standalone) | Rebuild surface/device once at the retained window/extent during `present` | Staging path presents this frame's CPU bytes on the rebuilt device; direct path skips the stale-device texture for one frame (previous frame stays up), renderer re-adopts via the shared generation bump next frame and direct rendering resumes |
| Second loss / failed rebuild | Presenter: clear `PresentFailed` error (platform fatal path). Renderer: latched CPU fallback | No blank-window loop; either a working CPU frame or one clear error |

Resources are recreated lazily: textures/bind groups of a dead device
are dropped with it and re-uploaded/rebuilt on demand after
re-adoption; the CPU mirror/fallback allocates only when a CPU frame
actually renders. Zero-size surfaces clamp to 1×1 (presenter resize
and renderer resize both), and a minimized/occluded surface skips
frames via the existing Timeout/Occluded policy.

**Verification status: real device loss is NOT VERIFIED.** Metal
offers no safe in-process way to force device loss, and wgpu exposes
no test kill switch, so no test kills a real device. What is tested:
the policy state machine (one rebuild → latch; re-arm on success),
sink-injected renderer rebuild + retry with pixel checks, forced
rebuild failure with CPU-latch pixel checks, direct-mode flag +
generation re-adoption with a simulated presenter rebuild, and
zero-size clamp/recovery. The windowed presenter rebuild against a
genuinely lost device (and the platform runner's reaction to its
error) remain unverified until a human or CI host can force loss
(e.g. GPU reset via external tooling) — recorded here rather than
claimed.

## Software-adapter CI evaluation (B4)

Evaluated for Linux/Windows CI, where runners have no GPU:

- **lavapipe** (Mesa CPU Vulkan, `mesa-vulkan-drivers` on Ubuntu):
  installable without new workspace dependencies, and wgpu's Vulkan
  backend would discover it as the only adapter. Cost is runtime:
  software rasterisation of the full 192-combination matrix would
  take minutes-class time at llvmpipe speeds versus ~6 s on Metal
  for the same release run, with floating-point/tolerance risk on a
  different rasteriser. Surface presentation stays untestable
  headless; only offscreen parity/readback would run.
- **WARP** (Windows software adapter): available on Windows runners
  as a Basic Render Driver, but selecting it deterministically needs
  adapter-selection plumbing this phase does not add (no new
  backend/dependency is sanctioned), and its behaviour is likewise
  unverified here.

Decision: **not added to PR CI.** The macOS Metal step is the
adapter gate; Linux/Windows skip GPU tests cleanly (documented in
LIMITATIONS). Suggested cheap weekly/manual smoke job: Ubuntu +
`mesa-vulkan-drivers`, run only
`ZELO_REQUIRE_GPU_TESTS=1 cargo test -p zelo-gpu gpu_cpu_parity`
(the small crate suite, not the page matrix) to catch gross
software-path breakage. Revisit if that job exists and stays green.
