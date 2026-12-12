# ADR 0002 — Identity by key, never by label

**Status:** Accepted (runtime design; `AGENTS.md` invariant 3).

## Context

Rebuild-based UIs must decide which live node each new planned node
corresponds to, for focus, motion, hit state, and interaction
continuity. Matching by visible text breaks as soon as two controls
share a label (two steppers both read "+").

## Decision

Reconciliation matches by `NodeKey`: an explicit `.key(..)` scoped
under the parent, or the positional slot for unkeyed children
(documented semantics: unkeyed inserts shift identity by slot; key
dynamic lists). Duplicate sibling keys are reported
(`ZELO-001`, `Runtime::last_error`) and later occurrences are
deterministically re-keyed positionally so identity stays stable.
Arena removals clean up focus/motion/interaction state for the
subtree. Text routing follows the focused key
(`cx.focused_key()`), never the label string.

## Consequences

- Dynamic lists must be keyed by data identity (`VirtualList` keys
  rows by index); unkeyed reordering loses per-node state by design.
- Two same-label controls never share hover/press/focus state.
- The catalog itself keeps label identification by construction
  (its pages are static); see `docs/LIMITATIONS.md`.
