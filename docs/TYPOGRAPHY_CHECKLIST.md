# Typography & IME checklist — manual verification steps

> Phase 5a (2026-12-11). Status key: **PASS** = run on the recorded
> host and observed; **NOT VERIFIED** = not run in this environment,
> with the reason. Nothing below claims a native IME session that
> did not happen: the automated rows drive the pure `TextEdit`
> model and parley shaping headlessly, which proves the model and
> geometry, not the platform IME pipeline. A human session on each
> OS fills the NOT VERIFIED rows in place (host, date, result).

## Automated coverage (run in the Phase 5a gate)

| Area | Proof | Status |
| --- | --- | --- |
| 1 MiB buffer cap, multibyte paste truncation | `one_mib_cap_truncates_multibyte_paste_at_a_char_boundary` (zelo-kit) | PASS (headless model) |
| Undo/redo at count cap (128) and byte accounting | `undo_history_count_cap_drops_oldest_steps`, `undo_redo_accounting_at_the_byte_cap` | PASS (headless model) |
| Large paste (2,000 CRLF words, single-line conversion) | `large_paste_into_single_line_converts_every_newline` | PASS (headless model) |
| CRLF as one grapheme (move/delete/paste) | `crlf_is_one_grapheme_for_movement_deletion_and_paste` | PASS (headless model) |
| Grapheme deletion: combining, ZWJ emoji, flag pairs | `grapheme_deletion_never_splits_combining_zwj_or_flag_clusters` | PASS (headless model) |
| Selection replacement, reverse selection, cut/paste | `selection_replacement_cut_and_paste_roundtrip` | PASS (headless model) |
| IME preedit update/commit/cancel, commit over selection, empty commit, cursor clamp | `ime_preedit_update_cancel_commit_and_selection_replacement` | PASS (model only — no platform IME) |
| Caret scrolling: measured single-line, multiline vertical follow | `caret_scrolling_keeps_caret_visible_single_and_multiline` | PASS (headless model) |
| CJK shaping/caret/hit/paint (bundled `.notdef` + system fallback configs) | `cjk_measures_carets_and_hits_on_char_boundaries` | PASS |
| Arabic/Hebrew bidi caret, hit monotonicity, selection span | `arabic_and_hebrew_carets_are_bidi_reversed`, `mixed_script_run_and_rtl_selection_geometry` | PASS (includes the Phase 5a RTL hit-side fix) |
| Devanagari/Thai measure/caret/hit | `devanagari_and_thai_measure_and_hit_on_char_boundaries` | PASS (geometry; Thai/CJK segmentation logs ICU4X model errors, lines still break) |
| Combining + ZWJ/flag clusters | `combining_and_zwj_emoji_clusters_keep_char_boundaries` | PASS |
| Fractional-DPR placement decision | `fractional_dpr_paints_integer_phases_only`, `unit_dpr_paints_quarter_phases` (see `docs/TYPOGRAPHY.md`) | PASS |
| Shaping-cache bounds/invalidation | `cache::tests::{entry_cap_evicts_oldest_first,key_byte_cap_evicts_and_accounting_is_exact,clear_resets_entries_bytes_and_counters}` + registration-clears test in `text/tests.rs` | PASS |
| Real-glyph scripts on host fonts | `system_font_scripts_shape_with_real_glyphs` — **ignored by default**; run `cargo test -p zelo-cpu --features bundled-font --lib system_font -- --ignored` | PASS on the Phase 5a macOS host (Ayuthaya Thai, DevanagariMT.ttc, SFArabic, ArialHB.ttc); NOT VERIFIED on other hosts |

## Native IME and dead-key steps (manual, per OS)

Run against a text field in the catalog (Text page) or the notes
example on that OS. Record host/OS/input-source in the run table.

### macOS

| # | Step | Expected | Status |
| --- | --- | --- | --- |
| M1 | US keyboard, Option+e then e | dead-key accent composes `é` once, caret after it | **PASS** scripted-native 2026-12-17 (dev Mac): synthetic key events (Option+E, E) into the reference Name field composed `é` exactly once → `éZz9`, Summary mirrored; a human-finger session is still welcome but the IME pipeline itself is now evidenced |
| M2 | Japanese input source: type `にほん`, candidate window shows preedit with selection | preedit paints in the field, buffer unchanged until commit | NOT VERIFIED — no native IME session run |
| M3 | Commit with Enter/Space; then retype and press Escape | commit inserts once; Escape cancels without buffer change | NOT VERIFIED (model covered headlessly) |
| M4 | Chinese (Pinyin): type syllables, navigate candidates with ↑/↓, commit | candidate selection replaces preedit range only | NOT VERIFIED |
| M5 | Korean (2-Set): compose a syllable block, Backspace mid-composition | jamo-by-jamo composition, no split syllables in buffer | NOT VERIFIED |
| M6 | Arabic/Hebrew input source: type in a field, click mid-word, type more | caret lands visually/logically consistently; text renders RTL | NOT VERIFIED (headless bidi geometry PASS) |

### Windows

| # | Step | Expected | Status |
| --- | --- | --- | --- |
| W1 | German layout: AltGr+Q produces `@`; AltGr+E produces `€` where mapped | AltGr is not swallowed as Ctrl/Alt chords; character commits once | NOT VERIFIED — no Windows host in this environment |
| W2 | Microsoft Pinyin IME: compose, candidate-select with number keys, cancel with Escape | preedit/commit/cancel as M3/M4 | NOT VERIFIED |
| W3 | Dead keys on a German/French layout (e.g. `^` then `a` → `â`) | composed character commits once | NOT VERIFIED |
| W4 | Touch keyboard IME panel (if available): tap keys, swipe text | commits route through the same text path | NOT VERIFIED |

### Linux

| # | Step | Expected | Status |
| --- | --- | --- | --- |
| L1 | IBus/fcitx5 Japanese or Chinese input: preedit, commit, cancel | same expectations as M2/M3 | NOT VERIFIED — no Linux desktop session in this environment |
| L2 | Compose key sequences (e.g. Compose `'` `e` → `é`) | composed commit once | NOT VERIFIED |
| L3 | AltGr / Level3os shifts on a European layout | characters commit, no chord misfire | NOT VERIFIED |
| L4 | RTL input source (IBus Arabic/Hebrew) mid-field click + type | caret/selection match visual position | NOT VERIFIED (headless bidi geometry PASS) |

### Web (browser)

| # | Step | Expected | Status |
| --- | --- | --- | --- |
| B1 | In the web demo, focus a field and use the OS/browser IME to compose (e.g. macOS Japanese) | preedit paints, commit inserts once; Escape cancels | NOT VERIFIED — the Phase 3 browser pass verified ordinary typing and one `é` commit, not composition |
| B2 | Dead key Option+e e in the browser demo | `é` commits once | NOT VERIFIED |

## Run record

| Date | Host | Rows run | Result |
| --- | --- | --- | --- |
| 2026-12-11 | Apple M4, macOS (headless suites only) | all automated rows above + the ignored system-font row | PASS as recorded; every native IME/dead-key row NOT VERIFIED |
| 2026-12-17 | Apple M4, macOS (scripted native session, synthetic key events) | M1 dead-key `é` in the reference app | **PASS** — `é` composed once (`éZz9`); M2–M6, W*, L*, B1/B2 still NOT VERIFIED |
