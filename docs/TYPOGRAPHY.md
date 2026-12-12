# Typography — fractional-DPR decision and script coverage

> Phase 5a record (2026-12-11, Apple M4, rustc 1.100 pinned). This is
> the ADR for audit finding **V6-16**. The pinning tests are
> `crates/zelo-cpu/src/text/tests_dpr.rs` (placement) and
> `crates/zelo-cpu/src/text/tests_scripts.rs` (scripts);
> `docs/TYPOGRAPHY_CHECKLIST.md` carries the manual IME/script steps.

## Decision: integer glyph placement at fractional DPR, quarter-pixel at 1.0

**Which side won:** the existing behaviour stays. Glyph origins are
quantized to quarter pixels only at 1.0 DPR (`scale == 1.0`, within
0.01); at 1.5/2.0 (and any other fractional scale) glyphs are placed
at whole physical pixels. Text *measurement* (unwrapped advances
and line height) is scale-invariant — advances stay fractional in
the shaped layout at every scale — but line *breaking* was not
scale-invariant: exact-boundary text could wrap at a fractional
scale when its physical width landed a sub-pixel epsilon over the
scaled break width (the catalog "Full name" helper at 1.5x; see
the review addendum below). Line breaking at fractional scales
therefore carries **0.05 physical px of slack** (integer scales
unchanged; measure and paint share the builder). That slack fixes
the observed field collapse; the pre-existing flex-column stale
height it exposed is still an open core-layout finding (below).

This was a measurement, not a default. The two candidate policies
measured on the bundled Inter face (see below) are locally stable
across architectures, but the margin analysis plus the historical
cross-OS record say a quarter-phase flip on Linux/Windows toolchains
is a matter of when, and an exact-hash pixel golden cannot tell a
0.25 px phase flip from a real regression. The quality bought by
quarter phases at 1.5/2.0 is bounded and small (below), so the
determinism side wins until the goldens gain per-OS tolerance or a
CI trial on ubuntu/windows proves the phases stable there.

### Measurements (bundled Inter, `bundled-font` feature)

Probe: 5 strings (mixed case, digits, a long sentence, narrow/wide
letters, combining marks), 131 shaped glyphs per (size, scale),
sizes 11/14/16/22/37 px, scales 1.0/1.5/2.0 → 1,965 glyph positions
per architecture. Positions/advances printed to 1e-9 px.

- **Cross-architecture:** aarch64 vs x86_64 (both macOS, same pinned
  rustc; the x86_64 binary ran under Rosetta) — **0 differing glyph
  ids, positions, or advances out of 1,965** at every scale. Locally,
  quarter phases *are* reproducible.
- **Boundary margins:** the distance from each physical glyph
  position to the nearest quarter-rounding boundary decides whether
  a cross-compiler epsilon (≳1e-3 px) can flip a phase:

  | scale | glyphs within 0.01 px of a boundary | within 0.001 px |
  | ---: | ---: | ---: |
  | 1.0 | 36 / 655 (5.5%) | 12 / 655 (1.8%) |
  | 1.5 | 58 / 655 (8.9%) | 17 / 655 (2.6%) |
  | 2.0 | 28 / 655 (4.3%) | 11 / 655 (1.7%) |

  Margins are thin at *every* scale, including 1.0 — yet the 1.0
  goldens are stable on Linux/Windows CI today, which means the
  shaping arithmetic at scale 1.0 happens to land on identical
  values on those toolchains, while the T35c narrowing record
  (`crates/zelo-cpu/src/text.rs`, `shift.rs`) documents that at
  fractional scales the shaped advances *did* differ by tiny amounts
  across compilers on Linux/Windows and flipped quarter phases,
  breaking the cross-OS goldens. That cross-OS evidence is from the
  T35c change; it cannot be re-run from this macOS-only worktree
  (no Linux/Windows toolchain targets installed, no network route
  to add them), and the aarch64/x86_64 macOS result above does not
  contradict it — same-OS compilers share more than cross-OS ones.
- **Phase incidence:** 80–104 of each 131 glyphs carry a non-zero
  quarter phase in shaping at every scale, so quarter placement is
  not a rare refinement — enabling it would re-render most text
  pixels at 1.5/2.0 and change both fractional goldens.

### Quality trade-off, quantified

Placement error bounds (logical px):

