# ADR 0008 — Text direction: plumb taffy's `direction` as `El::text_direction`

**Status:** Accepted (Phase B, Task B6). The estimate below was acted on
in the same task: core enum + layout field + conversion, one builder,
tests — well under the ~300-line bar.

## Context

The B6 audit (`docs/LIMITATIONS.md`, bidi/layout rows) found:

- Text *shaping* already handles bidi correctly: parley reorders runs,
  and caret/selection/hit geometry is visual-order aware for RTL
  clusters (proven in `crates/zelo-cpu/src/text/tests_scripts.rs`).
- Layout does *not* mirror: `LayoutStyle.direction` is the flex axis
  (`FlexDirection`), and taffy's own text-direction property is never
  set, so an RTL row lays out left-to-right with physical padding.
- taffy 0.16 (the pinned version) already implements CSS `direction`
  on its `Style` (`Direction::Ltr | Rtl | Inherit`): it reverses the
  main axis of flex rows and grid column lines and the horizontal
  overflow direction. No new dependency and no layout-engine work is
  needed to get mirrored rows — only plumbing.

Two naming/semantics findings shaped the decision:

- `El::direction(FlexDirection)` already exists (the flex axis), so the
  task's example name `El::direction(Direction::Rtl)` collides. The
  builder is therefore `El::text_direction(Direction)`.
- `Edges` padding/margin are *physical* (left/right), matching CSS
  `padding-left` semantics: under `direction: rtl` browsers do not swap
  physical properties (only `padding-inline-*` logical ones swap, and
  Zelo has no logical-property API). So there is no padding mirroring
  to build; taffy's direction handles axis/flow mirroring only.
  `TextAlign::Start` likewise stays physical-left in paint for now
  (documented in LIMITATIONS); shaping-level alignment of RTL text is
  the text engine's paragraph handling, already bidi-correct for
  measured runs.

## Decision

Build it, minimally:

- `zelo_core::Direction { Ltr, Rtl, Inherit }` (new public enum) and
  `LayoutStyle::text_direction: Direction` (default `Inherit`), mapped
  onto taffy's `Style.direction` in the existing conversion. The field
  participates in layout diffing like every other layout input.
- `El::text_direction(Direction)` builder next to `direction(FlexDirection)`.
- Tests: an RTL row's children lay out right-to-left (first child
  rightmost), LTR unchanged, and `Inherit` propagates from an RTL
  ancestor through taffy.

Explicitly out of scope: logical padding/margin properties, automatic
direction from content (the shaper's paragraph inference stays), and
paint-side start-alignment flipping. Revisit only with an Arabic/Hebrew
app in hand that needs them.
