#!/usr/bin/env python3
"""Nextest test shard for the whatNext gate (scripts/gate_orchestrate.py).

Partitioning: --partition i/n runs this box's slice of every scope.
Nextest hash partitioning assigns each test to exactly one of the n
partitions deterministically, so the union of the partitions is the
whole suite and no test runs twice or not at all; the driver fails
the test step closed if any partition is missing or unrecorded.
Doctest scopes (nextest skips doctests) are dealt round-robin to
partitions by scope index, same union property. With n=1 this is
exactly the original single-box test shard.

Mirrors scripts/test_app.py's structure and adjudication, but runs
the suites with cargo nextest (one process per test) instead of
chunked cargo test:

  1. Non-app suites with the same feature flags (backend+calls,
     core+keyring-store, rest of workspace minus app/backend/core),
     plus doctests for those three scopes (nextest skips doctests).
  2. The app suite with nextest (every test in its own process,
     which is exactly the isolation the old chunked runner buys
     with fresh-process chunks of 50).
  3. Every failed app name is re-run alone in isolation
     (cargo test --exact, the same isolation the old runner uses)
     and classified: known baseline / suspected flake / venue
     population / real failure. Non-app failures are classified
     without isolation, exactly like the old runner.

Exit 0 only when the sole failures are known-baseline names.
Prints the same totals format as test_app.py so a gate run on the
same tip reconciles by count, not by trust.

Run from the repo root (the shard script cds there first).
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

# Repo root is passed as argv[1] by the shard script (the classifier
# lives in $HOME on the box, not in the repo).
ROOT = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path.cwd()
PARTITION = (1, 1)
for _arg in sys.argv[2:]:
    if _arg.startswith("--partition="):
        _i, _n = _arg.split("=", 1)[1].split("/")
        PARTITION = (int(_i), int(_n))
    elif _arg == "--partition":
        raise SystemExit("use --partition=i/n")
if not (1 <= PARTITION[0] <= PARTITION[1]):
    raise SystemExit(f"bad partition {PARTITION[0]}/{PARTITION[1]}")


def partition_args():
    i, n = PARTITION
    return ["--partition", f"hash:{i}/{n}"] if n > 1 else []

# Recorded baseline failure family (docs/TESTING.md), copied from
# scripts/test_app.py. Shrink-only: an entry leaves this list only
# in the commit that fixes or root-causes it.
BASELINE_FAILURES = (
    "live::events::chat_state_routing_tests::"
    "found_channel_card_truncates_a_long_name_before_the_verified_badge",
    "rich_ui::pickers::tests::demo_sticker_files_as_a_sticker_bubble",
)

# Known environmental flake (docs/TESTING.md).
KNOWN_FLAKES = (
    "state::tests::theme_choice_round_trips_through_the_settings_document",
)

RESULT_RE = re.compile(
    r"test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; "
    r"(\d+) ignored; (\d+) measured; (\d+) filtered out"
)
FAILED_RE = re.compile(r"^test (\S+) \.\.\. FAILED$", re.M)


def head_sha():
    res = subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=ROOT, capture_output=True, text=True,
    )
    return res.stdout.strip() if res.returncode == 0 else "unknown"


def run(cmd, label):
    """Run one command, echoing a one-line label. Returns (rc, out)."""
    print(f"  $ {' '.join(cmd)}")
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    return res.returncode, res.stdout + res.stderr


def parse_nextest_json(out):
    """Count test events from libtest-json output; return
    (passed, failed, ignored, [failed names])."""
    passed = failed = ignored = 0
    names = []
    saw_event = False
    for line in out.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        if ev.get("type") != "test":
            continue
        saw_event = True
        event = ev.get("event")
        name = ev.get("name")
        # Nextest libtest-json prefixes the name with the binary id
        # ("<crate>::<target>$<test path>"); strip it so names match
        # the plain libtest paths the old runner reports and the
        # baseline/flake lists use. Without this, the two known
        # baseline failures would not match the list and would be
        # misclassified as real failures.
        if name and "$" in name:
            name = name.split("$", 1)[1]
        if event == "ok":
            passed += 1
        elif event == "failed":
            failed += 1
            if name:
                names.append(name)
        elif event in ("ignored", "skipped"):
            ignored += 1
    return passed, failed, ignored, sorted(set(names)), saw_event


def totals_from(out):
    passed = failed = ignored = 0
    for m in RESULT_RE.finditer(out):
        passed += int(m.group(1))
        failed += int(m.group(2))
        ignored += int(m.group(3))
    return passed, failed, ignored


def classify(name, isolated_pass):
    if name in BASELINE_FAILURES:
        return "known baseline"
    if name in KNOWN_FLAKES:
        return "suspected flake (needs a base control run)"
    if isolated_pass:
        return "venue population (passes in isolation)"
    return "real failure"


def classify_plain(name):
    if name in BASELINE_FAILURES:
        return "known baseline"
    if name in KNOWN_FLAKES:
        return "suspected flake (needs a base control run)"
    return "unclassified failure (no isolation in nextest mode)"


def report_failures(failures):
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


def main():
    print(f"whatNext test shard (cargo nextest, partition "
          f"{PARTITION[0]}/{PARTITION[1]})")
    print(f"  tree: {head_sha()}")
    # libtest-json is still experimental in nextest 0.9.x: without
    # this variable nextest refuses --message-format libtest-json
    # outright (exit nonzero, zero test events) before building
    # anything. Found the hard way on the first sharded run.
    os.environ["NEXTEST_EXPERIMENTAL_LIBTEST_JSON"] = "1"
    if subprocess.run(["which", "cargo-nextest"],
                      capture_output=True).returncode != 0:
        print("test shard: cargo-nextest not installed")
        return 2

    na_passed = na_failed = na_ignored = 0
    failures = []
    hard_error = False

    # 1. Non-app suites via nextest (same feature flags as the old
    #    runner), then doctests (nextest skips them).
    print("non-app suites (nextest):")
    for cmd in (
        ["cargo", "nextest", "run", "-p", "backend", "--features", "calls",
         "--no-fail-fast", "--message-format", "libtest-json"]
         + partition_args(),
        ["cargo", "nextest", "run", "-p", "core", "--features", "keyring-store",
         "--no-fail-fast", "--message-format", "libtest-json"]
         + partition_args(),
        ["cargo", "nextest", "run", "--workspace", "--exclude", "app",
         "--exclude", "backend", "--exclude", "core",
         "--no-fail-fast", "--message-format", "libtest-json"]
         + partition_args(),
    ):
        rc, out = run(cmd, "nextest (non-app)")
        p, f, ig, names, saw = parse_nextest_json(out)
        na_passed += p
        na_failed += f
        na_ignored += ig
        if rc != 0 and not names:
            hard_error = True
            print("  nextest failed with no recorded failed test; its output:")
            for line in out.splitlines()[-25:]:
                print(f"    {line}")
        for name in names:
            failures.append((name, classify_plain(name)))
    print("non-app suites (doctests):")
    _doc_scopes = (
        ["cargo", "test", "--doc", "-p", "backend", "--features", "calls",
         "--no-fail-fast"],
        ["cargo", "test", "--doc", "-p", "core", "--features", "keyring-store",
         "--no-fail-fast"],
        ["cargo", "test", "--doc", "--workspace", "--exclude", "app",
         "--exclude", "backend", "--exclude", "core", "--no-fail-fast"],
    )
    for _scope_idx, cmd in enumerate(_doc_scopes):
        if _scope_idx % PARTITION[1] != PARTITION[0] - 1:
            continue
        rc, out = run(cmd, "doctests (non-app)")
        p, f, ig = totals_from(out)
        na_passed += p
        na_failed += f
        na_ignored += ig
        if rc != 0 and f == 0:
            hard_error = True
        for name in sorted(set(FAILED_RE.findall(out))):
            failures.append((name, classify_plain(name)))
    print(
        f"  non-app totals: {na_passed} passed; {na_failed} failed; "
        f"{na_ignored} ignored"
    )

    # 2. App suite via nextest.
    print("app suite (nextest):")
    rc, out = run(
        ["cargo", "nextest", "run", "-p", "app",
         "--no-fail-fast", "--message-format", "libtest-json"]
         + partition_args(),
        "nextest (app)",
    )
    app_passed, app_failed, app_ignored, app_names, saw = parse_nextest_json(out)
    if rc != 0 and not app_names:
        hard_error = True
        print("  nextest failed with no recorded failed test; its output:")
        for line in out.splitlines()[-25:]:
            print(f"    {line}")
    print(
        f"  app totals: {app_passed} passed; {app_failed} failed; "
        f"{app_ignored} ignored"
    )

    # 3. Isolation re-runs for every failed app name (same isolation
    #    the old runner uses: cargo test --exact).
    for name in sorted(set(app_names)):
        iso_rc, iso_out = run(
            ["cargo", "test", "-p", "app", "--", "--exact", name],
            "isolation",
        )
        iso_p, iso_f, _ = totals_from(iso_out)
        isolated_pass = iso_rc == 0 and iso_f == 0 and iso_p >= 1
        print(f"  isolation {name}: {iso_p} passed; {iso_f} failed")
        failures.append((name, classify(name, isolated_pass)))

    print(
        f"workspace totals: {na_passed + app_passed} passed; "
        f"{na_failed + app_failed} failed; "
        f"{na_ignored + app_ignored} ignored"
    )
    if hard_error:
        print("test shard: a cargo invocation failed without test results")
        return 1
    return report_failures(sorted(failures))


if __name__ == "__main__":
    sys.exit(main())
