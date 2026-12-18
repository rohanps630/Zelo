#!/usr/bin/env python3
"""Fixture tests for `scripts/check_boundaries.py` (P2-14).

Deterministic: synthetic `cargo metadata` JSON, no cargo invocation, no
network. Run with `python3 scripts/check_boundaries_tests.py`.
"""

import importlib.util
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("check_boundaries", ROOT / "scripts" / "check_boundaries.py")
boundaries = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(boundaries)

SPECS = {
    "alpha": {"allowed_internal": [], "forbidden_deps": ["gamma"]},
    "beta": {"allowed_internal": ["alpha"], "forbidden_deps": ["gamma"]},
    "gamma": {"allowed_internal": ["alpha"], "forbidden_deps": []},
}


def pid(name, kind="path"):
    return f"{kind}+file:///w/{name}#0.1.0"


def meta(members, edges, packages=None):
    member_names = list(members)
    all_names = set(member_names)
    for deps in edges.values():
        all_names.update(dep if isinstance(dep, str) else dep[0] for dep in deps)
    if packages:
        all_names.update(packages)
    packages_json = []
    for name in sorted(all_names):
        info = (packages or {}).get(name, {})
        packages_json.append(
            {
                "id": pid(name),
                "name": name,
                "dependencies": info.get("dependencies", []),
                "features": info.get("features", {}),
            }
        )
    nodes = []
    for name in sorted(all_names):
        deps = []
        for dep in edges.get(name, []):
            if isinstance(dep, str):
                deps.append({"pkg": pid(dep), "dep_kinds": [{"kind": None}]})
            else:
                deps.append({"pkg": pid(dep[0]), "dep_kinds": [{"kind": dep[1]}]})
        nodes.append({"id": pid(name), "deps": deps})
    return {
        "workspace_members": [pid(name) for name in member_names],
        "packages": packages_json,
        "resolve": {"nodes": nodes},
    }


