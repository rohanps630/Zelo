#!/usr/bin/env python3
"""Enforce the Zelo crate DAG from the resolved dependency graph.

Reads `docs/REPO_MAP.json` and `cargo metadata` (with the resolve graph), and
for every workspace crate checks:

- `allowed_internal`: the only workspace crates it may depend on directly
  (normal and build edges; dev-dependencies are exempt). Because every crate's
  direct edges are whitelisted, the whole internal graph is pinned.
- `forbidden_deps`: crates that must not appear anywhere in its transitive
  normal/build dependency closure. A crate with a `target` triple is checked
  against the graph resolved for that target only (e.g. `zelo-web` on wasm32,
  where the desktop stacks are target-gated off).

Also enforces the zero-fork policy. Used by CI (and the untracked local `./run` wrapper when present).
Set ZELO_OFFLINE=1 to pass `--offline` to cargo (needs a warm registry cache).
"""

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def metadata(target=None):
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    if os.environ.get("ZELO_OFFLINE") == "1":
        command.append("--offline")
    if target:
        command += ["--filter-platform", target]
    return json.loads(subprocess.check_output(command, cwd=ROOT, text=True))


def graph(meta):
    """Package id -> (name, set of non-dev dependency ids)."""
    names = {package["id"]: package["name"] for package in meta["packages"]}
    edges = {}
    for node in meta["resolve"]["nodes"]:
        deps = set()
        for dep in node["deps"]:
            kinds = {kind.get("kind") for kind in dep["dep_kinds"]}
            if kinds - {"dev"}:
                deps.add(dep["pkg"])
        edges[node["id"]] = deps
    return names, edges


def closure(start, edges):
    seen, stack = set(), list(edges.get(start, ()))
    while stack:
        current = stack.pop()
        if current in seen:
            continue
        seen.add(current)
        stack.extend(edges.get(current, ()))
    return seen


def main() -> int:
    # Zero upstream forks.
    for manifest in [ROOT / "Cargo.toml", *ROOT.glob("crates/*/Cargo.toml")]:
        if "[patch.crates-io]" in manifest.read_text():
            print(f"::error file={manifest}::[patch.crates-io] is forbidden; "
                  "Zelo stays clean on crates.io", file=sys.stderr)
            return 1

    specs = json.loads((ROOT / "docs" / "REPO_MAP.json").read_text())["crates"]
    workspace = set(specs)
    graphs = {}
    violations = []
    for name, spec in specs.items():
        target = spec.get("target")
        if target not in graphs:
            graphs[target] = graph(metadata(target))
        names, edges = graphs[target]
        ids = [pid for pid, pname in names.items() if pname == name and pid in edges]
        if not ids:
            violations.append(f"{name} is in REPO_MAP but not in the workspace graph")
            continue
        allowed = set(spec.get("allowed_internal", []))
        forbidden = set(spec.get("forbidden_deps", []))
        for pid in ids:
            for dep in edges[pid]:
                dep_name = names[dep]
                if dep_name in workspace and dep_name not in allowed:
                    violations.append(
                        f"{name} -> {dep_name} (internal edge not in allowed_internal)"
                    )
            for dep in closure(pid, edges):
                if names[dep] in forbidden:
                    violations.append(
                        f"{name} ->* {names[dep]} (forbidden transitively"
                        f"{' on ' + target if target else ''})"
                    )
    if violations:
        for violation in sorted(set(violations)):
            print(f"::error::{violation}", file=sys.stderr)
        return 1
    print("Boundaries OK (transitive dependency DAG + zero-fork policy).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
