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
    """(crate dir -> package name, package name -> dependency names).

    Crate dirs are repo-relative paths, so a nested member
    such as crates/features/stickers maps by its full prefix
    instead of falling back to the whole workspace.
    """
    by_dir = {}
    deps = {}
    for manifest in sorted((ROOT / "crates").rglob("Cargo.toml")):
        if "target" in manifest.parts:
            continue
        data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        if "package" not in data:
            continue
        name = data["package"]["name"]
        by_dir[manifest.parent.relative_to(ROOT).as_posix()] = name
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
    try:
        by_dir, deps = package_graph()
    except Exception:
        emit(True, "--workspace")
        return
    emit(*select(files, by_dir, deps))


def select(files, by_dir, deps):
    """(code, packages) for a changed-file list. Pure, so the
    selection rules are unit-tested without a git history."""
    if files and all(is_docs(f) for f in files):
        return False, "--workspace"
    changed = set()
    # Longest prefix first, so a nested crate wins over any
    # crate directory that contains it.
    prefixes = sorted(by_dir, key=len, reverse=True)
    for path in files:
        if is_docs(path):
            continue
        owner = next((d for d in prefixes
                      if path.startswith(d + "/")), None)
        if owner is None:
            return True, "--workspace"
        changed.add(by_dir[owner])
    if not changed:
        return True, "--workspace"
    affected = set(changed)
    grew = True
    while grew:
        grew = False
        for name, dep_names in deps.items():
            if name not in affected and dep_names & affected:
                affected.add(name)
                grew = True
    if affected >= set(deps):
        return True, "--workspace"
    args = " ".join(f"-p {name}" for name in sorted(affected))
    return True, args


if __name__ == "__main__":
    main()
