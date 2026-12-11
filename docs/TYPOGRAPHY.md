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
at whole physical pixels. Layout/measurement is unaffected either
way — advances stay fractional in the shaped layout at every scale,
so line breaks and reserved space are identical; only raster
placement snaps.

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
