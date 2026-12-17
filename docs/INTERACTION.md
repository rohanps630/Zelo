# Interaction states and the focus ring

> Phase 3 of the 2026-12-12 visual-quality fix batch (findings
> B1–B8 in `prompts/plan/VISUAL_FINDINGS.md` §J). This is the one
> system every kit control follows; the pixel contract lives in
> `crates/zelo/tests/focus_states.rs`, the style contract in
> `crates/zelo-kit/tests/{widget_semantics,auto_variants}.rs` and
> `crates/zelo-paint/src/tests/interaction.rs`.

## The focus ring (B1)

**Outer ring, 2px wide, 1px clear gap.** While a control is focused,
emission draws a stroked rounded rect in `theme.focus_ring`, expanded
past the node's bounds by `focus_gap + width` (corner radius grows by
the same reach). The gap shows the page surface, so the ring never
touches the fill — including a filled primary, whose accent equals
`focus_ring` in both themes (light `22,78,196`, dark `110,168,254`).
(The gap was 2px until the 2026-12-17 visual polish: at screenshot
scale the wider moat read as a doubled sticker outline around the
already-bordered control.)
No single colour can reach 3:1 against both the accent fill and a
white (light) or near-black (dark) page — the apparent
"≥3:1 against fill *and* page" requirement is therefore met the way
native toolkits meet it: adjacency is only to the page, and the gap
separates ring from fill. Measured `focus_ring` contrast against every
surface it can sit on (WCAG ratio):

| surface | light | dark |
|---|---:|---:|
| `bg` | 5.28 | 7.64 |
| `surface` | 5.82 | 6.91 |
| `surface_elevated` | 6.35 | 6.05 |
| `surface_hover` | 5.27 | 5.57 |
| `surface_active` | 4.80 | 4.97 |
| `input_bg` | 5.32 | 7.99 |

(Retuned in Phase 5 against the new A6 surfaces; the ring colour
itself did not change. The theme test
`boundaries_and_surface_steps_meet_phase5_targets` pins the new
surface/border ratios.)

Mechanically: `El::focus_ring_width/gap/color` set
`InteractionStyles::focus_ring_*`; `zelo-paint` emission
(`emit.rs::focus_ring_of`) paints the ring for the effectively
focused node — arena focus, inherited through control parts (a
checkbox's box rings when its row is focused), or a styled specimen
(`El::paint_focus_ring(true)`, the `*_styled` snapshot path).
The ring is paint-only (no layout change, no allocation) and is
pushed *before* the node's own clip, so a control's own
`overflow: hidden` cannot clip it; ancestor clips (scroll viewports,
panel edges) still apply. Dirty regions always include the ring's
reach, so the frame that gains focus repaints it and the frame that
loses it erases it — and `Runtime::after_focus_move` marks old+new
focus subtrees `PAINT` on **both** the rebuild and paint-only paths
(B1: the rebuild path used to skip the mark, leaving the frame's
dirty list empty and the ring unpainted until an unrelated repaint).

**Inset exception (flush rows).** Rows that sit flush inside a
clipped container — sidebar page rows, segmented tabs, menu and
select-menu rows, table rows, tree rows — keep the classic inset
2px `focus_ring` border (`focus_border_*` / baked border). An outer
ring there would be clipped on the flush sides (sidebar sections,
table scroll bodies) or overlap neighbours at 2–3px row gaps (tabs,
menus). Colour, width and hover rules are identical; only the
geometry differs, and the ring still repaints after one frame
because the same PAINT marking drives it.

## Hover, press, focus precedence (B2/B3)

- **Hover is a fill shift only.** No button, field, select or trigger
  thickens a border on hover (the old 2px `border_strong` /
  `accent_text` hover border read as focus and as pressed).
- **Press is the active fill** (`accent_active` / `surface_active`),
  plus the focus ring if the control is focused. Pressed ≠ focused.
- **Focus wins borders.** In `resolve_paint`, border colour/width
  resolve `focus > active > hover` while fills keep
  `active > hover > focus`. A focused field under the pointer keeps
  the ring colour and the outer ring; it never shows the grey hover
  border — belt and braces with the hover-border removal above.
- Text inputs, selects, combobox triggers and secondary buttons all
  use this same treatment; there is no dark-grey 2px focus anywhere.

## Control-state affordances (B4–B8)

- **Switch off (B4):** the off track is the new `Theme::switch_off`
  mid-grey token (hover/press: `switch_off_hover`, one darker step):
  light `120,130,145` (3.56:1 vs the Phase-5 surface and vs its
  white knob), dark `130,136,150` (4.70:1 vs surface, 3.22:1 vs its
  light knob). Ratios re-asserted against the Phase-5 surfaces by
  `switch_off_track_and_knob_meet_non_text_contrast`.
  Disabled switches keep muted tracks (`text_muted` on,
  `surface_active` off) with a visible knob.
- **Disabled checkbox/radio (B5):** unchecked keeps a visible box
  (2px `border_strong` edge on the input well); checked keeps a
  muted filled box (`text_muted` fill, `border_strong` edge) with a
  surface-coloured check inside it — never a floating check.
  Disabled radio rings keep the strong 2px edge. Disabled controls
  never take focus, hover or press paint.
- **Toggle pill (B6):** `toggle`/`toggle_auto` are a pill row with a
  14px knob: trailing check-knob when on, leading minus-knob when
  off. On/off reads from knob position + glyph + fill, not colour
  alone. The pill root carries the one accessible label; the text
  part is label-less so label driving stays unambiguous.
- **Ghost buttons (B7):** ghost rests with a hairline
  `border_strong` border (3.56:1 light / 4.70:1 dark against the
  Phase-5 surface) and a transparent fill — Back/Forward/Discard
  read as controls without becoming secondary buttons. Since
  Phase 5 (A6) text fields and select triggers rest on the same
  `border_strong` hairline as their >= 3:1 field boundary.
- **Number stepper (B8):** decrease/increase are icon buttons
  (`IconKind::Minus`/`Plus` at 16px, `theme.text` glyph,
  `text_muted` at the bounds) inside the unchanged 34×34 hit target,
  replacing the ASCII `-`/`+` text glyphs. Accessible names stay
  `"<label> decrease/increase"` on the buttons.

## Known exceptions (deliberate, recorded)

- **Split-pane handle** (`split_pane`): since Phase 4 (C4) the handle
  is a 12px hit strip with a centred 1px hairline (`border_strong` at
  rest, `text_secondary` on hover, `accent` while pressed/dragging,
  `focus_ring` focused). Focus draws the inset 2px `focus_ring`
  border on the strip — the flush-row geometry, because an outer
  ring on the strip would be painted over by the following pane.
  Colour, width and one-frame paint rules are the shared ones.
- **Scrollbar thumbs** are not Tab stops and carry no ring.
- **Catalog scrollbar specimens** in `display.rs` are static
  focused-state drawings (baked inset border), not live controls.