| scale | integer placement | quarter placement |
| ---: | ---: | ---: |
| 1.0 | ≤ 0.500 | ≤ 0.125 (current) |
| 1.5 | ≤ 0.333 | ≤ 0.083 |
| 2.0 | ≤ 0.250 | ≤ 0.063 |

At fractional DPR the physical error is always ≤ 0.5 physical px —
sub-half-pixel on displays whose physical pixel is already ≤ 2/3 of
a logical px — while layout reserves the exact fractional advances.
The pinning test (`fractional_dpr_paints_integer_phases_only`)
asserts the atlas holds exactly one phase-0 mask per distinct glyph
at 1.5/2.0 (and more at 1.0), so flipping to quarter phases fails a
named test instead of silently changing goldens; enabling them
later means revisiting this ADR, running the ubuntu/windows CI
golden job as the trial, and regenerating the 1.5/2.0 goldens with
the named cause "fractional-DPR quarter phases".

## Review addendum: fractional-DPR line-break slack (2026-12-11)

Main-session review of this ADR found a visible defect it had
missed, falsifying the original "line breaks identical" sentence:
at **1.5 DPR only**, the catalog Overview "Full name" field
collapsed from 34 logical px to 17.9 px, clipping its placeholder.
The helper text "As it appears on invoices." (11.5 px) measures
143.69006 logical px wide — exactly its column — so at 1.5x its
physical shaped width lands a sub-pixel epsilon over the scaled
break width and wraps to two lines; the flex column then kept its
one-line height (74.85 logical px total), shrinking the field.
Pre-existing on the Phase 4 head, not caused by the 5b faces;
reproduced at viewport widths 320/800/1056/1280, clean at 1.0/2.0.

**Fix (this addendum):** `build_layout` adds **0.05 physical px**
of slack to the break width at fractional scales only
(`scale` non-integer), integer scales unchanged. Measure and paint
share the builder. Regression tests:
`fractional_dpr_exact_boundary_text_does_not_wrap` (zelo-cpu) and
`full_name_field_keeps_full_height_at_every_dpr` (catalog at
1.0/1.5/2.0; planted fault slack=0 reproduces 17.900002 exactly).
Golden cause "fractional-DPR sub-pixel line-break slack": only
`catalog-1.5x.txt` changed (`f17629e19c4e42fa` →
`df29eb9d783a92d8`); 1.0 (`377b34fa16065d94`), 2.0
(`05410b58d7101331`), and the 1.0 page grid are unchanged.

**Still open (core layout, not fixed here):** the stale
flex-column height that made the wrap visible — a nested flex
column whose text wraps at a boundary can still expose a stale
parent height at fractional DPR in layouts the slack cannot
cover. Recorded in `docs/LIMITATIONS.md`; the specific catalog
field is fixed by the slack. The integer-placement decision above
is unaffected (placement ≠ breaking).

## Script coverage (bundled vs system fonts)

Measured with the Phase 5a script tests (bundled configuration =
workspace tests, where the `bundled-font` feature is unified on;
a bare `-p zelo-cpu` build shapes through host system fallback and
is asserted separately):

| script | bundled Inter/Plex | host system fonts (native builds) |
| --- | --- | --- |
| Latin, Latin Extended, Greek, Cyrillic, punctuation, symbols Inter covers | real glyphs | real glyphs |
| CJK (Han) | no glyphs → `.notdef` box advances and paints; geometry/caret/hit correct | real glyphs via fallback |
| Arabic, Hebrew | no glyphs → `.notdef`; caret/selection/hit geometry bidi-correct (Phase 5a fixed RTL hit-side) | real glyphs via fallback |
| Devanagari, Thai, other Indic/SEA | no glyphs → `.notdef`; Thai/CJK line segmentation logs `ICU4X data error: No segmentation model` from parley-data fallbacks and still breaks lines | real glyphs via fallback |
| Emoji incl. ZWJ/flag sequences | single blank-ish cluster advance; paints the `.notdef` box in bundled builds | colour emoji (COLR/CBDT/sbix) shapes but rasterizes blank in the CPU atlas; monochrome fallback paints |

