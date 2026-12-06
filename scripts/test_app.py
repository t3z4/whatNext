#!/usr/bin/env python3
"""Workspace test runner for the whatNext gate (DX-01).

`cargo test --workspace` runs the whole app suite in one process per
test binary. On constrained venues (the worker boxes cap
`pids.max` at 512) that shape starves threads and produces a
venue-shaped failure population that says nothing about the tree.
The gate records therefore prove the app suite a different way, and
this runner makes that method a repo command instead of tribal
knowledge:

  1. The non-app suites run directly. They are stable and have
     no venue population. One subtlety: a plain workspace run
     unifies in the features the app crate enables, so the
     runner runs `backend` on its own with `--features calls`
     and `core` on its own with `--features keyring-store`,
     then the remaining non-app crates with `--exclude app
     --exclude backend --exclude core`. Anything less silently
     drops the feature-gated tests of those two crates from
     the total (28 backend calls tests, 3 core keyring tests
     on the tree this runner landed on).
  2. The app suite runs in fresh-process chunks of `--exact` test
     names taken from `cargo test -p app -- --list`, so a chunk's
     thread demand stays far below the venue cap.
  3. Every failed app name is re-run alone (single isolation). The
     runner classifies it as:
       - known baseline: on the recorded baseline list below,
       - suspected flake: on the recorded flake list below,
       - venue population: failed in its chunk, passes in isolation,
       - real failure: everything else.
  4. The sorted app inventory and its SHA-256 are printed, so two
     runs (or two refs) can be reconciled by name, not by count.

The runner never hides a failure. The exit code is 0 only when the
sole failures are known-baseline names. A suspected flake fails the
run: it must be confirmed or cleared by a control run of the same
name on the unmodified base tree, never silently passed. Venue
population and real failures also fail the run; the classification
says where to look, it does not excuse the result.

The baseline and flake lists below mirror docs/TESTING.md, which is
the canonical record. The baseline list may only shrink, and only
by a named commit that fixes or root-causes the entry.

Usage:
  test_app.py                      chunked workspace run (the gate)
  test_app.py --chunk-size N       app chunk size (default 50)
  test_app.py --threads N          pass --test-threads N to cargo
  test_app.py --plain              one plain
                                   `cargo test --workspace
                                   --no-fail-fast` pass, classified
                                   the same way (no chunking, no
                                   isolation); useful as a control
  test_app.py --inventory          print the sorted app inventory
                                   and its SHA-256, then exit
  test_app.py --inventory-out F    also write the app inventory to F
  test_app.py --inventory-diff F   diff the current app inventory
                                   against a saved one (for example
                                   one written at another ref) and
                                   exit nonzero on any difference

Exit code 0 means: every suite ran, and no failure outside the
known baseline was seen. Anything else exits 1.
"""

import argparse
import hashlib
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Recorded baseline failure family (docs/TESTING.md). These two app
# tests fail identically on the unmodified base tree; they are
# pre-existing venue failures, not regressions. Shrink-only: an
# entry leaves this list only in the commit that fixes or
# root-causes it.
BASELINE_FAILURES = (
    "live::events::chat_state_routing_tests::"
    "found_channel_card_truncates_a_long_name_before_the_verified_badge",
    "rich_ui::pickers::tests::demo_sticker_files_as_a_sticker_bubble",
)

# Known environmental flake (docs/TESTING.md). This test reads the
# machine's ambient settings file, so on some boxes it fails
# identically on the unmodified base tree. A failure here is
# reported as a suspected flake and still fails the run: only a
# control run on the base tree can clear it.
KNOWN_FLAKES = (
    "state::tests::theme_choice_round_trips_through_the_settings_document",
)

RESULT_RE = re.compile(
    r"test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; "
    r"(\d+) ignored; (\d+) measured; (\d+) filtered out"
)
FAILED_RE = re.compile(r"^test (\S+) \.\.\. FAILED$", re.M)
LIST_RE = re.compile(r"^(\S+): test$", re.M)


def pids_max():
    """The venue's pids cap, when the cgroup file is readable."""
    for cand in (
        "/sys/fs/cgroup/pids.max",
        "/sys/fs/cgroup/pids/pids.max",
    ):
        try:
            value = Path(cand).read_text().strip()
        except OSError:
            continue
        if value:
            return f"{value} ({cand})"
    return "not readable"


def head_sha():
    res = subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    return res.stdout.strip() if res.returncode == 0 else "unknown"


