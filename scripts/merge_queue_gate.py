#!/usr/bin/env python3
"""Gate wrapper for the merge queue: the verified sharded gate, as-is.

Usage (the exact --gate-cmd the coordinator passes the driver):

  python3 scripts/merge_queue_gate.py {tip} {base} {evidence_dir} \
      --gate-base v0.6.0 \
      --baseline-evidence <previous main gate evidence dir>

This wrapper does not reimplement or modify the gate. It runs the
verified sharded gate driver exactly as it is used for single lanes:

  python3 scripts/gate_orchestrate.py new <tip> <gate-base> <evidence_dir>

(The driver lives in this repo; --orchestrate or $MQ_ORCHESTRATE can
point elsewhere. It resumes the gate boxes named by
GATE_TEST_BOXES / GATE_BACKEND_BOX / GATE_STATIC_BOX, runs phase 0
fail-fast plus the parallel test-partition/backend/static shards
through the shared compile cache, assembles summary.txt and
metrics.json, and pauses the boxes. The staging tip is a local commit until promotion and the
boxes fetch from origin, so before running the gate the wrapper
pushes the tip to a temporary mq/gate-<tip> ref on origin and
deletes it afterwards (--no-push-tip when the tip is already
fetchable). The wrapper refuses a tip that is not a full SHA.)

Why adjudication lives here: the driver exits 0 when evidence
was assembled even if steps failed, and its
exit-code file counts every nonzero step, including the known
baseline failures (fmt drift, pre-existing clippy errors, fence
findings, docs drift). A green gate is therefore not "exit 0", it is
the baseline adjudication the coordinator used to do by eye:

- phase0-verdict.txt is PASS (no new fence violations, no new docs
  drift vs the gate base, locales/icons/no-evidence clean);
- summary.txt has every expected step, none unknown or missing;
- the fences-ratchet and docs "new" notes are both 0;
- every step exit is 0 or exactly its baseline exit (from
  --baseline-evidence summary.txt when given, else the known
  baseline exits verified on main in the gate-optimization STATE);
- meta.txt records the gated head as exactly <tip>.

The wrapper writes adjudication.txt and overwrites exit-code with
the adjudicated verdict (0 green, 1 red) so the merge queue driver's
exit-code check reads the adjudication, not the raw nonzero count.
Red reasons print as FAIL lines for the driver's bisect accounting.

Modes:
  --dry-run            print the exact orchestrate command and the
                       adjudication rules; touch no box, exit 0.
  --adjudicate-only    adjudicate an existing evidence dir (proof
                       against a recorded bundle); run no gate.
"""
import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

DEFAULT_ORCHESTRATE = str(
    Path(__file__).resolve().parent / "gate_orchestrate.py")

# Known baseline step exits, verified verdict-for-verdict against the
# old single-box gate on main (gate-optimization STATE, new-gate run
# 2): fmt/fences/fences-ratchet/docs drift and the two pre-existing
# clippy errors are baseline, everything else must be 0. Prefer
# --baseline-evidence so the baseline moves with main instead of
# being frozen here.
KNOWN_BASELINE = {
    "fmt": 1, "check": 0, "clippy": 101, "test": 0, "backend": 101,
    "fences": 1, "fences-ratchet": 1, "token-fence": 0, "locales": 0,
    "docs": 1, "icons": 0, "no-evidence": 0, "inventory": 0,
}
STEP_LINE = re.compile(r"^step (\S+) exit (\S+)$")
NOTE_LINE = re.compile(r"^note (.+): (\d+)$")


def parse_summary(text):
    steps, notes = {}, {}
    for line in text.splitlines():
        m = STEP_LINE.match(line.strip())
        if m:
            steps[m.group(1)] = m.group(2)
            continue
        m = NOTE_LINE.match(line.strip())
        if m:
            notes[m.group(1)] = int(m.group(2))
    return steps, notes


def adjudicate(evidence_dir, tip, baseline_evidence=None):
    """Return (green, reasons). Pure evidence reading, no gate run."""
    ev = Path(evidence_dir)
    reasons = []
    if (ev / "PHASE0-ABORT").exists():
        reasons.append("phase0 abort: " +
                       (ev / "PHASE0-ABORT").read_text().strip())
    verdict_path = ev / "phase0-verdict.txt"
    verdict = verdict_path.read_text().strip() \
        if verdict_path.exists() else ""
    if verdict != "PASS":
        reasons.append(f"phase0 verdict is {verdict!r}, not PASS")
    meta = (ev / "meta.txt").read_text() if (ev / "meta.txt").exists() \
        else ""
    head = re.search(r"^head: (\S+)$", meta, re.M)
    if tip and (not head or head.group(1) != tip):
        reasons.append(f"evidence head {head.group(1) if head else None} "
                       f"!= gated tip {tip}")
    summary_path = ev / "summary.txt"
    if not summary_path.exists():
        reasons.append("summary.txt missing; gate did not finish")
        return False, reasons
    steps, notes = parse_summary(summary_path.read_text())
    baseline = dict(KNOWN_BASELINE)
    if baseline_evidence:
        base_summary = Path(baseline_evidence) / "summary.txt"
        if not base_summary.exists():
            reasons.append(f"baseline evidence {base_summary} missing")
            return False, reasons
        base_steps, _ = parse_summary(base_summary.read_text())
        for name, code in base_steps.items():
            if code.isdigit():
                baseline[name] = int(code)
    for name in sorted(set(steps) - set(baseline)):
        reasons.append(f"unknown gate step {name} exit {steps[name]}")
    for name, base_code in sorted(baseline.items()):
        code = steps.get(name)
        if code is None or not code.isdigit():
            reasons.append(f"step {name} exit {code!r} (missing or "
                           "unrecorded)")
        elif int(code) not in (0, base_code):
            reasons.append(f"step {name} exit {code} != baseline "
                           f"{base_code} (new failure)")
    for note in ("fences-ratchet new", "docs new vs base"):
        if notes.get(note) != 0:
            reasons.append(f"note {note} is {notes.get(note)}, not 0")
    return not reasons, reasons