class BoundaryRules(unittest.TestCase):
    def test_valid_workspace_graph_passes(self):
        data = meta(
            ["alpha", "beta", "gamma"],
            {"alpha": [], "beta": ["alpha"], "gamma": ["alpha"]},
        )
        self.assertEqual(boundaries.check(data, SPECS), [])

    def test_unmapped_workspace_member_fails(self):
        data = meta(
            ["alpha", "beta", "gamma", "delta"],
            {"alpha": [], "beta": [], "gamma": [], "delta": []},
        )
        violations = boundaries.check(data, SPECS)
        self.assertTrue(any("delta is a workspace member" in v for v in violations), violations)

    def test_mapped_missing_workspace_member_fails(self):
        data = meta(
            ["alpha", "beta"],
            {"alpha": [], "beta": []},
        )
        violations = boundaries.check(data, SPECS)
        self.assertTrue(any("gamma is in REPO_MAP" in v for v in violations), violations)

    def test_optional_forbidden_edge_fails(self):
        data = meta(
            ["alpha", "beta", "gamma"],
            {"alpha": [], "beta": [], "gamma": []},
            packages={
                "beta": {
                    "dependencies": [
                        {"name": "gamma", "optional": True, "kind": "null"}
                    ]
                }
            },
        )
        violations = boundaries.check(data, SPECS)
        self.assertTrue(
            any("beta -> gamma (optional edge" in v for v in violations), violations
        )

    def test_transitive_forbidden_dependency_fails(self):
        # beta -> gamma -> alpha: gamma is beta's forbidden transitive dep.
        # External package ids (one per dependency) keep the graph valid.
        data = meta(
            ["alpha", "beta", "gamma"],
            {"alpha": [], "beta": [("gamma", "normal")], "gamma": ["alpha"]},
        )
        violations = boundaries.check(data, SPECS)
        self.assertTrue(
            any("beta ->* gamma (forbidden transitively)" in v for v in violations),
            violations,
        )

    def test_dev_only_dependency_remains_allowed(self):
        data = meta(
            ["alpha", "beta", "gamma"],
            {"alpha": [], "beta": [("gamma", "dev")], "gamma": []},
        )
        self.assertEqual(boundaries.check(data, SPECS), [])

    def test_external_same_name_package_is_not_workspace_identity(self):
        # An external crate literally named like a workspace member
        # ("gamma") must not be read as that member.
        external = "registry+https://github.com/rust-lang/crates.io-index#gamma@1.0.0"
        data = meta(
            ["alpha", "beta", "gamma"],
            {"alpha": [], "beta": [("gamma-external", "normal")], "gamma": []},
        )
        # Point the external node at the colliding package name.
        for package in data["packages"]:
            if package["name"] == "gamma-external":
                package["name"] = "gamma"
        for node in data["resolve"]["nodes"]:
            for dep in node["deps"]:
                if dep["pkg"] == pid("gamma-external"):
                    dep["pkg"] = external
        for package in data["packages"]:
            if package["name"] == "gamma-external":
                package["id"] = external
        for node in data["resolve"]["nodes"]:
            if node["id"] == pid("gamma-external"):
                node["id"] = external
        self.assertEqual(boundaries.check(data, SPECS), [])

    def test_forbidden_external_direct_dependency(self):
        specs = {
            "alpha": {"allowed_internal": [], "forbidden_deps": ["winit"]},
        }
        data = meta(["alpha"], {"alpha": ["winit"]})
        violations = boundaries.check(data, specs)
        self.assertTrue(
            any("alpha -> winit (forbidden)" in v for v in violations), violations
        )

    def test_forbidden_external_transitive_dependency(self):
        specs = {
            "alpha": {"allowed_internal": [], "forbidden_deps": ["wgpu"]},
        }
        # alpha -> inter -> wgpu, all external (not workspace members):
        # `inter` is the direct package, `wgpu` the forbidden transitive one.
        data = meta(["alpha"], {"alpha": ["inter"], "inter": ["wgpu"]})
        violations = boundaries.check(data, specs)
        self.assertTrue(
            any("alpha ->* wgpu (forbidden transitively)" in v for v in violations),
            violations,
        )

    def test_target_specific_external_boundary(self):
        specs = {
            "alpha": {
                "allowed_internal": [],
                "forbidden_deps": ["wgpu"],
                "target": "wasm32-unknown-unknown",
            },
        }
        desktop = meta(["alpha"], {"alpha": ["wgpu"]})
        wasm = meta(["alpha"], {"alpha": []})
        # The host graph must skip target-gated crates; the wasm graph
        # enforces the boundary for that target.
        self.assertEqual(boundaries.check(desktop, specs, None), [])
        wasm_violations = boundaries.check(desktop, specs, "wasm32-unknown-unknown")
        self.assertTrue(
            any("alpha -> wgpu (forbidden)" in v for v in wasm_violations),
            wasm_violations,
        )
        self.assertTrue(
            any("alpha ->* wgpu (forbidden transitively)" in v for v in wasm_violations),
            wasm_violations,
        )
        self.assertEqual(
            boundaries.check(wasm, specs, "wasm32-unknown-unknown"), []
        )

    def test_renamed_optional_workspace_dependency(self):
        data = meta(
            ["alpha", "beta", "gamma"],
            {"alpha": [], "beta": [], "gamma": []},
            packages={
                "beta": {
                    "dependencies": [
                        {"name": "gamma", "rename": "alias", "optional": True, "kind": "null"}
                    ]
                }
            },
        )
        violations = boundaries.check(data, SPECS)
        self.assertTrue(
            any("beta -> gamma (optional edge" in v for v in violations), violations
        )

    def test_target_specific_dependency_rules_hold(self):
        specs = {
            "alpha": {"allowed_internal": [], "forbidden_deps": []},
            "web": {"allowed_internal": ["alpha"], "forbidden_deps": []},
        }
        desktop = meta(["alpha", "web"], {"alpha": [], "web": ["alpha"]})
        wasm = meta(["alpha", "web"], {"alpha": [], "web": []})
        self.assertEqual(boundaries.check(desktop, specs), [])
        self.assertEqual(boundaries.check(wasm, specs), [])


if __name__ == "__main__":
    unittest.main()
