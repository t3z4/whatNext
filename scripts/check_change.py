#!/usr/bin/env python3
"""Change preflight: the module fences and the CI cargo legs,
run locally against a change's own merge-base before merge.

This wraps the project gate for one change; it adds no rules and
weakens none. The fences themselves live in check_modules.py, the
cargo legs mirror the fences, linux, and feature-matrix jobs in
.github/workflows/ci.yml.

Modes:

  check_change.py                 change mode when HEAD has a
                                  merge-base distinct from itself
                                  (the base is the merge-base with
                                  main, or --base <ref>): every
                                  leg runs on the candidate tree
                                  and on the base tree, and only
                                  violations the change itself
                                  introduces (new keys, worsened
                                  measurements, ratchet loosening,
                                  new cargo error signatures) fail
                                  the run. Violations inherited
                                  from the base are listed in full
                                  and reported as inherited drift.
                                  When HEAD is the base (a clean
                                  main checkout, no change to
                                  isolate), the run falls back to
                                  full mode.
  check_change.py --base <ref>    change mode against <ref>.
  check_change.py --full          full mode: every leg runs on
                                  this tree only and any failure
                                  fails the run. This is the local
                                  mirror of the CI jobs.
  check_change.py --fences-only   skip the cargo legs (seconds).
  check_change.py --headroom      also print the fence headroom
                                  report (check_modules.py
                                  --headroom) for the candidate.
  check_change.py --platform      also run the platform seam
                                  cross-check legs (MODULES.md,
                                  "Platform seam") on the
                                  candidate tree: the camera
                                  crate for the Windows GNU and
                                  macOS targets, which gate the
                                  run, plus the workspace
                                  Windows GNU cross-check, which
                                  is report-only while the
                                  full-app Windows compile gap
                                  (sqlcipher/OpenSSL, owned by
                                  the platform program) stands.
                                  The cross targets must be
                                  installed (rustup target add
                                  x86_64-pc-windows-gnu
                                  aarch64-apple-darwin).

Exit code 0 means the preflight passes, 1 means it found failures
attributable to this tree (full mode) or to this change (change
mode), 2 means the preflight itself could not run.

Nothing here edits the manifest or any ceiling: remediation is
printed by the fences, the developer edits.
"""

import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FENCES = ROOT / "scripts" / "check_modules.py"

CARGO_LEGS = [
    ("clippy workspace (workspace lint table)",
     ["cargo", "clippy", "--locked", "--workspace", "--all-targets",
      "--all-features", "--", "-D", "warnings"]),
    ("backend, default features (standalone resolve)",
     ["cargo", "check", "--locked", "-p", "backend"]),
    ("backend, calls feature",
     ["cargo", "check", "--locked", "-p", "backend", "--features", "calls"]),
    ("backend, no default features (fake backend only)",
     ["cargo", "check", "--locked", "-p", "backend", "--no-default-features"]),
    ("store (standalone resolve)",
     ["cargo", "check", "--locked", "-p", "store"]),
    ("clippy on the standalone resolves",
     ["cargo", "clippy", "--locked", "-p", "backend", "-p", "store",
      "--all-targets", "--", "-D", "warnings"]),
]

# The platform seam cross-checks (MODULES.md, "Platform seam"):
# one module per platform behind a small contract, so the seam
# crates are the ones that must compile for every platform.
# These legs gate the run when --platform is passed.
PLATFORM_LEGS = [
    ("platform check: camera for x86_64-pc-windows-gnu",
     ["cargo", "check", "-p", "camera",
      "--target", "x86_64-pc-windows-gnu"]),
    ("platform check: camera for aarch64-apple-darwin",
     ["cargo", "check", "-p", "camera",
      "--target", "aarch64-apple-darwin"]),
]

# Report-only: the full workspace does not cross-check for
# Windows yet (the sqlcipher/OpenSSL compile gap owned by the
# platform program). The leg runs and prints its status and
# error signatures so the gap stays visible; it never fails
# the preflight. When the platform program closes the gap,
# this leg moves to PLATFORM_LEGS and starts gating.
PLATFORM_REPORT_LEGS = [
    ("platform check: workspace for x86_64-pc-windows-gnu "
     "(known gap, report only)",
     ["cargo", "check", "--workspace",
      "--target", "x86_64-pc-windows-gnu"]),
]

ERROR_LINE = re.compile(r"^(error(\[|:)|could not compile|warning: unused)")


