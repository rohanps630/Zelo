# Human verification session — run sheet

Everything in `docs/1.0-READINESS.md` marked **NOT VERIFIED** that
needs a person at a keyboard. Automated/headless evidence stays in
the named tests; this sheet drives only the native/human cells. Run
it once on macOS (the development host); Windows/Linux rows need a
host of that OS — same steps, recorded separately.

## Setup (exact commands)

```bash
cargo run --release -p zelo --example reference   # native window, CPU path
```

For accessibility rows use the catalog instead:

```bash
cargo run --release -p zelo --features catalog --example catalog
```

Record host/OS/date and the app build (`git rev-parse --short HEAD`)
in the run record at the bottom. Fill rows in place in
`docs/PLATFORMS.md`, `docs/TYPOGRAPHY_CHECKLIST.md`, and
`docs/ACCESSIBILITY.md` as each step passes/fails — a row is PASS
only with the observed result written next to it.

## Session A — macOS native window + IME (~20 min)

Rows: `docs/PLATFORMS.md` macOS native-window table (resize, DPR,
monitor, focus loss, close veto, shutdown), file-dialog cell, touch
cell (skip: no touchscreen on the dev Mac — stays NOT VERIFIED),
and `docs/TYPOGRAPHY_CHECKLIST.md` rows M1–M6.

1. Launch the reference app. Drag a corner: layout reflows, clicks
   still land on controls, text stays sharp at every size.
2. Move the window between displays with different scaling (or
   change display scaling in System Settings with the window
   focused): logical size is preserved, rendering stays sharp, no
   half-size/doubled surface.
3. Alt-Tab away and back mid-press: pressed/hover state clears, the
   outside release does not activate.
4. Close the window (red button / Cmd+W) with the close-veto wired:
   exactly one veto, window stays; close again without the veto
   condition: app exits cleanly.
5. Trigger the file dialog (reference app file action if present,
   else any `rfd` dialog): native panel appears, cancel returns
   cleanly, choose returns the path.
6. IME rows M1–M6 from `TYPOGRAPHY_CHECKLIST.md` in a text field
   (Option+e `é`; Japanese/Chinese/Korean composition if those
   input sources are installed; Arabic/Hebrew click-mid-word).
   Commit exactly once; Escape cancels without buffer change.

## Session B — VoiceOver (~30 min)

Rows 1–18 in `docs/ACCESSIBILITY.md` (catalog app above). Toggle
VoiceOver with Cmd+F5; navigate with VO+Right/Left and Tab; activate
with VO+Space. For each row record PASS/FAIL plus what was actually
announced (role, name, state) — vary nothing else. Rows 18
(headings rotor: VO+U) needs the rotor list to show the page/section
titles as headings.

## Session C — browser (already scripted)

`docs/WEB_CHECKLIST.md` steps 10/11/16 are driven headlessly by
`scripts/build_web_host.sh` (see that script's header for the exact
Chrome commands, including `--force-device-scale-factor` for the
DPR 1.5/2.0 runs). No human needed; results go in the checklist run
record.

## Run record

| Session | Host / OS | Build | By / date | Result |
|---|---|---|---|---|
| A. macOS native + IME | dev Mac, macOS | `7504c87`+ | agent (scripted AX/key events), 2026-12-17 | **partial PASS**: AX resize reflow, OS close → exit 0, IME M1 `é` once; corner-drag/hot-DPI/focus-loss/veto/dialogs/M2–M6/touch still open for a human run |
| B. VoiceOver rows 1–18 | — | — | — | not run |
| C. Web steps 10/11/16 | dev Mac, macOS | `7504c87` + host-check | agent, 2026-12-17 | **PASS** (scripted headless Chrome at DPR 1/1.5/2; run record in `WEB_CHECKLIST.md`) |