def run_cargo(args, label):
    """Run one cargo command, echoing a one-line label.

    Returns (returncode, stdout+stderr text). Output is captured so
    the runner can print its own report; on a compile error the
    tail of the output is shown so the failure is diagnosable.
    """
    print(f"  $ cargo {' '.join(args)}")
    res = subprocess.run(
        ["cargo", *args],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    out = res.stdout + res.stderr
    if res.returncode != 0 and not RESULT_RE.search(out):
        tail = "\n".join(out.splitlines()[-30:])
        print(f"  cargo {label} failed with no test results:\n{tail}")
    return res.returncode, out


def totals_from(out):
    passed = failed = ignored = 0
    for m in RESULT_RE.finditer(out):
        passed += int(m.group(1))
        failed += int(m.group(2))
        ignored += int(m.group(3))
    return passed, failed, ignored


def app_inventory():
    """Sorted unique app test names from `cargo test -p app -- --list`."""
    res = subprocess.run(
        ["cargo", "test", "-p", "app", "--", "--list"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        print("test runner: could not list the app tests:")
        print("\n".join((res.stdout + res.stderr).splitlines()[-30:]))
        return None
    return sorted(set(LIST_RE.findall(res.stdout)))


def inventory_hash(names):
    return hashlib.sha256(("\n".join(names) + "\n").encode()).hexdigest()


def classify(name, isolated_pass):
    if name in BASELINE_FAILURES:
        return "known baseline"
    if name in KNOWN_FLAKES:
        return "suspected flake (needs a base control run)"
    if isolated_pass:
        return "venue population (passes in isolation)"
    return "real failure"


def classify_plain(name):
    """Classification without an isolation result (--plain mode)."""
    if name in BASELINE_FAILURES:
        return "known baseline"
    if name in KNOWN_FLAKES:
        return "suspected flake (needs a base control run)"
    return "unclassified failure (no isolation in --plain mode)"


def failure_details(out, names, cap=25):
    """The panic block libtest prints for each failed name.

    Extracted from the `failures:` section of one cargo run so a
    classified failure list is diagnosable without re-running.
    """
    blocks = []
    for name in names:
        marker = f"---- {name} stdout ----"
        idx = out.find(marker)
        if idx < 0:
            continue
        lines = out[idx:].splitlines()[1:]
        kept = []
        for line in lines:
            if line.startswith("---- ") or line == "failures:":
                break
            kept.append(line)
            if len(kept) >= cap:
                kept.append("  ... (truncated)")
                break
        blocks.append(f"  ---- {name} ----\n" + "\n".join(kept))
    return blocks


def report_failures(failures):
    """Print the classified failure list; return the exit code."""
    if not failures:
        print("failures: none")
        return 0
    print("failures, classified:")
    worst = 0
    for name, kind in failures:
        print(f"  [{kind}] {name}")
        if kind != "known baseline":
            worst = 1
    return worst


def run_plain(args):
    extra = []
    if args.threads:
        extra = ["--", "--test-threads", str(args.threads)]
    rc, out = run_cargo(
        ["test", "--workspace", "--no-fail-fast", *extra], "test --workspace"
    )
    passed, failed, ignored = totals_from(out)
    print(
        f"workspace totals: {passed} passed; {failed} failed; "
        f"{ignored} ignored"
    )
    if rc != 0 and failed == 0:
        print("test runner: cargo failed without test failures (see above)")
        return 1
    failures = [(n, classify_plain(n)) for n in sorted(set(FAILED_RE.findall(out)))]
    return report_failures(failures)


def run_chunked(args):
    # 1. Non-app suites, directly. `backend` runs with the
    # `calls` feature the app crate unifies into a plain
    # workspace run; the rest run as one excluded pass.
    print("non-app suites:")
    extra = []
    if args.threads:
        extra = ["--", "--test-threads", str(args.threads)]
    na_passed = na_failed = na_ignored = 0
    failures = []
    hard_error = False
    for cmd in (
        ["test", "-p", "backend", "--features", "calls", "--no-fail-fast"],
        ["test", "-p", "core", "--features", "keyring-store", "--no-fail-fast"],
        [
            "test",
            "--workspace",
            "--exclude",
            "app",
            "--exclude",
            "backend",
            "--exclude",
            "core",
            "--no-fail-fast",
        ],
    ):
        rc, out = run_cargo([*cmd, *extra], "test (non-app)")
        p, f, ig = totals_from(out)
        na_passed += p
        na_failed += f
        na_ignored += ig
        if rc != 0 and f == 0:
            hard_error = True
        names = sorted(set(FAILED_RE.findall(out)))
        for name in names:
            failures.append((name, classify_plain(name)))
        for block in failure_details(out, names):
            print(block)
    print(
        f"  non-app totals: {na_passed} passed; {na_failed} failed; "
        f"{na_ignored} ignored"
    )

    # 2. App inventory.
    names = app_inventory()
    if names is None:
        return 1
    digest = inventory_hash(names)
    print(f"app inventory: {len(names)} tests, sha256 {digest}")
    if args.inventory_out:
        Path(args.inventory_out).write_text("\n".join(names) + "\n")
        print(f"app inventory written to {args.inventory_out}")

    # 3. App suite in fresh-process chunks.
    print(f"app suite in chunks of {args.chunk_size}:")
    app_passed = app_failed = app_ignored = 0
    app_failed_names = []
    chunks = [
        names[i : i + args.chunk_size]
        for i in range(0, len(names), args.chunk_size)
    ]
    for idx, chunk in enumerate(chunks, 1):
        cmd = ["test", "-p", "app", "--", "--exact", *chunk]
        if args.threads:
            cmd += ["--test-threads", str(args.threads)]
        rc, out = run_cargo(cmd, f"app chunk {idx}")
        p, f, ig = totals_from(out)
        app_passed += p
        app_failed += f
        app_ignored += ig
        got = sorted(set(FAILED_RE.findall(out)))
        app_failed_names += got
        if rc != 0 and f == 0:
            hard_error = True
        print(
            f"  chunk {idx}/{len(chunks)}: {p} passed; {f} failed; "
            f"{ig} ignored"
        )
        for block in failure_details(out, got):
            print(block)
    print(
        f"  app totals: {app_passed} passed; {app_failed} failed; "
        f"{app_ignored} ignored"
    )

    # 4. Isolation re-runs for every failed app name.
    for name in sorted(set(app_failed_names)):
        iso_rc, iso_out = run_cargo(
            ["test", "-p", "app", "--", "--exact", name], "isolation"
        )
        iso_passed, iso_failed, _ = totals_from(iso_out)
        isolated_pass = iso_rc == 0 and iso_failed == 0 and iso_passed >= 1
        print(
            f"  isolation {name}: "
            f"{iso_passed} passed; {iso_failed} failed"
        )
        failures.append((name, classify(name, isolated_pass)))

    print(
        f"workspace totals: {na_passed + app_passed} passed; "
        f"{na_failed + app_failed} failed; "
        f"{na_ignored + app_ignored} ignored"
    )
    if hard_error:
        print("test runner: a cargo invocation failed without test results")
        return 1
    return report_failures(sorted(failures))


def main(argv):
    parser = argparse.ArgumentParser(
        prog="test-app.sh",
        description="Chunked, classifying workspace test runner (DX-01).",
    )
    parser.add_argument("--chunk-size", type=int, default=50)
    parser.add_argument("--threads", type=int, default=None)
    parser.add_argument("--plain", action="store_true")
    parser.add_argument("--inventory", action="store_true")
    parser.add_argument("--inventory-out", default=None)
    parser.add_argument("--inventory-diff", default=None)
    args = parser.parse_args(argv)
    if not 1 <= args.chunk_size <= 1000:
        print("test runner: --chunk-size must be between 1 and 1000")
        return 2

    print("whatNext test runner (scripts/test-app.sh)")
    print(f"  tree: {head_sha()}")
    print(f"  pids.max: {pids_max()}")

    if args.inventory or args.inventory_diff:
        names = app_inventory()
        if names is None:
            return 1
        digest = inventory_hash(names)
        print(f"app inventory: {len(names)} tests, sha256 {digest}")
        for name in names:
            print(name)
        if args.inventory_out:
            Path(args.inventory_out).write_text("\n".join(names) + "\n")
            print(f"app inventory written to {args.inventory_out}")
        if args.inventory_diff:
            saved = Path(args.inventory_diff).read_text().splitlines()
            saved = sorted(n.strip() for n in saved if n.strip())
            only_now = sorted(set(names) - set(saved))
            only_saved = sorted(set(saved) - set(names))
            if not only_now and not only_saved:
                print("inventory diff: identical")
                return 0
            print("inventory diff: DIFFERENT")
            for name in only_now:
                print(f"  + {name}")
            for name in only_saved:
                print(f"  - {name}")
            return 1
        return 0

    if args.plain:
        return run_plain(args)
    return run_chunked(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
