#!/usr/bin/env python3
"""Select the cargo packages a change can affect, for the PR gate.

Usage: affected-packages.py --base <sha>

Prints (and appends to $GITHUB_OUTPUT when set):
  code=true|false     false only for a docs-only change
  packages=<args>     "--workspace", or "-p <pkg> -p <pkg> ..."

Rules, biased to running more rather than less:
  - No usable base (manual run, shallow history): full workspace.
  - Docs-only change (markdown, docs/, licence files, issue and
    pull request templates): code=false, so the heavy Rust legs
    are skipped and only the static leg runs.
  - Any non-docs file outside crates/<package>/: full workspace.
    Root manifests, scripts, workflows, assets, and tool config
    can all change what every crate compiles or tests against.
  - Otherwise: the changed packages plus every workspace package
    that depends on them, directly or transitively, so a change
    in a library still tests its consumers. The dependency graph
    comes from the path dependencies in each crate manifest; a
    manifest that cannot be parsed falls back to the workspace.
"""

import os
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent


def emit(code, packages):
    lines = [f"code={'true' if code else 'false'}",
             f"packages={packages}"]
    for line in lines:
        print(line)
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")


def is_docs(path):
    return (
        path.endswith(".md")
        or path.startswith("docs/")
        or path.startswith(".github/ISSUE_TEMPLATE/")
        or path.startswith(".github/PULL_REQUEST_TEMPLATE")
        or Path(path).name.startswith(("LICENSE", "NOTICE"))
    )


def package_graph():
    """(dir name -> package name, package name -> dependency names)."""
    by_dir = {}
    deps = {}
    for manifest in sorted((ROOT / "crates").glob("*/Cargo.toml")):
        data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        name = data["package"]["name"]
        by_dir[manifest.parent.name] = name
        found = set()
        tables = [data.get("dependencies", {}),
                  data.get("dev-dependencies", {}),
                  data.get("build-dependencies", {})]
        for target in data.get("target", {}).values():
            tables.append(target.get("dependencies", {}))
            tables.append(target.get("dev-dependencies", {}))
            tables.append(target.get("build-dependencies", {}))
        for table in tables:
            for dep_name, spec in table.items():
                if isinstance(spec, dict) and "path" in spec:
                    found.add(spec.get("package", dep_name))
        deps[name] = found
    return by_dir, deps


def main():
    base = ""
    if "--base" in sys.argv:
        base = sys.argv[sys.argv.index("--base") + 1]
    if not base or set(base) == {"0"}:
        emit(True, "--workspace")
        return
    diff = subprocess.run(
        ["git", "diff", "--name-only", f"{base}...HEAD"],
        cwd=ROOT, capture_output=True, text=True)
    if diff.returncode != 0:
        emit(True, "--workspace")
        return
    files = [line for line in diff.stdout.splitlines() if line]
    if files and all(is_docs(f) for f in files):
        emit(False, "--workspace")
        return
    try:
        by_dir, deps = package_graph()
    except Exception:
        emit(True, "--workspace")
        return
    changed = set()
    for path in files:
        if is_docs(path):
            continue
        parts = path.split("/")
        if len(parts) < 3 or parts[0] != "crates" \
                or parts[1] not in by_dir:
            emit(True, "--workspace")
            return
        changed.add(by_dir[parts[1]])
    if not changed:
        emit(True, "--workspace")
        return
    affected = set(changed)
    grew = True
    while grew:
        grew = False
        for name, dep_names in deps.items():
            if name not in affected and dep_names & affected:
                affected.add(name)
                grew = True
    if affected >= set(deps):
        emit(True, "--workspace")
        return
    args = " ".join(f"-p {name}" for name in sorted(affected))
    emit(True, args)


if __name__ == "__main__":
    main()