No CJK/emoji font is bundled, deliberately (asset size and the
1.5 MiB gz web budget). The ignored system-font test
(`system_font_scripts_shape_with_real_glyphs`, run with
`cargo test -p zelo-cpu --features bundled-font --lib system_font -- --ignored`)
exercises real glyphs on macOS for Thai (Ayuthaya), Devanagari
(DevanagariMT.ttc), Arabic (SFArabic), and Hebrew (ArialHB.ttc) and
passed on the Phase 5a host; it is ignored by default so hosts
without those exact fonts never fail vacuously.

Because the bundled path cannot render a non-Latin specimen
honestly (it would show `.notdef` boxes), the catalog Text page
gains no non-Latin row in this phase; the script tests above are
the specimen. A future bundled script face would revisit that.

## Real bold/italic faces (Phase 5b)

Bundled builds now register three Inter sans faces together
(`register_sans_font_datas` in `zelo-cpu`): the full Regular already
shipped, plus subset Bold and Italic faces, so parley resolves real
faces per weight/style and synthesis (`embolden`/skew) is only the
fallback for static or out-of-subset glyphs. The monospace generic
(Plex Mono) stays Regular-only; synthetic bold still applies there.

**Provenance and license.** Source faces are from the official
Inter 3.19 release zip
(`https://github.com/rsms/inter/releases/download/v3.19/Inter-3.19.zip`,
SHA-256 `150ab6230d1762a57bebf35dfc04d606ff91598a31d785f7f100356ecdcc0032`):
`Inter Desktop/Inter-Bold.otf` (271,436 B,
`1e9dfd6a…943fc1`) and `Inter Desktop/Inter-Italic.otf` (271,400 B,
`45ecfe6c…174ecaf7`), the same release generation as the bundled
Regular (v3.019). SIL OFL 1.1 — the existing
`crates/zelo-cpu/assets/Inter-OFL.txt` covers all three faces.

**Subset.** Full faces would not fit the web budget (standalone gz
151,704 + 151,800 = 303,504 B against 208,528 B of headroom), so
they are subset with fontTools 4.69.1 (`pyftsubset`,
`--layout-features='kern,liga,onum,pnum,tnum,frac,supers,subs'`,
`--name-IDs='*' --notdef-glyph --desubroutinize`) to:

`U+0000-00FF, U+0100-017F, U+0180-024F, U+1E00-1E9F, U+2000-206F,
U+2070-209F, U+20A0-20BF, U+2100-214F, U+2190-21FF, U+2200-22FF,
U+2300-23FF, U+2460-24FF, U+2500-257F, U+25A0-25FF, U+2600-266F,
U+2713, U+2714` (1,033 glyphs each).

| face | raw B | standalone gz B | SHA-256 |
| --- | ---: | ---: | --- |
| `Inter-Bold.otf` (subset) | 144,328 | 57,557 | `ed392e34…ca85a` |
| `Inter-Italic.otf` (subset) | 154,416 | 58,921 | `b88703fe…48600f` |

Glyphs outside those ranges (Greek, Cyrillic, CJK, …) in a bold or
italic run fall back to the Regular face with synthesis in bundled
builds — the subset boundary is the documented coverage limit, and
the Regular face still covers its full range upright. There is no
BoldItalic face: a bold+italic run gets one real axis and
synthesizes the other (measured/painted by
`bold_italic_combination_measures_and_paints`).

**Web bundle.** Before: raw 3,428,160 B / gz 1,364,336 B. After:
raw 3,714,737 B / gz **1,482,730 B** (budget 1,572,864 B; headroom
90,134 B) via `./scripts/build_web.sh`.

**Goldens (deliberate, named cause: real bold/italic faces).** The
golden suite was run without `ZELO_UPDATE_GOLDEN` first (failed on
text-localized block diffs, worst 9 vs tolerance 2), then updated
once, then passed without the env var. Catalog checksums:

| file | before | after |
| --- | --- | --- |
| `catalog-1.0x.txt` | `6cf167ae0f8a5532` | `377b34fa16065d94` |
| `catalog-1.5x.txt` | `718ee79c8efc4d9c` | `f17629e19c4e42fa` |
| `catalog-2.0x.txt` | `2f79b074caefaa43` | `05410b58d7101331` |

All 66 lines of `catalog-pages.txt` changed (every page carries
bold text); no surface dimensions changed. Regular-weight text is
pixel-identical to before — only bold/italic runs re-rendered.

**Proof.** `tests_faces.rs`: bold advances strictly wider than
regular with `synthesis.embolden() == false`; italic runs report
zero synthetic skew and paint slanted ink; a Regular-only engine
still reports embolden+skew synthesis with unchanged advances.