def run(cmd, cwd):
    started = time.monotonic()
    res = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    return res, time.monotonic() - started


def git(*args, cwd=ROOT):
    res = subprocess.run(
        ["git", *args], cwd=cwd, capture_output=True, text=True
    )
    if res.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {res.stderr.strip()}")
    return res.stdout.strip()


def fence_lines(tree, ratchet_ref=None):
    """Violation lines of the fences on one tree, using THIS
    tree's check_modules.py copied into the target tree so both
    sides speak the same message text."""
    script = Path(tree) / "scripts" / "check_modules.py"
    if Path(tree).resolve() != ROOT:
        shutil.copyfile(FENCES, script)
    cmd = [sys.executable, str(script)]
    if ratchet_ref:
        cmd += ["--ratchet", ratchet_ref]
    res, elapsed = run(cmd, tree)
    lines = []
    for line in res.stdout.splitlines():
        line = line.strip()
        if line.startswith("- "):
            lines.append(line[2:])
    return lines, res.returncode, elapsed


def violation_key(line):
    """A stable identity for a violation, with measurements
    stripped, plus the measurement tuple for worsening checks."""
    numbers = tuple(int(n) for n in re.findall(r"\d+", line))
    key = re.sub(r"\d+", "#", line)
    return key, numbers


def diff_violations(candidate, base):
    """(new, worsened) candidate violations versus the base set.
    A violation is worsened when the same key exists at the base
    but its first measurement (the size) grew."""
    base_map = {}
    for line in base:
        key, numbers = violation_key(line)
        base_map.setdefault(key, numbers)
    new, worsened = [], []
    for line in candidate:
        key, numbers = violation_key(line)
        if key not in base_map:
            new.append(line)
        elif numbers and base_map[key] and numbers[0] > base_map[key][0]:
            worsened.append(line)
    return new, worsened


def cargo_error_signatures(output, tree):
    sigs = set()
    for line in output.splitlines():
        line = line.strip()
        if ERROR_LINE.match(line):
            sigs.add(line.replace(str(tree), "<tree>"))
    return sigs


def cargo_legs(tree):
    """Run every cargo leg on one tree; return {name: (exit, sigs,
    elapsed)}."""
    results = {}
    for name, cmd in CARGO_LEGS:
        res, elapsed = run(cmd, tree)
        combined = res.stdout + "\n" + res.stderr
        results[name] = (
            res.returncode,
            cargo_error_signatures(combined, tree),
            elapsed,
        )
    return results


def resolve_base(explicit):
    if explicit:
        return git("rev-parse", "--verify", f"{explicit}^{{commit}}")
    head = git("rev-parse", "HEAD")
    for ref in ("main", "origin/main"):
        try:
            base = git("merge-base", "HEAD", ref)
        except RuntimeError:
            continue
        if base != head:
            return base
    return None


