#!/usr/bin/env python3
"""CI parity checker: proves the workflows and the local gate
are the same thing, mechanically.

Checks, all derived from the files themselves:

  1. Triggers. ci.yml runs the fast affected-packages gate on
     pull requests to staging and main and on pushes to
     staging, and the full multi-platform matrix on pushes to
     main and v* tags and on workflow_dispatch, with docs-only
     branch pushes skipped by path filter and superseded pull
     request and branch runs cancelled;
     build.yml triggers are exactly push of v* tags and
     workflow_dispatch with a required tag input, so the
     release app builds only from a version tag. There is no
     nightly workflow. Any widening fails here before it can
     ship quietly.
  2. Wiring. The ci.yml fmt job runs the gate script's format
     leg verbatim; clippy (with the check leg inside it) and
     tests run the same legs scoped to the affected packages
     the changes job selects, and skip docs-only changes; the
     static, feature-matrix, and linux-arm jobs call the
     shared scripts, and the full-suite jobs (feature matrix
     and the platform test jobs) never run on a pull request
     or a staging push.
     The gate job needs every leg.
     No ci.yml job builds the release app and no leg is
     informational (continue-on-error).
     build.yml calls the shared binary-name guard in all three
     build jobs, the shared Linux deps script in its Linux job,
     and the shared Linux packaging script there.
  3. Script contents. gate.sh carries the workspace form of
     the ci.yml fmt, clippy, check, and tests legs;
     feature-matrix.sh carries the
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
  6. Docs. CONTRIBUTING.md section 4 names the shared scripts.

Known intentional gaps are printed as warnings, not failures:
the ARM CI jobs run no fmt, check, or clippy leg (the x86_64
fmt, check, and clippy jobs own those legs), the Windows
packaging script is a
documented mirror that build.yml does not call yet, and the
macOS signing steps stay inline because they are bound to
runner secrets.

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
build = read(".github/workflows/build.yml")
if (ROOT / ".github/workflows/nightly.yml").is_file():
    fail("nightly.yml exists again (the release app builds only "
         "from a version tag; there is no nightly channel)")
if (ROOT / ".github/workflows/pr-gate.yml").is_file():
    fail("pr-gate.yml exists again (its legs live in ci.yml; "
         "there is one CI workflow)")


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


trig = trigger_block(ci)
for needle in ("pull_request:", "push:",
               "branches: [main, staging]",
               'tags: ["v*"]', "paths-ignore:",
               "workflow_dispatch:"):
    if trig.count("branches: [main, staging]") != 2:
        fail("ci.yml: pull requests and pushes must both "
             "target exactly main and staging")
        break
    if needle not in trig:
        fail(f"ci.yml: expected trigger content missing: {needle!r}")
for bad in ("schedule:", "nightly", "beta"):
    if bad in trig:
        fail(f"ci.yml: unexpected trigger content {bad!r} "
             f"(must stay pull requests to staging and main, "
             f"pushes to staging, main, and v* tags, and "
             f"workflow_dispatch)")
if "cancel-in-progress:" not in ci:
    fail("ci.yml: superseded runs must cancel in progress")

trig = trigger_block(build)
for needle in ("push:", 'tags: ["v*"]',
               "workflow_dispatch:", "tag:"):
    if needle not in trig:
        fail(f"build.yml: expected trigger content missing: {needle!r}")
for bad in ("branches:", "pull_request", "schedule:",
            "nightly", "beta", "staging"):
    if bad in trig:
        fail(f"build.yml: unexpected trigger content {bad!r} "
             "(must stay v* tags + workflow_dispatch naming a tag)")

if "continue-on-error" in ci:
    fail("ci.yml: a leg is informational (continue-on-error); "
         "every PR leg is required")
if "cargo build --release" in ci:
    fail("ci.yml: builds the release app; that happens only "
         "from a version tag in build.yml")

for job, cmd in (("changes", "scripts/ci/affected-packages.py"),
                 ("fmt", "cargo fmt --all -- --check"),
                 ("clippy", "cargo clippy --locked $PACKAGES --all-targets "
                            "--all-features -- -D warnings"),
                 ("clippy", "cargo check --locked $PACKAGES --all-targets"),
                 ("tests", "cargo test --locked $PACKAGES"),
                 ("static", "scripts/check-change.sh --fences-only"),
                 ("static", "scripts/check-commits.sh"),
                 ("static", "scripts/check-locales.sh"),
                 ("static", "scripts/check-docs.sh"),
                 ("static", "scripts/check-version.sh"),
                 ("static", "scripts/check-icons.sh"),
                 ("static", "scripts/check-no-evidence.sh"),
                 ("static", "packaging/debian/test-deb-version.sh"),
                 ("static", "scripts/ci/test-affected-packages.py"),
                 ("static", "scripts/check-ci-parity.sh")):
    block = job_block(ci, job)
    if not block:
        fail(f"ci.yml: job {job} not found")
    elif cmd not in block:
        fail(f"ci.yml: job {job} does not run {cmd}")
for job in ("clippy", "tests"):
    if "scripts/ci/linux-deps.sh" not in job_block(ci, job):
        fail(f"ci.yml: job {job} does not call linux-deps.sh")
for job in ("fmt", "clippy", "tests"):
    if "needs.changes.outputs.code == 'true'" \
            not in job_block(ci, job):
        fail(f"ci.yml: job {job} must skip docs-only changes")
for job in ("feature-matrix", "windows", "macos",
            "linux-arm", "windows-arm"):
    if ("if: github.event_name != 'pull_request' "
            "&& github.ref != 'refs/heads/staging'") \
            not in job_block(ci, job):
        fail(f"ci.yml: full-suite job {job} must not run on "
             f"pull requests or staging pushes")
gate_block = job_block(ci, "gate")
for leg in ("changes", "static", "fmt", "clippy", "tests",
            "feature-matrix", "windows", "macos",
            "linux-arm", "windows-arm"):
    if leg not in gate_block:
        fail(f"ci.yml: gate job does not need the {leg} leg")

# --- 2. wiring ---------------------------------------------------

for job, script in (("static", "scripts/check-change.sh"),
                    ("static", "scripts/check-commits.sh"),
                 ("static", "scripts/check-locales.sh"),
                    ("static", "scripts/check-docs.sh"),
                    ("static", "scripts/check-version.sh"),
                    ("static", "scripts/check-icons.sh"),
                    ("static", "scripts/check-no-evidence.sh"),
                    ("static", "scripts/check-ci-parity.sh"),
                    ("feature-matrix", "scripts/ci/feature-matrix.sh"),
                    ("linux-arm", "scripts/ci/linux-deps.sh"),
                    ("linux-arm", "scripts/ci/gate.sh")):
    block = job_block(ci, job)
    if not block:
        fail(f"ci.yml: job {job} not found")
        continue
    if script not in block:
        fail(f"ci.yml: job {job} does not call {script}")

for job in ("feature-matrix", "linux-arm"):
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

# Every job in both workflows carries a timeout, so a hung
# runner cannot burn the full default job limit, and the
# build jobs wait for the tag validation job.
for label, text in (("ci.yml", ci), ("build.yml", build)):
    jobs = re.findall(r"^  ([A-Za-z0-9_-]+):\s*$",
                      text.split("\njobs:\n", 1)[-1], re.M)
    for job in jobs:
        if "timeout-minutes:" not in job_block(text, job):
            fail(f"{label}: job {job} has no timeout-minutes")
for job in ("linux-x86_64", "windows-x86_64", "macos-arm64"):
    if "needs: validate" not in job_block(build, job):
        fail(f"build.yml: job {job} does not need validate")
if "scripts/check-version.sh" not in job_block(build, "validate"):
    fail("build.yml: validate job does not run check-version.sh")
if "queue: max" not in build:
    fail("build.yml: same-tag runs must queue, not race")

if build.count("scripts/ci/verify-binary-name.sh") != 3:
    fail("build.yml: expected the shared binary-name guard in "
         "all three build jobs")
if "scripts/ci/linux-deps.sh --release" not in build:
    fail("build.yml: Linux job does not call linux-deps.sh --release")
if "scripts/ci/package-linux.sh" not in build:
    fail("build.yml: Linux job does not call package-linux.sh")

# --- 3. script contents ------------------------------------------

gate = read("scripts/ci/gate.sh")
for cmd in ("cargo fmt --all -- --check",
            "cargo check --locked --workspace --all-targets",
            "cargo clippy --locked --workspace --all-targets --all-features -- -D warnings",
            "cargo test --locked --workspace",
            "cargo build --locked --release -p app"):
    if cmd not in gate:
        fail(f"gate.sh: missing the ci.yml leg command: {cmd}")

fm = read("scripts/ci/feature-matrix.sh")
for cmd in ("cargo check --locked -p backend\n",
            "cargo check --locked -p backend --features calls",
            "cargo check --locked -p backend --no-default-features",
            "cargo check --locked -p store",
            "cargo clippy --locked -p backend -p store --all-targets -- -D warnings"):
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
               ".github/workflows/ci.yml"):
    if needle not in section4:
        fail(f"CONTRIBUTING.md section 4 does not name {needle}")

# --- intentional gaps (warnings) ----------------------------------

warn("ci.yml linux-arm and windows-arm jobs: no fmt, check, or "
     "clippy leg; the x86_64 fmt, check, and clippy jobs own those legs")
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
      "staging triggers hold; release shape matches)")
