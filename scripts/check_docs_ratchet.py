#!/usr/bin/env python3
"""Missing-doc ratchet (Phase 10, A3).

Counts `missing_docs` warnings for the tracked crates and fails if
any count exceeds its baseline. The ratchet is the guarantee: docs
may only improve. `-D missing_docs` is intentionally NOT enabled
workspace-wide — the counts are far from zero for internal items —
but CI runs this script so the number can never silently grow.

Method (named command, reproducible):
  1. Touch every workspace crate's `src/lib.rs` (mtime only) so the
     workspace crates rebuild and re-emit their warnings.
  2. `RUSTFLAGS="-W missing_docs" cargo check --workspace --lib`
     grouped by the `crates/<name>/` path on each warning's `-->` line.
  3. `RUSTFLAGS="-W missing_docs" cargo check -p zelo --lib
      --features catalog,harness` for the facade count (the prelude
      and catalog module only exist under these features; prelude
      items are re-exports whose documentation lives in the origin
      crates counted in step 2).

Baselines below were measured with exactly this script on
2026-12-12. Lower a baseline when you document code; never raise
one without a reviewed reason recorded here.
"""

import os
import subprocess
import sys
from collections import Counter

# Tracked crates and their baselines (step-2 counts, except `zelo`
# which comes from the catalog+harness run in step 3).
BASELINE = {
    "zelo-core": 301,
    "zelo-paint": 83,
    "zelo-kit": 187,
    "zelo": 91,
}

CRATES = [
    "zelo-core",
    "zelo-paint",
    "zelo-cpu",
    "zelo-platform",
    "zelo-harness",
    "zelo-kit",
    "zelo",
]


def count_missing_docs(args, touch):
    for crate in touch:
        path = os.path.join("crates", crate, "src", "lib.rs")
        if os.path.exists(path):
            os.utime(path, None)
    env = dict(os.environ)
    env["RUSTFLAGS"] = "-W missing_docs"
    result = subprocess.run(
        ["cargo", "check", *args],
        capture_output=True,
        text=True,
        env=env,
    )
    if result.returncode != 0:
        print(result.stderr[-4000:], file=sys.stderr)
        raise SystemExit(f"cargo check failed for {' '.join(args)}")
    lines = result.stderr.splitlines()
    counts = Counter()
    for index, line in enumerate(lines):
        if "missing documentation for" not in line:
            continue
        location = ""
        for following in lines[index : index + 4]:
            if "-->" in following:
                location = following
                break
        for crate in CRATES:
            if f"crates/{crate}/" in location:
                counts[crate] += 1
                break
        else:
            counts["<unattributed>"] += 1
    return counts


def main():
    workspace_counts = count_missing_docs(
        ["--workspace", "--lib"], touch=CRATES
    )
    facade_counts = count_missing_docs(
        ["-p", "zelo", "--lib", "--features", "catalog,harness"],
        touch=["zelo"],
    )

    current = dict(workspace_counts)
    # The facade row is the catalog+harness build (superset surface).
    current["zelo"] = facade_counts.get("zelo", 0)

    failed = False
    print("missing_docs ratchet (RUSTFLAGS=-W missing_docs, grouped by crate)")
    for crate in CRATES:
        now = current.get(crate, 0)
        if crate in BASELINE:
            base = BASELINE[crate]
            verdict = "ok" if now <= base else "OVER BASELINE"
            print(f"  {crate:<14} {now:>4} (baseline {base}) {verdict}")
            if now > base:
                failed = True
        else:
            print(f"  {crate:<14} {now:>4} (untracked, informational)")
    unattributed = current.get("<unattributed>", 0) + facade_counts.get(
        "<unattributed>", 0
    )
    if unattributed:
        print(f"  WARNING: {unattributed} unattributed warnings")
    if failed:
        print(
            "FAIL: missing_docs count increased. Document the new item(s) "
            "or, for a reviewed exception, lower/raise the baseline in "
            "scripts/check_docs_ratchet.py with a dated reason.",
            file=sys.stderr,
        )
        return 1
    print("PASS: no tracked crate exceeds its missing_docs baseline.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