def main(argv):
    explicit_base = None
    fences_only = "--fences-only" in argv
    full_mode = "--full" in argv
    want_headroom = "--headroom" in argv
    want_platform = "--platform" in argv
    for idx, arg in enumerate(argv):
        if arg == "--base" and idx + 1 < len(argv):
            explicit_base = argv[idx + 1]
    try:
        head = git("rev-parse", "HEAD")
        base = None if full_mode else resolve_base(explicit_base)
    except RuntimeError as exc:
        print(f"preflight: {exc}")
        return 2
    change_mode = base is not None and (explicit_base is not None or base != head)
    total_started = time.monotonic()
    failed = False

    print("whatNext change preflight (scripts/check-change.sh)")
    print(f"  tree: {head}")
    if change_mode:
        print(f"  base: {base} (change mode: only violations this "
              "change introduces can fail the run; inherited drift "
              "is reported, not hidden)")
    else:
        print("  base: none (full mode: every leg gates this tree)")

    base_tree = None
    worktree_dir = None
    try:
        if change_mode:
            worktree_dir = tempfile.mkdtemp(prefix="whatnext-preflight-")
            base_tree = Path(worktree_dir) / "base"
            git("worktree", "add", "--detach", str(base_tree), base)

        cand_lines, cand_code, cand_elapsed = fence_lines(
            ROOT, ratchet_ref=base if change_mode else None
        )
        ratchet_lines = [l for l in cand_lines if l.startswith("RATCHET")]
        cand_fences = [l for l in cand_lines if not l.startswith("RATCHET")]
        print(f"fences on this tree: {len(cand_fences)} violation(s) "
              f"({cand_elapsed:.1f}s)")
        if change_mode:
            base_lines, _, base_elapsed = fence_lines(base_tree)
            base_fences = [l for l in base_lines
                           if not l.startswith("RATCHET")]
            new, worsened = diff_violations(cand_fences, base_fences)
            print(f"fences on the base: {len(base_fences)} "
                  f"violation(s) ({base_elapsed:.1f}s)")
            print(f"inherited from the base (reported, not caused "
                  f"by this change): {len(cand_fences) - len(new) - len(worsened)}")
            for line in base_fences:
                print(f"  inherited: {line}")
            if new:
                failed = True
                print("NEW fence violations introduced by this change:")
                for line in new:
                    print(f"  - {line}")
            if worsened:
                failed = True
                print("WORSENED fence violations (grew past the base):")
                for line in worsened:
                    print(f"  - {line}")
            if ratchet_lines:
                failed = True
                print("RATCHET violations versus the base:")
                for line in ratchet_lines:
                    print(f"  - {line}")
            if not (new or worsened or ratchet_lines):
                print("fences: no new, worsened, or ratchet "
                      "violations from this change")
        else:
            if cand_code != 0:
                failed = True
                print("MODULE FENCES FAILED on this tree:")
                for line in cand_lines:
                    print(f"  - {line}")
            else:
                print("fences: all checks pass")

        if want_headroom:
            res, _ = run([sys.executable, str(FENCES), "--headroom"], ROOT)
            print(res.stdout, end="")

        if want_platform and shutil.which("cargo") is not None:
            for name, cmd in PLATFORM_LEGS:
                res, elapsed = run(cmd, ROOT)
                combined = res.stdout + "\n" + res.stderr
                if res.returncode != 0:
                    failed = True
                    print(f"cargo leg {name}: FAIL ({elapsed:.1f}s)")
                    for sig in sorted(
                            cargo_error_signatures(combined, ROOT)):
                        print(f"  platform error: {sig}")
                else:
                    print(f"cargo leg {name}: pass ({elapsed:.1f}s)")
            for name, cmd in PLATFORM_REPORT_LEGS:
                res, elapsed = run(cmd, ROOT)
                combined = res.stdout + "\n" + res.stderr
                status = "pass" if res.returncode == 0 else \
                    "FAIL (report only, known gap)"
                print(f"cargo leg {name}: {status} ({elapsed:.1f}s)")
                if res.returncode != 0:
                    for sig in sorted(
                            cargo_error_signatures(combined, ROOT))[:5]:
                        print(f"  platform error: {sig}")
        elif want_platform:
            print("platform legs: skipped (cargo is not on "
                  "PATH); run the platform legs on a box with "
                  "the cross targets installed before merge")

        if fences_only:
            print("cargo legs: skipped (--fences-only)")
        elif shutil.which("cargo") is None:
            print("cargo legs: skipped (cargo not found on PATH); "
                  "run the full preflight on a box with a Rust "
                  "toolchain before merge")
        else:
            cand_results = cargo_legs(ROOT)
            base_results = cargo_legs(base_tree) if change_mode else {}
            for name, _cmd in CARGO_LEGS:
                code, sigs, elapsed = cand_results[name]
                status = "pass" if code == 0 else "FAIL"
                extra = ""
                if change_mode:
                    bcode, bsigs, belapsed = base_results[name]
                    new_sigs = sigs - bsigs
                    if code != 0 and not new_sigs:
                        status = "FAIL (inherited from the base)"
                        extra = f"; base leg also fails ({belapsed:.1f}s)"
                    elif new_sigs:
                        status = "FAIL (new errors from this change)"
                        failed = True
                        for sig in sorted(new_sigs):
                            print(f"  new cargo error: {sig}")
                    elif code != 0:
                        failed = True
                    extra += ""
                elif code != 0:
                    failed = True
                print(f"cargo leg {name}: {status} ({elapsed:.1f}s){extra}")
    finally:
        if base_tree is not None:
            subprocess.run(
                ["git", "worktree", "remove", "--force", str(base_tree)],
                cwd=ROOT, capture_output=True, text=True,
            )
            shutil.rmtree(worktree_dir, ignore_errors=True)
            subprocess.run(
                ["git", "worktree", "prune"], cwd=ROOT,
                capture_output=True, text=True,
            )

    total = time.monotonic() - total_started
    print(f"preflight verdict: {'FAIL' if failed else 'PASS'} "
          f"({total:.1f}s total)")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
