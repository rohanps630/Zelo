# ADR 0011 — Widget forms: unify styled and `*_auto` internals; deprecate styled public forms over two releases

**Status:** Proposed (Phase B, Task B9 — study only; needs the person's
decision before any code changes).

## Context

Most widgets exist in two public forms (22 exact `base` + `base_auto`
pairs, plus 4 `*_styled` thirds — `button_styled`, `combobox_styled`,
`number_input_styled`, `toast_styled`). The styled form takes an
`InteractionState` snapshot and bakes hover/press/focus colors into the
element; the `*_auto` form takes an `enabled: bool` and paints
declaratively through `interaction_styles`, resolved per frame by the
runtime. The bodies are near-identical apart from that paint-mode
choice: measured on five representative pairs the styled/auto bodies
run 87/77 lines (checkbox), 78/69 (slider), ~86/67 (button_styled vs
button_auto), 44/41 (toast_styled vs toast_auto), and select's pair
shares helpers already. Across the 22 pairs that is roughly 500–700
duplicated lines, and the duplication is already load-bearing in the
bad way: contrast fixes have to be applied twice (the `checkbox_auto`
body literally carries a "B5 mirror of the styled form" comment where
the same disabled-box fix was ported by hand).

Consumers split cleanly, which matters for any unification:

- **Apps** should use `*_auto` (the guide and recipes already say so);
  styled forms in apps mostly persist by habit.
- **The catalog** (32 specimen pages) is the main styled consumer: it
  displays baked hover/press/focus specimens side by side, which an
  auto form cannot fake. Internal specimen builders will be needed
  whatever the public API does.

## Options

### A. Keep both forms as-is

Zero churn; the duplication and its double-maintenance bugs stay. The
manifest (79 constructor names, 36 families) and prelude pin (207
names) are untouched. This is the safe default while the catalog's
specimen pages remain a styled consumer.

### B. Unify the internals, keep both public forms

One body per widget with a paint-mode parameter
(`Declarative | Baked(InteractionState)`): `*_auto` and styled become
thin wrappers over a shared core. No API break at all — manifest,
prelude pin, catalog and apps are untouched — and the mirror-fix class
of bug disappears. Cost is a careful refactor of ~31 constructors
(22 pairs + styled thirds + their shared helpers), guarded by the
existing contrast/state tests per widget. Est. 600–900 lines touched,
mostly deletion.

### C. Deprecate styled public forms (two-release path)

- **Release N:** option B lands; styled forms gain `#[deprecated]`
  ("use `*_auto`; styled remains for catalog specimens"), docs and
  recipes already point at `*_auto`.
- **Release N+1:** styled forms leave the *prelude* (they stay
  `pub` in `zelo_kit` for the catalog, which switches to the direct
  path). Manifest regenerates (styled names leave the frozen surface),
  prelude pin drops ~22 names (207 → ~185), `docs/API_BRIEF.md`
  regenerates. Apps using styled forms get a compile error with a
  clear migration (the only breaking step, two releases of warning
  first).
- **Release N+2:** styled bodies are deleted outright once the catalog
  has its own specimen builders; kit keeps only `*_auto` cores.

Breaking impact, honestly: the 79-name manifest contract changes in
N+1 (deliberate regen + pin updates, same as the `Diagnostic` addition
in Phase A); any external app on styled forms breaks at N+1 — by
design, after a full release of deprecation warnings. In-repo, the
catalog is the only styled consumer of note and migrates in step.

## Recommendation

**B now, C staged.** Do the internal unification (B) on its own merits
(single body per widget; it pays for itself in the next contrast fix),
and treat public deprecation (C) as a separate decision for the next
minor: the catalog-specimen need is real, and removing styled forms
before the internal specimen path exists would force the catalog onto
forked widget code — the worst of both worlds. Revisit C when the
catalog can build specimens from `*_auto` plus its own state-baking
helper (the same `Baked` mode from B, kept kit-internal).

No code changes land with this record.
