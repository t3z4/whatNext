#!/usr/bin/env python3
"""Version synchronization checker.

The workspace version in the root Cargo.toml is the single
source of truth. A release bump moves it by SemVer (major for
breaking change, minor for features, patch for fixes) and
every place that repeats the version moves in the same
change. This checker proves the repeats still agree:

  - the workspace version is well-formed SemVer;
  - every workspace member in Cargo.lock carries it;
  - packaging metadata repeats it: the Arch PKGBUILD and its
    .SRCINFO, and the Windows installer default AppVersion;
  - the install guide's example .deb file name carries it;
  - CHANGELOG.md has a section for it and
    docs/releases/v<version>.md exists, so release notes are
    written when the version moves, not reconstructed later;
  - with --tag v<version>, the tag names the same version,
    so a release tag can never publish a differently
    versioned binary.

Usage: check-version.py [--root DIR] [--tag vX.Y.Z]
Exit code 0 means every repeat agrees.
"""

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if "--root" in sys.argv:
    ROOT = Path(sys.argv[sys.argv.index("--root") + 1]).resolve()
TAG = None
if "--tag" in sys.argv:
    TAG = sys.argv[sys.argv.index("--tag") + 1]

SEMVER = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-((?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*)"
    r"(?:\.(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*))*))?"
    r"(?:\+([0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*))?$")

problems = []


def fail(msg):
    problems.append(msg)


def read(rel):
    path = ROOT / rel
    if not path.is_file():
        fail(f"missing file: {rel}")
        return ""
    return path.read_text(encoding="utf-8", errors="ignore")


cargo = tomllib.loads(read("Cargo.toml"))
version = cargo.get("workspace", {}).get("package", {}).get("version", "")
if not SEMVER.match(version):
    fail(f"Cargo.toml: workspace version {version!r} is not SemVer")

members = cargo.get("workspace", {}).get("members", [])
member_names = {}
for member in members:
    data = tomllib.loads(read(f"{member}/Cargo.toml"))
    pkg = data.get("package", {})
    member_names[pkg.get("name", member)] = member
    declared = pkg.get("version")
    if declared != {"workspace": True}:
        fail(f"{member}/Cargo.toml: version must inherit the "
             f"workspace version, found {declared!r}")

lock = tomllib.loads(read("Cargo.lock"))
locked = {p["name"]: p["version"] for p in lock.get("package", [])}
for name in sorted(member_names):
    if locked.get(name) != version:
        fail(f"Cargo.lock: {name} is {locked.get(name)!r}, "
             f"workspace version is {version!r}")

for rel, pattern in (
        ("packaging/arch/PKGBUILD", r"^pkgver=(\S+)$"),
        ("packaging/arch/.SRCINFO", r"^\s*pkgver = (\S+)$"),
        ("packaging/windows/whatNext.iss",
         r'#define AppVersion "([^"]+)"')):
    m = re.search(pattern, read(rel), re.M)
    if not m:
        fail(f"{rel}: no version repeat found")
    elif m.group(1) != version:
        fail(f"{rel}: repeats {m.group(1)}, "
             f"workspace version is {version}")

install = read("docs/INSTALL.md")
for found in sorted(set(re.findall(
        r"whatnext_([0-9][^_ ]*)_amd64\.deb", install))):
    if found != version:
        fail(f"docs/INSTALL.md: example .deb names {found}, "
             f"workspace version is {version}")

changelog = read("CHANGELOG.md")
if not re.search(rf"^## \[{re.escape(version)}\]", changelog, re.M):
    fail(f"CHANGELOG.md: no section for [{version}]")

notes = f"docs/releases/v{version}.md"
if not (ROOT / notes).is_file():
    fail(f"{notes}: release notes for the workspace version "
         f"do not exist")

if TAG is not None and TAG != f"v{version}":
    fail(f"tag {TAG} does not name the workspace version "
         f"v{version}")

if problems:
    print("check-version: version repeats disagree:")
    for msg in problems:
        print(f"  {msg}")
    sys.exit(1)
print(f"check-version: every repeat agrees on {version}")
