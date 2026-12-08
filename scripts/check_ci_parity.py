#!/usr/bin/env python3
"""CI parity checker: proves the workflows and the local gate
are the same thing, mechanically.

Checks, all derived from the files themselves:

  1. Triggers. ci.yml and nightly.yml are workflow_dispatch
     only; build.yml triggers are exactly push to main, push of
     v* tags, and workflow_dispatch with a required tag input;
     pr-gate.yml triggers are exactly pull requests into
     staging, pushes to staging, and workflow_dispatch, and it
     carries no app build leg, so staging never builds the app.
     Any widening fails here before it can ship quietly.
  2. Wiring. The ci.yml fences, linux, feature-matrix, and
     linux-arm jobs call the shared scripts under scripts/ci/
     and carry no inline cargo or apt commands of their own.
     build.yml calls the shared binary-name guard in all three
     build jobs, the shared Linux deps script in its Linux job,
     and the shared Linux packaging script there.
  3. Script contents. gate.sh carries the exact cargo commands
     of the ci.yml linux job; feature-matrix.sh carries the
     exact cargo commands of the feature-matrix job; the
     check_change.py CARGO_LEGS are a subset of the union of
     the two scripts (the preflight never runs a leg CI does
     not know, and never invents one). Its opt-in --platform
     cross-check legs are local-only by design (CI has no
     windows-gnu or darwin cross target leg); they are frozen
     to the exact documented set below instead, so they cannot
     drift either.
  4. Release shape. The staged asset order in the build.yml
     release job (its sha256sum argument list and its assets
     array, which both the release creation and the existing
     release upload publish) matches
     scripts/ci/release-assets.txt plus SHA256SUMS and its
     signature, the same list the release rehearsal stages
     from.
  5. Rehearsal safety. scripts/release-rehearsal.sh contains no
     command that could publish, dispatch, or overwrite anything
     (checked on non-comment lines), and never references the
     real signing secret.
  6. Docs. CONTRIBUTING.md section 4 names the shared scripts,
     and docs/CI-PARITY.md exists.

Known intentional gaps are printed as warnings, not failures:
the windows and macos CI jobs keep informational clippy, the
ARM CI jobs run no fmt or clippy leg, the fences ratchet stays
local-only, the Windows packaging script is a documented mirror
that build.yml does not call yet, and the macOS signing steps
stay inline because they are bound to runner secrets.

Usage: check_ci_parity.py [--root DIR]
Exit code 0 means parity holds (warnings allowed).
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if "--root" in sys.argv:
    ROOT = Path(sys.argv[sys.argv.index("--root") + 1]).resolve()

failures = []
warnings = []


def fail(msg):
    failures.append(msg)


def warn(msg):
    warnings.append(msg)


def read(rel):
    path = ROOT / rel
    if not path.is_file():
        fail(f"missing file: {rel}")
        return ""
    return path.read_text(encoding="utf-8")


def job_block(workflow_text, job):
    """The indented block of one job in a workflow file."""
    lines = workflow_text.splitlines()
    start = None
    for i, line in enumerate(lines):
        if line == f"  {job}:":
            start = i
            break
    if start is None:
        return ""
    out = [lines[start]]
    for line in lines[start + 1:]:
        if re.match(r"^  [A-Za-z0-9_-]+:\s*$", line):
            break
        out.append(line)
    return "\n".join(out)


# --- 1. triggers -------------------------------------------------

ci = read(".github/workflows/ci.yml")
nightly = read(".github/workflows/nightly.yml")
build = read(".github/workflows/build.yml")


def trigger_block(text):
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if line == "on:":
            out = []
            for follow in lines[i + 1:]:
                if follow and not follow.startswith((" ", "#")):
                    break
                out.append(follow)
            return "\n".join(out)
    return ""


for name, text in (("ci.yml", ci), ("nightly.yml", nightly)):
    trig = trigger_block(text)
    if "workflow_dispatch:" not in trig:
        fail(f"{name}: workflow_dispatch trigger missing")
    for bad in ("push:", "pull_request", "schedule:", "branches:", "tags:"):
        if bad in trig:
            fail(f"{name}: unexpected trigger content {bad!r} "
                 f"(must stay workflow_dispatch only)")

trig = trigger_block(build)
for needle in ("push:", "branches: [main]", 'tags: ["v*"]',
               "workflow_dispatch:", "tag:"):
    if needle not in trig:
        fail(f"build.yml: expected trigger content missing: {needle!r}")
if "nightly" in trig or "beta" in trig:
    fail("build.yml: trigger block names nightly or beta "
         "(must stay main + v* tags + workflow_dispatch)")

pr_gate = read(".github/workflows/pr-gate.yml")
trig = trigger_block(pr_gate)
for needle in ("pull_request:", "push:", "workflow_dispatch:"):
    if needle not in trig:
        fail(f"pr-gate.yml: expected trigger content missing: {needle!r}")
if trig.count("branches: [staging]") != 2:
    fail("pr-gate.yml: pull_request and push must both target "
         "exactly the staging branch")
for bad in ("branches: [main]", "tags:"):
    if bad in trig:
        fail(f"pr-gate.yml: unexpected trigger content {bad!r} "
             f"(must stay staging only)")
for job, cmd in (("fmt", "cargo fmt --all -- --check"),
                 ("clippy", "cargo clippy --workspace --all-targets "
                            "--all-features -- -D warnings"),
                 ("check", "cargo check --workspace --all-targets"),
                 ("tests", "cargo test --workspace"),
                 ("fences", "scripts/check-change.sh --fences-only"),
                 ("locales", "scripts/check-locales.sh"),
                 ("docs", "scripts/check-docs.sh"),
                 ("docs", "scripts/check-ci-parity.sh")):
    block = job_block(pr_gate, job)
    if not block:
        fail(f"pr-gate.yml: job {job} not found")
    elif cmd not in block:
        fail(f"pr-gate.yml: job {job} does not run {cmd}")
for job in ("clippy", "check", "tests"):
    if "scripts/ci/linux-deps.sh" not in job_block(pr_gate, job):
        fail(f"pr-gate.yml: job {job} does not call linux-deps.sh")
gate_block = job_block(pr_gate, "gate")
if "needs: [fmt, clippy, check, tests, fences, locales, docs]" \
        not in gate_block:
    fail("pr-gate.yml: gate job must need every leg job")
for line in pr_gate.splitlines():
    stripped = line.strip()
    if stripped.startswith("#"):
        continue
    if "cargo build" in stripped:
        fail(f"pr-gate.yml: app build leg is forbidden: {stripped}")

# --- 2. wiring ---------------------------------------------------

for job, script in (("fences", "scripts/check-modules.sh"),
                    ("linux", "scripts/ci/gate.sh"),
                    ("feature-matrix", "scripts/ci/feature-matrix.sh"),
                    ("linux-arm", "scripts/ci/linux-deps.sh"),
                    ("linux-arm", "scripts/ci/gate.sh")):
    block = job_block(ci, job)
    if not block:
        fail(f"ci.yml: job {job} not found")
        continue
    if script not in block:
        fail(f"ci.yml: job {job} does not call {script}")

linux_block = job_block(ci, "linux")
for job in ("linux", "feature-matrix", "linux-arm"):
    block = job_block(ci, job)
    for line in block.splitlines():
        stripped = line.strip()
        if stripped.startswith("run: cargo"):
            fail(f"ci.yml: job {job} carries an inline cargo command: {stripped}")
    # Inline apt blocks are caught by looking for apt-get outside
    # a scripts/ci call line.
    for line in block.splitlines():
        if "apt-get" in line and "scripts/ci" not in line:
            fail(f"ci.yml: job {job} carries an inline apt-get line: {line.strip()}")

if build.count("scripts/ci/verify-binary-name.sh") != 3:
    fail("build.yml: expected the shared binary-name guard in "
         "all three build jobs")
if "scripts/ci/linux-deps.sh --release" not in build:
    fail("build.yml: Linux job does not call linux-deps.sh --release")
if "scripts/ci/package-linux.sh" not in build:
    fail("build.yml: Linux job does not call package-linux.sh")
if "scripts/ci/linux-deps.sh" not in nightly:
    fail("nightly.yml: Linux dependency step does not call linux-deps.sh")

# --- 3. script contents ------------------------------------------

gate = read("scripts/ci/gate.sh")
for cmd in ("cargo fmt --all -- --check",
            "cargo clippy --workspace --all-targets --all-features -- -D warnings",
            "cargo test --workspace",
            "cargo build --release -p app"):
    if cmd not in gate:
        fail(f"gate.sh: missing the ci.yml linux command: {cmd}")

fm = read("scripts/ci/feature-matrix.sh")
for cmd in ("cargo check -p backend\n",
            "cargo check -p backend --features calls",
            "cargo check -p backend --no-default-features",
            "cargo check -p store",
            "cargo clippy -p backend -p store --all-targets -- -D warnings"):
    if cmd.strip() not in fm:
        fail(f"feature-matrix.sh: missing command: {cmd.strip()}")

check_change = read("scripts/check_change.py")
known = gate + "\n" + fm


def cargo_legs_in(block_name):
    """The rendered cargo commands of one leg list in
    check_change.py, or None when the list is not found."""
    m = re.search(rf"^{block_name} = \[(.*?)^\]", check_change,
                  re.S | re.M)
    if m is None:
        return None
    legs = []
    for cmd in re.findall(r'"cargo",\s*((?:"[^"]+",?\s*)+)', m.group(1)):
        parts = [p.strip().strip('",') for p in cmd.split(",")]
        legs.append("cargo " + " ".join(p for p in parts if p))
    return legs


cargo_legs = cargo_legs_in("CARGO_LEGS")
if cargo_legs is None:
    fail("check_change.py: CARGO_LEGS list not found")
else:
    for rendered in sorted(set(cargo_legs)):
        if rendered not in known:
            fail("check_change.py runs a cargo leg CI does not "
                 f"know: {rendered}")

# The --platform cross-checks never run in CI (no cross target
# leg there), so the subset rule above cannot cover them. Freeze
# them to the documented set instead: gating camera legs for
# both cross targets, plus the report-only workspace leg whose
# known gap MODULES.md records.
PLATFORM_LEGS_EXPECTED = {
    "cargo check -p camera --target x86_64-pc-windows-gnu",
    "cargo check -p camera --target aarch64-apple-darwin",
}
PLATFORM_REPORT_LEGS_EXPECTED = {
    "cargo check --workspace --target x86_64-pc-windows-gnu",
}
for block_name, expected in (
        ("PLATFORM_LEGS", PLATFORM_LEGS_EXPECTED),
        ("PLATFORM_REPORT_LEGS", PLATFORM_REPORT_LEGS_EXPECTED)):
    legs = cargo_legs_in(block_name)
    if legs is None:
        fail(f"check_change.py: {block_name} list not found")
    elif set(legs) != expected:
        fail(f"check_change.py {block_name} drifted from the "
             f"documented platform set: {sorted(set(legs))} "
             f"!= {sorted(expected)}")

# --- 4. release shape ---------------------------------------------

assets = []
for line in read("scripts/ci/release-assets.txt").splitlines():
    line = line.strip()
    if line and not line.startswith("#"):
        assets.append(line)

release_block = job_block(build, "release")
sums = re.search(r"\(cd release && sha256sum (.*?)> SHA256SUMS\)",
                 release_block, re.S)
if not sums:
    fail("build.yml: release job sha256sum staging block not found")
else:
    listed = []
    for tok in sums.group(1).replace("\\\n", " ").split():
        tok = tok.strip('"')
        if tok.startswith("dict-licenses/"):
            listed.append(tok)
        elif tok == "install.sh" or tok.startswith("whatNext") or \
                tok.startswith("whatnext_"):
            listed.append(re.sub(r"\$\{TAG#v\}", "@VERSION@", tok))
    if listed != assets:
        fail("build.yml: SHA256SUMS order differs from "
             f"scripts/ci/release-assets.txt\n  workflow: {listed}\n  list:     {assets}")

# Both publish paths (create, and upload onto an existing
# release) publish the one assets array, so the array itself is
# the release creation argument list: its order must be the
# staged asset order plus the checksum file and its signature.
array = re.search(r"assets=\((.*?)\)", release_block, re.S)
if not array:
    fail("build.yml: release job assets array not found")
else:
    published = []
    for tok in array.group(1).replace("\\\n", " ").split():
        tok = tok.strip('"')
        if tok.startswith("release/"):
            published.append(
                re.sub(r"\$\{TAG#v\}", "@VERSION@", tok[len("release/"):]))
    expected = assets + ["SHA256SUMS", "SHA256SUMS.sig"]
    if published != expected:
        fail("build.yml: published asset order differs from "
             "scripts/ci/release-assets.txt plus SHA256SUMS "
             f"and SHA256SUMS.sig\n  workflow: {published}\n"
             f"  expected: {expected}")
for verb in ("gh release create", "gh release upload"):
    m = re.search(rf"{verb} .*?(?=\n\s*(?:fi|else)\b|\Z)",
                  release_block, re.S)
    if not m or '"${assets[@]}"' not in m.group(0):
        fail(f"build.yml: {verb} does not publish the assets array")

# --- 5. rehearsal safety ------------------------------------------

rehearsal = read("scripts/release-rehearsal.sh")
for line in rehearsal.splitlines():
    stripped = line.strip()
    if stripped.startswith("#"):
        continue
    for bad in ("gh release", "gh workflow", "git push", "git tag",
                "RELEASE_SIGNING_KEY"):
        if bad in stripped:
            fail(f"release-rehearsal.sh: forbidden content on a "
                 f"command line: {bad!r}")
if "genpkey -algorithm ED25519" not in rehearsal:
    fail("release-rehearsal.sh: throwaway key generation not found")

# --- 6. docs --------------------------------------------------------

contributing = read("CONTRIBUTING.md")
section4 = contributing.split("## 4. The checks", 1)[-1].split("## 5.", 1)[0]
for needle in ("scripts/ci/gate.sh", "scripts/ci/feature-matrix.sh",
               "scripts/check-modules.sh", "scripts/check-ci-parity.sh",
               ".github/workflows/pr-gate.yml", "docs/CI-PARITY.md"):
    if needle not in section4:
        fail(f"CONTRIBUTING.md section 4 does not name {needle}")
if not (ROOT / "docs" / "CI-PARITY.md").is_file():
    fail("docs/CI-PARITY.md is missing")

# --- intentional gaps (warnings) ----------------------------------

warn("ci.yml windows and macos jobs: clippy is informational "
     "(continue-on-error) until a control run proves those trees "
     "warning-clean; tests and release builds stay strict")
warn("ci.yml linux-arm and windows-arm jobs: no fmt or clippy "
     "leg; the x86_64 linux job owns those legs")
warn("fences --ratchet stays a local and pre-push gate: a manual "
     "workflow_dispatch run has no per-change base ref")
warn("scripts/ci/package-windows.ps1 mirrors build.yml but is "
     "not called by it yet (no Windows runner to prove the move)")
warn("build.yml macOS signing and notarizing steps stay inline: "
     "they are bound to runner secrets and the macOS runner")
warn("build.yml release job staging stays inline in the "
     "workflow: the parity checker compares its asset order "
     "against scripts/ci/release-assets.txt on every run")
warn("check_change.py --platform cross-check legs are "
     "local-only: CI runs no windows-gnu or darwin cross "
     "target leg, so the parity checker freezes the leg set "
     "instead of subset-checking it against the gate scripts")

for msg in warnings:
    print(f"warning (intentional gap): {msg}")
if failures:
    for msg in failures:
        print(f"PARITY FAILURE: {msg}")
    print(f"ci parity: {len(failures)} failure(s)")
    sys.exit(1)
print("ci parity: ok (local gate and CI run the same commands; "
      "triggers unchanged; release shape matches)")
