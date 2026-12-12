# ADR 0004 — Per-file 550-line ratchet

**Status:** Accepted (CI-enforced since Phase 1; `AGENTS.md` invariant 8).

## Context

Large files hide coupling, slow review, and make planted-fault
testing and agent navigation expensive. The alternative (a soft
guideline) drifts upward monotonically.

## Decision

No `.rs` file exceeds 550 lines; CI fails the build otherwise.
Before adding code to a near-limit file, do a pure-move extraction
first (the extraction moves code without behavior change and is
proven by identical test/golden results). New tests go in new
files. The ratchet applies to tests and examples too.

## Consequences

- Modules gain submodule files (e.g. `arena/phase_error.rs`,
  `catalog/manifest/components.rs`) instead of growing past the cap.
- Extractions are boring by design: same code, new address.
- The limit is a review forcing function, not a quality metric;
  splitting solely to satisfy the counter is still preferred over
  exceeding it.