## Fix-batch P1 addendum: outline-phase X, snapped Y, real Medium/SemiBold, coverage curve (2026-12-12)

Supersedes the placement half of the decision above for 1.0 DPR
(the fractional-DPR half stands, unchanged):

- **Y always snaps whole** at every scale. The old quarter-pixel Y
  phase resampled an already-hinted mask vertically, smearing
  horizontal strokes; there is no Y phase in the atlas anymore
  (the request field and cache-key component are gone).
- **X at 1.0 DPR rasterizes at the phase**: the hinted outline is
  translated by the exact quarter-pixel phase (0/¼/½/¾) before
  zeno computes analytic coverage, instead of box-filtering the
  integer-origin mask afterwards. Shaped advances at 1.0 are the
  reproducible case (stable cross-OS goldens today), and the phase
  inputs are exact quarters. Fractional scales keep integer
  placement — explicitly unchanged (finding H3): the documented
  cross-compiler advance flips at fractional scales remain the
  reason, and enabling quarter phases there needs an ubuntu/
  windows CI golden trial this host cannot run. Pinning tests:
  `atlas_phase_shifts_the_mask_by_the_fraction` (X centroid moves
  ~0.5px, Y untouched) and
  `vertical_centering_snaps_to_whole_pixels_and_frames_are_deterministic`
  in `tests_subpixel.rs`; the fractional pin
  `fractional_dpr_paints_integer_phases_only` still holds.
- **Real Medium (500) and SemiBold (600) faces** (finding A2):
  subset statics from the same Inter 3.19 release (zip SHA-256
  `150ab623…cc0032`, as above; full desktop OTFs: Medium 269,692 B
  `99dab2bd…c4`, SemiBold 270,760 B `8c1990b6…457`), subset with
  the same fontTools command to `U+0000-00FF, U+0100-017F,
  U+2000-206F, U+20A0-20BF,
  U+2713, U+2714` (624 chars each — narrower than the Bold subset:
  no Greek/Cyrillic/Latin-Extended-Additional/arrows in 500/600
  runs; those glyphs fall back to the Regular face):

  | face | raw B | standalone gz B | SHA-256 |
  | --- | ---: | ---: | --- |
  | `Inter-Medium.otf` (subset) | 68,176 | 30,839 | `7aaa398b…bfa815` |
  | `Inter-SemiBold.otf` (subset) | 68,900 | 30,979 | `4217b1a2…aca8` |

  Wider subsets were measured and rejected on the web budget:
  the Bold-range subset pair added 75,391 gz bytes (margin
  5,630 B); the shipped pair adds 61,701 gz bytes (wasm gz
  1,491,843 → 1,553,544 B, margin 19,320 B). Synthetic embolden
  is gated to display sizes (dilation ≥ 2px, physical ≳43px);
  it never dilates at UI sizes. System-font (SFNS variable)
  weight selection is unaffected.
- **Coverage contrast curve** (finding A3): stored mask alphas
  are boosted by `c' = c^(1/2)` (integer-square-root LUT in
  `text/contrast.rs`, applied once at rasterize time so CPU and
  GPU stay in parity). Measured against the headless-Chrome Inter
  twin at 1x: ink within −3%…+8% of Chrome at 12–27.5px and
  near-solid counts 78–95% of Chrome (was −24%…−9% ink, 21–81%
  solid). Pinned by `tests_contrast.rs` ink windows.
- **Type scale** (finding A4): theme `font_xs/sm/md` are now
  12/13/14px (was 11.5/12.5/13); `control_h` stays 34.
  **Goldens (deliberate, named cause: P1 text pipeline)**:
  1.0x `377b34fa16065d94` → `4d338efc5f515551`, 1.5x
  `df29eb9d783a92d8` → `8102f469f9e66302`, 2.0x
  `05410b58d7101331` → `c899f50b85a61a8a`; all 66 lines of
  `catalog-pages.txt` changed (every page carries text).

## Fix-batch P2 addendum: one default stack, system + lazy web fallback (2026-12-12)

Findings H1/H2. One explicit policy (`zelo_cpu::FontPolicy`, on
`TextEngine::with_policy`) replaces the compile-time
"bundled-font turns system fonts off" switch:

