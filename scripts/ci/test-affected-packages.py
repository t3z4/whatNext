#!/usr/bin/env python3
"""Unit tests for the affected-packages selector.

The selector decides how much of the workspace a pull
request pays to compile, so its failure modes are asymmetric:
selecting too little merges untested code, selecting the
whole workspace only costs runner time. These tests pin the
rules, including the nested-crate prefix that used to fall
back to the workspace for every stickers change.

Usage: test-affected-packages.py
"""

import importlib.util
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location(
    "affected_packages", HERE / "affected-packages.py")
selector = importlib.util.module_from_spec(spec)
spec.loader.exec_module(selector)

BY_DIR, DEPS = selector.package_graph()
failures = []


def check(label, files, expected):
    got = selector.select(files, BY_DIR, DEPS)
    if got != expected:
        failures.append(f"{label}: {files} -> {got}, "
                        f"expected {expected}")


check("docs only", ["README.md", "docs/INSTALL.md"],
      (False, "--workspace"))
check("nested crate", ["crates/features/stickers/src/lib.rs"],
      (True, "-p app -p stickers"))
check("camera and dependents", ["crates/camera/src/lib.rs"],
      (True, "-p app -p backend -p camera -p store"))
check("shared ground", ["scripts/check-docs.py"],
      (True, "--workspace"))
check("root manifest", ["Cargo.toml"], (True, "--workspace"))
check("workflow", [".github/workflows/ci.yml"],
      (True, "--workspace"))
check("empty change", [], (True, "--workspace"))
check("docs beside code",
      ["README.md", "crates/features/stickers/src/lib.rs"],
      (True, "-p app -p stickers"))
# A library change selects its transitive dependents; core is
# depended on widely enough that the result must name them.
code, packages = selector.select(
    ["crates/core/src/lib.rs"], BY_DIR, DEPS)
if not code or "-p core" not in packages or "-p app" not in packages:
    failures.append(f"dependents: core -> {(code, packages)}")

if failures:
    for msg in failures:
        print(f"FAIL: {msg}")
    raise SystemExit(1)
print("affected-packages selector: all checks pass")
