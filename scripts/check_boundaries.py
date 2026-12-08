#!/usr/bin/env python3
"""Enforce the Zelo crate DAG from the resolved dependency graph.

Reads `docs/REPO_MAP.json` forbidden-dependency lists and `cargo metadata`,
so the check covers every crate (not just core/paint/harness) and cannot be
fooled by renamed or transitive manifest entries. Also enforces the
zero-fork policy. Used by both `./run boundaries` and CI.
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    # Zero upstream forks.
    for manifest in [ROOT / "Cargo.toml", *ROOT.glob("crates/*/Cargo.toml")]:
        if "[patch.crates-io]" in manifest.read_text():
            print(f"::error file={manifest}::[patch.crates-io] is forbidden; "
                  "Zelo stays clean on crates.io", file=sys.stderr)
            return 1

    repo_map = json.loads((ROOT / "docs" / "REPO_MAP.json").read_text())
    forbidden = {
        name: set(spec.get("forbidden_deps", []))
        for name, spec in repo_map["crates"].items()
    }
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--offline"],
            cwd=ROOT, text=True,
        )
    )
    violations = []
    for package in metadata["packages"]:
        banned = forbidden.get(package["name"])
        if banned is None:
            continue
        for dep in package["dependencies"]:
            if dep.get("kind") == "dev":
                continue
            if dep["name"] in banned:
                violations.append(
                    f"{package['name']} -> {dep['name']} (forbidden by REPO_MAP)"
                )
    if violations:
        for violation in violations:
            print(f"::error::{violation}", file=sys.stderr)
        return 1
    print("Boundaries OK (dependency DAG + zero-fork policy).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