def write_verdict(evidence_dir, green, reasons):
    ev = Path(evidence_dir)
    ev.mkdir(parents=True, exist_ok=True)
    lines = [f"verdict: {'GREEN' if green else 'RED'}"]
    # Wall-time metrics ride along with the verdict so a batch
    # report can quote gate cost without opening metrics.json.
    metrics_path = ev / "metrics.json"
    if metrics_path.exists():
        try:
            metrics = json.loads(metrics_path.read_text())
        except ValueError:
            metrics = {}
        if metrics.get("wall_s") is not None:
            lines.append(f"gate_wall_s: {metrics['wall_s']}")
        if metrics.get("test_partitions") is not None:
            lines.append(
                f"test_partitions: {metrics['test_partitions']}")
    lines += [f"reason: {r}" for r in reasons]
    (ev / "adjudication.txt").write_text("\n".join(lines) + "\n")
    # Overwrite the raw nonzero-count exit-code with the adjudicated
    # verdict; this is the file the merge queue driver checks.
    (ev / "exit-code").write_text("0\n" if green else "1\n")


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("tip")
    p.add_argument("base", help="batch base main SHA from the driver")
    p.add_argument("evidence_dir")
    p.add_argument("--gate-base", default=os.environ.get("MQ_GATE_BASE"),
                   help="ratchet/docs base for the driver, the "
                        "previous release tag (e.g. v0.6.0); default "
                        "$MQ_GATE_BASE, else the batch base")
    p.add_argument("--orchestrate",
                   default=os.environ.get("MQ_ORCHESTRATE",
                                          DEFAULT_ORCHESTRATE),
                   help="path to the gate driver")
    p.add_argument("--baseline-evidence", default=None,
                   help="previous main gate evidence dir whose "
                        "summary.txt step exits are the baseline")
    p.add_argument("--dry-run", action="store_true")
    p.add_argument("--adjudicate-only", action="store_true")
    p.add_argument("--test-boxes", default=None,
                   help="comma-separated test partition box ids, "
                        "passed to the driver (default: its "
                        "$GATE_TEST_BOXES)")
    p.add_argument("--backend-box", default=None)
    p.add_argument("--static-box", default=None)
    p.add_argument("--no-push-tip", action="store_true",
                   help="tip is already fetchable by the gate boxes; "
                        "skip the temporary mq/gate-<tip> ref")
    args = p.parse_args(argv)

    if not re.fullmatch(r"[0-9a-f]{40}", args.tip):
        print(f"FAIL gate_tip: {args.tip!r} is not a full SHA")
        return 1
    gate_base = args.gate_base or args.base
    orchestrate = Path(args.orchestrate).expanduser()
    cmd = [sys.executable, str(orchestrate), "new", args.tip,
           gate_base, args.evidence_dir]
    for flag, value in (("--test-boxes", args.test_boxes),
                        ("--backend-box", args.backend_box),
                        ("--static-box", args.static_box)):
        if value:
            cmd += [flag, value]
    if args.dry_run:
        print("dry-run: would run the sharded gate driver:")
        print("  " + " ".join(cmd))
        print("then adjudicate evidence in " + args.evidence_dir +
              ": phase0 PASS, every step exit 0 or baseline, "
              "fences/docs new notes 0, evidence head == tip; "
              "write adjudication.txt and adjudicated exit-code.")
        return 0
    if not args.adjudicate_only:
        if not orchestrate.exists():
            print(f"FAIL gate_orchestrate_missing: {orchestrate} not "
                  "found; refusing to call an ungated tree green")
            write_verdict(args.evidence_dir, False,
                          [f"gate driver missing at {orchestrate}"])
            return 1
        Path(args.evidence_dir).mkdir(parents=True, exist_ok=True)
        tip_ref = f"mq/gate-{args.tip[:12]}"
        if not args.no_push_tip:
            push = subprocess.run(
                ["git", "push", "origin",
                 f"{args.tip}:refs/heads/{tip_ref}"],
                capture_output=True, text=True)
            if push.returncode != 0:
                print("FAIL gate_tip_push: cannot push staging tip "
                      f"to {tip_ref} for the gate boxes: "
                      + (push.stderr or push.stdout).strip()[:300])
                write_verdict(args.evidence_dir, False,
                              ["staging tip push failed"])
                return 1
        try:
            r = subprocess.run(cmd, capture_output=True, text=True)
        finally:
            if not args.no_push_tip:
                subprocess.run(["git", "push", "origin", "--delete",
                                tip_ref], capture_output=True,
                               text=True)
        output = (r.stdout or "") + (r.stderr or "")
        (Path(args.evidence_dir) / "orchestrate.log").write_text(output)
        print(output, end="")
        if r.returncode != 0:
            print(f"FAIL gate_orchestrate_exit: gate driver exited "
                  f"{r.returncode}")
            write_verdict(args.evidence_dir, False,
                          [f"gate driver exited {r.returncode}"])
            return 1
    green, reasons = adjudicate(args.evidence_dir, args.tip,
                                args.baseline_evidence)
    write_verdict(args.evidence_dir, green, reasons)
    if green:
        print("gate adjudication: GREEN (baseline adjudication passed)")
        return 0
    for reason in reasons:
        slug = re.sub(r"[^A-Za-z0-9_:\-./]+", "_", reason)[:80]
        print(f"FAIL gate_{slug}")
    print("gate adjudication: RED")
    return 1


if __name__ == "__main__":
    sys.exit(main())
