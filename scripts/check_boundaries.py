#!/usr/bin/env python3
"""Enforce the Zelo crate DAG from the resolved dependency graph.

Reads `docs/REPO_MAP.json` and `cargo metadata` (with the resolve graph), and:

- Workspace membership (P2-14): every `cargo metadata` workspace member must
  be mapped in `REPO_MAP.json`, and every mapped crate must be a workspace
  member. Identity is the package id, never the package name, so an external
  package that happens to share a workspace crate's name is never treated
  as that crate.
- `allowed_internal`: the only workspace members a crate may depend on directly
  (normal and build edges; dev-dependencies are exempt). Because every crate's
  direct edges are whitelisted, the whole internal graph is pinned.
- Optional dependency edges (`optional = true`) on workspace members must also
  be in `allowed_internal`, and every `dep:<crate>` feature a crate declares
  in `REPO_MAP.json` must exist in its manifest under exactly that feature.
- `forbidden_deps`: crates that must not appear anywhere in its transitive
  normal/build dependency closure. A crate with a `target` triple is checked
  against the graph resolved for that target only (e.g. `zelo-web` on wasm32,
  where the desktop stacks are target-gated off).

Also enforces the zero-fork policy. Used by CI (and the untracked local `./run`
wrapper when present). Set ZELO_OFFLINE=1 to pass `--offline` to cargo (needs a
warm registry cache).

The decision logic is pure (`check`) so `scripts/check_boundaries_tests.py`
can drive it with synthetic metadata.
"""

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def metadata(target=None, features=None):
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    if features:
        command.append("--features")
        command.append(features)
    if os.environ.get("ZELO_OFFLINE") == "1":
        command.append("--offline")
    if target:
        command += ["--filter-platform", target]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        return None
    return json.loads(result.stdout)


def members_of(meta):
    """Workspace member package ids (the authoritative membership set)."""
    return set(meta.get("workspace_members", ()))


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


def check(meta, specs, target=None):
    """All boundary violations for one resolved graph.

    Pure: takes `cargo metadata` JSON and the `REPO_MAP.json` crate table,
    returns a sorted list of human-readable violations (empty when clean).
    Dependency edges are only checked for crates whose `target` matches this
    graph (`None` for the default host graph); membership is checked globally.
    """
    violations = []
    names, edges = graph(meta)
    members = members_of(meta)
    member_names = {names[pid] for pid in members if pid in names}

    # P2-14: workspace membership in both directions, by package id.
    for pid in sorted(members):
        if names.get(pid) not in specs:
            violations.append(f"{names.get(pid, pid)} is a workspace member but not in REPO_MAP")
    for name in sorted(specs):
        if name not in member_names:
            violations.append(f"{name} is in REPO_MAP but not a workspace member")

    for name, spec in specs.items():
        allowed = set(spec.get("allowed_internal", []))
        forbidden = set(spec.get("forbidden_deps", []))
        ids = [pid for pid in members if names.get(pid) == name]
        if not ids:
            violations.append(f"{name} is in REPO_MAP but not a workspace member")
            continue
        if spec.get("target") != target:
            continue
        for pid in ids:
            for dep in edges.get(pid, ()):
                if dep not in members:
                    # An external package sharing a workspace crate's name
                    # is never mistaken for that crate (P2-14).
                    continue
                dep_name = names[dep]
                if dep_name not in allowed:
                    violations.append(
                        f"{name} -> {dep_name} (internal edge not in allowed_internal)"
                    )
            # Forbidden names apply to every package in the closure, internal
            # or external (F10): an explicitly forbidden external dependency
            # such as wgpu/winit/softbuffer must never escape detection.
            for dep in closure(pid, edges):
                if names.get(dep) in forbidden:
                    violations.append(
                        f"{name} ->* {names[dep]} (forbidden transitively)"
                    )
            for dep in edges.get(pid, ()):
                if names.get(dep) in forbidden:
                    violations.append(
                        f"{name} -> {names[dep]} (forbidden)"
                    )

        # Optional dependency edges on workspace members (P2-14, F18):
        # resolve the dependency by its actual package identity (`name`),
        # never the rename alias, so a renamed optional edge is still checked.
        package = next((p for p in meta["packages"] if p["id"] == ids[0]), None)
        if package is not None:
            for dep in package.get("dependencies", ()):
                if dep.get("kind") == "dev" or not dep.get("optional"):
                    continue
                dep_name = dep.get("name")
                if dep_name in specs and dep_name not in allowed:
                    violations.append(
                        f"{name} -> {dep_name} (optional edge not in allowed_internal)"
                    )
            for feature, enabled in spec.get("features", {}).items():
                actual = package.get("features", {}).get(feature)
                if actual is None:
                    violations.append(
                        f"{name} declares feature {feature!r} in REPO_MAP, missing from its manifest"
                    )
                    continue
                for entry in enabled:
                    if not isinstance(entry, str):
                        continue
                    if entry.startswith("dep:") or "/" in entry:
                        if entry not in actual:
                            violations.append(
                                f"{name} feature {feature!r} must enable {entry} "
                                "(manifest differs from REPO_MAP)"
                            )
    return sorted(set(violations))


def main() -> int:
    # Zero upstream forks.
    for manifest in [ROOT / "Cargo.toml", *ROOT.glob("crates/*/Cargo.toml")]:
        if "[patch.crates-io]" in manifest.read_text():
            print(f"::error file={manifest}::[patch.crates-io] is forbidden; "
                  "Zelo stays clean on crates.io", file=sys.stderr)
            return 1

    specs = json.loads((ROOT / "docs" / "REPO_MAP.json").read_text())["crates"]
    targets = sorted({spec.get("target") for spec in specs.values() if spec.get("target")})
    violations = []

    # One whole-workspace membership pass: every member mapped, every
    # mapped crate a member, and every crate's edges checked.
    default = metadata(None)
    if default is None:
        print("::error::`cargo metadata` failed for the workspace", file=sys.stderr)
        return 1
    violations.extend(check(default, specs, None))
    # Target-gated graphs (e.g. zelo-web on wasm32) resolve different
    # dependency sets; membership is the workspace's, edges are the target's.
    for target in targets:
        meta = metadata(target)
        if meta is None:
            violations.append(f"`cargo metadata --filter-platform {target}` failed")
            continue
        violations.extend(check(meta, specs, target))

    if violations:
        for violation in sorted(set(violations)):
            print(f"::error::{violation}", file=sys.stderr)
        return 1
    print("Boundaries OK (membership + transitive dependency DAG + zero-fork policy).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