- **`BundledWithSystemFallback` (default)** — bundled Inter/Plex
  primaries are registered first; fontique returns the host system
  generics *behind* the registered ones, so Latin/Greek/Cyrillic
  still resolve to bundled Inter (P1 goldens and the harness hash
  are byte-unchanged — proved by `tests_fallback.rs` face identity
  plus the unchanged golden/harness tests) while CJK, Arabic,
  Hebrew, Devanagari, Thai and (monochrome) emoji resolve through
  system fallback. The facade default now carries `bundled-font`,
  so a plain `zelo::run` app, the catalog, and the harness all use
  this stack; `--no-default-features` keeps system-only.
- **`BundledOnly`** — no system scan (golden/test opt-out:
  `TextEngine::with_policy`, `HeadlessSession::with_bundled_only`).
  Missing scripts shape `.notdef` and are reported by
  `take_pending_fallback_scripts` (the web loader's trigger).
- **`SystemOnly`** — host fonts only (bare `zelo-cpu` default).

The host scan is cached process-wide as a pristine fontique
template that engines clone (measured ≈30 ms first scan on this
macOS host, release; clones are sub-ms and tests construct
hundreds of engines). Nothing scans per frame.

**Desktop emoji.** Host colour emoji (COLR/CBDT/sbix) shapes to a
real glyph id but rasterizes blank in the CPU atlas, so bundled
non-wasm engines append a monochrome Noto Emoji subset
(`crates/zelo-cpu/assets/NotoEmoji-Regular-subset.ttf`, OFL —
byte-identical to the web asset) behind the primaries. It is
`cfg`-excluded from wasm.

**Web.** `zelo-web` carries no fallback font bytes in the wasm.
Per-script OFL subsets live in `crates/zelo-web/assets/fonts/`
(manifest with sizes/hashes/ranges/licenses;
`scripts/build_web.sh` copies them to `www/fonts/`). After each
frame the loader drains pending scripts and fetches only those
assets (`fonts/<script>.ttf`), registers them behind the
primaries (`register_fallback_font_data`), and re-runs one frame;
in-flight glyphs keep their `.notdef` advance as the documented
transient placeholder, and a failed fetch logs once and is never
retried in a loop (visible error state is P8). Asset sizes (raw):
arabic 120,676 B, hebrew 13,724 B, devanagari 162,044 B,
thai 17,408 B, cjk-zh 7,423,572 B, cjk-ja 124,016 B,
cjk-ko 2,695,732 B, emoji 869,348 B (see the manifest for gz and
SHA-256). Han ideographs (main block) ride the cjk-zh asset in
Japanese/Korean runs; kana and Hangul have their own assets.

**Wasm size (deviation, recorded):** gz 1,553,544 (P1) →
**1,557,615 B** (+4,071 of loader/policy/detection code; no font
bytes added), still under the 1,572,864 B hard cap with 15,233 B
margin. The brief's ≤P1 target was not met; the hard cap and the
"no font bytes in wasm" rule were. Fractional-DPR placement
(H3), the contrast curve, and the type scale are untouched.

## Shaping cache bounds (measured)

- Layout cache (`text/cache.rs`): 4,096 entries and 8 MiB of key
  text, FIFO eviction, cleared wholesale on font (re)registration.
  Phase 5a tests pin the entry cap, the byte cap with exact byte
  accounting, and counter reset on clear.
- Glyph atlas (`text/atlas.rs`): 4,096 entries and 64 MiB of masks,
  LRU eviction (pre-existing T35c tests pin byte accounting).
- Registers: `register_font_data`/`register_mono_font_data` clear
  the layout cache before pointing the generics at the new faces,
  so a stale layout can never serve a new font set.

## Bidi hit-test fix (Phase 5a, found by the script tests)

`TextHitTest::hit_test_index` mapped the visual cluster side to a
logical index without regard to direction: for an RTL cluster the
downstream edge is the visual *left* edge, so clicks on the left
half of an RTL glyph landed after the cluster instead of before
it, and a left-to-right sweep over Arabic text produced
non-monotonic indices (e.g. 8, 10, 6, 8, …). `caret.rs` now maps
`(is_rtl, side)` per parley's `Cluster::is_rtl()`; the Arabic sweep
is monotonic decreasing (10→0) and Hebrew likewise. Caret
*painting* geometry was already bidi-correct via parley `Cursor`.
