#!/usr/bin/env python3
"""Sharded gate driver for whatNext.

Usage:
  python3 scripts/gate_orchestrate.py new <TIP> <BASE> <evidence-dir>
      [--test-boxes id1,id2,...] [--backend-box id] [--static-box id]
      [--client path] [--keep-running] [--dry-run]

Box ids come from the flags or the environment (GATE_TEST_BOXES,
GATE_BACKEND_BOX, GATE_STATIC_BOX, BOX_CLIENT). They are operator
infrastructure, not repo content, so there are no defaults in the
tree: an unconfigured run fails closed before touching a box.

Flow, scope identical to the verified three-box gate:
  phase 0  fail-fast static checks on the static box; abort before
           the heavy shards only on new fence/docs findings or hard
           failures (scripts/gate-shard-phase0.sh);
  phase 1  in parallel: one test partition per test box
           (scripts/gate-shard-tests.sh, nextest hash partition
           i/n), the backend feature matrix, and check + clippy +
           inventory on the static box. Every shard compiles through
           the shared sccache compile cache
           (scripts/gate-cache.sh).

Evidence keeps the old shape (summary.txt with the same 13 steps,
phase0-verdict.txt, meta.txt, inventory) so the caller adjudicates
the same steps as the single-box gate, and adds metrics.json /
metrics.txt: wall time per phase and per shard, partition exits,
and compile-cache mode and hit/miss counts. A missing or
unrecorded test partition makes the aggregated test step exit 2:
partitioning can never silently shrink the suite.
"""
import argparse
import base64
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
DEFAULT_CLIENT = ("~/workspace/custom-connectors/custom.upstash-box/"
                  "bin/client.py")

# (step name, summary file, step name recorded in that summary)
# The test step is aggregated from the partition summaries instead.
STEPS = [
    ("fmt", "phase0-summary.txt", "fmt"),
    ("check", "rest-summary.txt", "check"),
    ("clippy", "rest-summary.txt", "clippy"),
    ("test", None, "test"),
    ("backend", "backend-summary.txt", "backend"),
    ("fences", "phase0-summary.txt", "fences"),
    ("fences-ratchet", "phase0-summary.txt", "fences-ratchet"),
    ("token-fence", "phase0-summary.txt", "token-fence"),
    ("locales", "phase0-summary.txt", "locales"),
    ("docs", "phase0-summary.txt", "docs-tip"),
    ("icons", "phase0-summary.txt", "icons"),
    ("no-evidence", "phase0-summary.txt", "no-evidence"),
    ("inventory", "rest-summary.txt", "inventory"),
]


# ---------------------------------------------------------------- pure

def parse_summary(text):
    return dict(re.findall(r"step (\S+) exit (\d+)", text or ""))


def aggregate_test_partitions(partition_summaries):
    """Aggregate per-partition summary texts into the test step exit.

    partition_summaries is a list with one entry per partition: the
    summary text, or None when that partition produced nothing.
    Exit 0 only when every partition recorded test exit 0. A missing
    partition is exit 2 (the suite may have shrunk; fail closed),
    otherwise the first nonzero partition exit wins.
    """
    if not partition_summaries:
        return 2
    exits = []
    for text in partition_summaries:
        code = parse_summary(text).get("test")
        exits.append(int(code) if code is not None else None)
    if any(code is None for code in exits):
        return 2
    for code in exits:
        if code != 0:
            return code
    return 0


def parse_cache_stats(text):
    """Pull hit/miss counts out of `sccache --show-stats` output."""
    stats = {}
    for key, label in (("hits", r"Cache hits\s+(\d+)"),
                       ("misses", r"Cache misses\s+(\d+)"),
                       ("requests", r"Compile requests\s+(\d+)")):
        m = re.search(label, text or "")
        if m:
            stats[key] = int(m.group(1))
    return stats


def docs_problems(text):
    """Docs drift lines normalized like phase 0: a version-literal
    drift is keyed by (doc, literal) only, because the workspace
    version in the message changes every release."""
    out = set()
    for line in (text or "").splitlines():
        if not (line.startswith("  ") and line.strip()):
            continue
        line = line.strip()
        m = re.match(r"^(.*): version literal (\d+\.\d+\.\d+) does "
                     r"not match workspace version (\d+\.\d+\.\d+)$", line)
        if m:
            line = f"{m.group(1)}: version literal {m.group(2)}"
        out.add(line)
    return out


def count_new_fences(ratchet_text):
    new_n, in_new = 0, False
    for line in (ratchet_text or "").splitlines():
        if line.startswith("NEW fence violations introduced by "
                           "this change:"):
            in_new = True
            continue
        if in_new:
            if line.startswith("  - "):
                new_n += 1
            elif line.strip() == "":
                continue
            else:
                break
    return new_n


def assemble_summary(evdir, partition_count):
    """Write summary.txt / exit-code / DONE in the old format.
    Returns (nonzero_steps, step_exits)."""
    evdir = Path(evdir)
    summaries = {}
    for name in ("phase0-summary.txt", "backend-summary.txt",
                 "rest-summary.txt"):
        path = evdir / name
        summaries[name] = parse_summary(
            path.read_text(errors="ignore") if path.exists() else "")
    partitions = []
    for i in range(1, partition_count + 1):
        path = evdir / f"test-summary-{i}.txt"
        partitions.append(path.read_text(errors="ignore")
                          if path.exists() else None)
    test_exit = aggregate_test_partitions(partitions)
    lines, step_exits = [], {}
    for step, sfile, recorded in STEPS:
        if step == "test":
            code = str(test_exit)
        else:
            code = summaries.get(sfile, {}).get(recorded, "?")
        step_exits[step] = code
        lines.append(f"step {step} exit {code}")
    ratchet = evdir / "step-fences-ratchet.log"
    new_n = count_new_fences(
        ratchet.read_text(errors="ignore") if ratchet.exists() else "")
    tip_docs = docs_problems(
        (evdir / "step-docs-tip.log").read_text(errors="ignore")
        if (evdir / "step-docs-tip.log").exists() else "")
    base_docs = docs_problems(
        (evdir / "step-docs-base.log").read_text(errors="ignore")
        if (evdir / "step-docs-base.log").exists() else "")
    lines.append(f"note fences-ratchet new: {new_n}")
    lines.append(f"note docs new vs base: {len(tip_docs - base_docs)}")
    nonzero = sum(1 for line in lines
                  if line.startswith("step ")
                  and line.rsplit(" ", 1)[-1] != "0")
    (evdir / "summary.txt").write_text("\n".join(lines) + "\n")
    (evdir / "exit-code").write_text("0\n" if nonzero == 0 else "1\n")
    (evdir / "DONE").write_text(f"nonzero_steps={nonzero}\n")
    return nonzero, step_exits


def write_metrics(evdir, metrics):
    evdir = Path(evdir)
    evdir.mkdir(parents=True, exist_ok=True)
    (evdir / "metrics.json").write_text(
        json.dumps(metrics, indent=2) + "\n")
    lines = [
        f"tip: {metrics.get('tip')}",
        f"base: {metrics.get('base')}",
        f"wall_s: {metrics.get('wall_s')}",
        f"phase0_s: {metrics.get('phase0_s')}",
        f"phase1_s: {metrics.get('phase1_s')}",
        f"test_partitions: {metrics.get('test_partitions')}",
        f"phase0_verdict: {metrics.get('phase0_verdict')}",
    ]
    for shard in metrics.get("shards", []):
        lines.append(
            f"shard {shard['name']} wall_s={shard.get('wall_s')} "
            f"exit={shard.get('exit')} "
            f"cache={shard.get('cache_mode')} "
            f"cache_hits={shard.get('cache', {}).get('hits')} "
            f"cache_misses={shard.get('cache', {}).get('misses')}")
    (evdir / "metrics.txt").write_text("\n".join(lines) + "\n")


# ---------------------------------------------------------------- boxes

class Driver:
    def __init__(self, client):
        self.client = str(Path(client).expanduser())
        self.poll_s = float(os.environ.get("GATE_POLL_S", "20"))

    def box_exec(self, box, cmd, timeout=180):
        r = subprocess.run(["python3", self.client, "exec", box, cmd],
                           capture_output=True, text=True,
                           timeout=timeout)
        try:
            payload = json.loads(r.stdout)
        except Exception:
            return 1, f"CLIENT BAD OUTPUT: {r.stdout[:300]} {r.stderr[:300]}"
        result = payload.get("result") or {}
        return result.get("exit_code", 1), result.get("output") or ""

    def box_call(self, *cmd, timeout=180):
        r = subprocess.run(["python3", self.client, *cmd],
                           capture_output=True, text=True,
                           timeout=timeout)
        return r.returncode, r.stdout + r.stderr

    def upload(self, box, local, remote):
        data = Path(local).read_bytes()
        b64 = base64.b64encode(data).decode()
        import hashlib
        sha = hashlib.sha256(data).hexdigest()
        code, out = self.box_exec(box, f"rm -f ~/{remote}.b64 && echo cleared")
        if code != 0:
            raise RuntimeError(f"upload to {box} failed: {out}")
        for i in range(0, len(b64), 1200):
            code, out = self.box_exec(
                box, f"printf '%s' '{b64[i:i + 1200]}' >> ~/{remote}.b64")
            if code != 0:
                raise RuntimeError(f"upload to {box} failed: {out}")
        code, out = self.box_exec(
            box, f"base64 -d ~/{remote}.b64 > ~/{remote} "
                 f"&& chmod +x ~/{remote} && sha256sum ~/{remote}")
        if code != 0 or sha not in out:
            raise RuntimeError(f"upload verify on {box} failed: {out}")

    def fetch_file(self, box, remote, local):
        code, out = self.box_exec(box, f"base64 {remote} 2>/dev/null | wc -l")
        try:
            lines = int((out or "0").strip())
        except ValueError:
            lines = 0
        local = Path(local)
        local.parent.mkdir(parents=True, exist_ok=True)
        chunks, start = [], 1
        while start <= lines:
            end = start + 39
            code, out = self.box_exec(
                box, f"base64 {remote} | sed -n '{start},{end}p'")
            chunks.append(out)
            start = end + 1
        try:
            raw = base64.b64decode("".join(chunks))
        except Exception:
            return False
        local.write_bytes(raw)
        return local.exists() and local.stat().st_size > 0

    def wait_ready(self, box, timeout=300):
        t0 = time.time()
        while time.time() - t0 < timeout:
            code, _ = self.box_exec(box, "true")
            if code == 0:
                return True
            time.sleep(10)
        return False

    def wait_shards(self, shards, timeout=7200):
        """Poll every shard in one loop; record each wall time when
        its status lands. A shard whose process died without writing
        status is marked dead at once instead of hanging the gate."""
        pending = {s["name"]: s for s in shards}
        t0 = time.time()
        while pending and time.time() - t0 < timeout:
            for name, shard in list(pending.items()):
                code, out = self.box_exec(
                    shard["box"],
                    f"cat {shard['status']} 2>/dev/null || echo missing")
                if (out or "").strip() == "done":
                    shard["done"] = True
                    shard["wall_s"] = round(
                        time.time() - shard["launched_at"], 1)
                    del pending[name]
                    continue
                code, out = self.box_exec(
                    shard["box"],
                    f"kill -0 $(cat {shard['pid']} 2>/dev/null) "
                    "2>/dev/null && echo alive || echo dead")
                if (out or "").strip() == "dead":
                    shard["done"] = False
                    shard["wall_s"] = round(
                        time.time() - shard["launched_at"], 1)
                    del pending[name]
            if pending:
                time.sleep(self.poll_s)
        for shard in pending.values():
            shard["done"] = False
            shard["wall_s"] = round(time.time() - shard["launched_at"], 1)
        return all(s["done"] for s in shards)

    def launch(self, shard, command):
        code, out = self.box_exec(
            shard["box"],
            f"nohup {command} > {shard['log']} 2>&1 & "
            f"echo $! > {shard['pid']}; echo launched")
        if code != 0:
            raise RuntimeError(f"launch {shard['name']} failed: {out}")
        shard["launched_at"] = time.time()


def run_gate(args, test_boxes, backend_box, static_box):
    evdir = Path(args.evidence_dir)
    evdir.mkdir(parents=True, exist_ok=True)
    # A reused evidence dir must not carry a previous run's abort
    # marker into this run's adjudication.
    (evdir / "PHASE0-ABORT").unlink(missing_ok=True)
    driver = Driver(args.client)
    boxes = test_boxes + [backend_box, static_box]
    metrics = {"tip": args.tip, "base": args.base,
               "test_partitions": len(test_boxes), "shards": []}
    t0 = time.time()
    try:
        print("[gate] resume boxes")
        for box in boxes:
            driver.box_call("resume", box)
        for box in boxes:
            if not driver.wait_ready(box):
                raise RuntimeError(f"box {box} not ready")
        print("[gate] upload shard scripts")
        driver.upload(static_box, SCRIPTS / "gate-shard-phase0.sh",
                      "gate-shard-phase0.sh")
        driver.upload(static_box, SCRIPTS / "gate-shard-rest.sh",
                      "gate-shard-rest.sh")
        driver.upload(backend_box, SCRIPTS / "gate-shard-backend.sh",
                      "gate-shard-backend.sh")
        for box in test_boxes:
            driver.upload(box, SCRIPTS / "gate-shard-tests.sh",
                          "gate-shard-tests.sh")
            driver.upload(box, SCRIPTS / "gate-classify-nextest.py",
                          "gate-classify-nextest.py")
        for box in boxes:
            # The cache helper ships with the driver, not the gated
            # tree: a base-control tip predating it must still gate.
            driver.upload(box, SCRIPTS / "gate-cache.sh", "gate-cache.sh")
            driver.box_exec(
                box, "rm -rf ~/box-gate-out && mkdir -p ~/box-gate-out/steps")
        # Phase 0, fail-fast, on the static box.
        phase0 = {"name": "phase0", "box": static_box,
                  "status": "~/box-gate-out/phase0-status",
                  "pid": "~/box-gate-out/phase0.pid",
                  "log": "~/box-gate-out/phase0.log"}
        driver.launch(phase0, f"sh ~/gate-shard-phase0.sh "
                              f"{args.tip} {args.base}")
        if not driver.wait_shards([phase0], timeout=1200):
            raise RuntimeError("phase 0 did not finish in 20 min")
        metrics["phase0_s"] = phase0["wall_s"]
        code, verdict = driver.box_exec(
            static_box, "cat ~/box-gate-out/phase0-verdict.txt")
        verdict = (verdict or "").strip()
        metrics["phase0_verdict"] = verdict
        print(f"[gate] phase 0 verdict: {verdict}")
        phase0_files = [
            ("~/box-gate-out/meta.txt", "meta.txt"),
            ("~/box-gate-out/phase0-summary.txt", "phase0-summary.txt"),
            ("~/box-gate-out/phase0-verdict.txt", "phase0-verdict.txt"),
            ("~/box-gate-out/phase0.log", "phase0.log"),
        ]
        for name in ("fmt", "fences", "fences-ratchet", "token-fence",
                     "locales", "docs-tip", "docs-base", "icons",
                     "no-evidence"):
            phase0_files.append((f"~/box-gate-out/steps/{name}.log",
                                 f"step-{name}.log"))
        for remote, local in phase0_files:
            driver.fetch_file(static_box, remote, evdir / local)
        if verdict.startswith("ABORT"):
            print("[gate] phase 0 ABORT, heavy shards not launched")
            (evdir / "PHASE0-ABORT").write_text(verdict + "\n")
            metrics["wall_s"] = round(time.time() - t0, 1)
            write_metrics(evdir, metrics)
            return 0
        # Phase 1: test partitions + backend + static remainder.
        n = len(test_boxes)
        shards = []
        for i, box in enumerate(test_boxes, 1):
            shards.append({
                "name": f"test-{i}", "box": box,
                "status": "~/box-gate-out/test-status",
                "pid": "~/box-gate-out/test.pid",
                "log": "~/box-gate-out/test-run.log",
                "command": f"sh ~/gate-shard-tests.sh {args.tip} {i}/{n}",
            })
        shards.append({
            "name": "backend", "box": backend_box,
            "status": "~/box-gate-out/backend-status",
            "pid": "~/box-gate-out/backend.pid",
            "log": "~/box-gate-out/backend-run.log",
            "command": f"sh ~/gate-shard-backend.sh {args.tip}",
        })
        shards.append({
            "name": "rest", "box": static_box,
            "status": "~/box-gate-out/rest-status",
            "pid": "~/box-gate-out/rest.pid",
            "log": "~/box-gate-out/rest-run.log",
            "command": f"sh ~/gate-shard-rest.sh {args.tip}",
        })
        phase1_t0 = time.time()
        for shard in shards:
            driver.launch(shard, shard["command"])
        driver.wait_shards(shards)
        metrics["phase1_s"] = round(time.time() - phase1_t0, 1)
        # Fetch evidence; a dead shard simply has less to fetch and
        # its missing summary fails the step closed in assembly.
        for i, box in enumerate(test_boxes, 1):
            driver.fetch_file(box, "~/box-gate-out/test-summary.txt",
                              evdir / f"test-summary-{i}.txt")
            driver.fetch_file(box, "~/box-gate-out/test-run.log",
                              evdir / f"test-run-{i}.log")
            driver.fetch_file(box, "~/box-gate-out/steps/test.log",
                              evdir / f"step-test-{i}.log")
            driver.fetch_file(box, "~/box-gate-out/cache-mode.txt",
                              evdir / f"cache-mode-test-{i}.txt")
            driver.fetch_file(box, "~/box-gate-out/cache-stats.txt",
                              evdir / f"cache-stats-test-{i}.txt")
        for box, remote, local in [
                (backend_box, "~/box-gate-out/backend-summary.txt",
                 "backend-summary.txt"),
                (backend_box, "~/box-gate-out/backend-run.log",
                 "backend-run.log"),
                (backend_box, "~/box-gate-out/steps/backend.log",
                 "step-backend.log"),
                (backend_box, "~/box-gate-out/cache-mode.txt",
                 "cache-mode-backend.txt"),
                (backend_box, "~/box-gate-out/cache-stats.txt",
                 "cache-stats-backend.txt"),
                (static_box, "~/box-gate-out/rest-summary.txt",
                 "rest-summary.txt"),
                (static_box, "~/box-gate-out/rest-run.log", "rest-run.log"),
                (static_box, "~/box-gate-out/steps/check.log",
                 "step-check.log"),
                (static_box, "~/box-gate-out/steps/clippy.log",
                 "step-clippy.log"),
                (static_box, "~/box-gate-out/steps/inventory.log",
                 "step-inventory.log"),
                (static_box, "~/box-gate-out/inventory.txt",
                 "inventory.txt"),
                (static_box, "~/box-gate-out/inventory.sha256",
                 "inventory.sha256"),
                (static_box, "~/box-gate-out/cache-mode.txt",
                 "cache-mode-rest.txt"),
                (static_box, "~/box-gate-out/cache-stats.txt",
                 "cache-stats-rest.txt")]:
            driver.fetch_file(box, remote, evdir / local)
        nonzero, step_exits = assemble_summary(evdir, n)
        for shard in shards:
            name = shard["name"]
            mode_path = evdir / f"cache-mode-{name}.txt"
            stats_path = evdir / f"cache-stats-{name}.txt"
            step = "test" if name.startswith("test-") else \
                "backend" if name == "backend" else "check"
            shard_exit = step_exits.get(step)
            if name.startswith("test-"):
                summary = evdir / f"test-summary-{name[5:]}.txt"
                if summary.exists():
                    m = re.search(r"step test exit (\d+)",
                                  summary.read_text(errors="ignore"))
                    shard_exit = int(m.group(1)) if m else None
                else:
                    shard_exit = None
            metrics["shards"].append({
                "name": name, "wall_s": shard.get("wall_s"),
                "done": bool(shard.get("done")),
                "exit": shard_exit,
                "cache_mode": mode_path.read_text().strip()
                if mode_path.exists() else None,
                "cache": parse_cache_stats(
                    stats_path.read_text(errors="ignore")
                    if stats_path.exists() else ""),
            })
        metrics["steps"] = step_exits
        metrics["nonzero_steps"] = nonzero
        metrics["wall_s"] = round(time.time() - t0, 1)
        write_metrics(evdir, metrics)
        print(f"[gate] done nonzero={nonzero} "
              f"wall={metrics['wall_s'] / 60:.1f}min "
              f"partitions={n}")
        return 0
    finally:
        if not args.keep_running:
            for box in boxes:
                driver.box_call("pause", box)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("mode", choices=["new"])
    p.add_argument("tip")
    p.add_argument("base")
    p.add_argument("evidence_dir")
    p.add_argument("--test-boxes",
                   default=os.environ.get("GATE_TEST_BOXES", ""),
                   help="comma-separated test partition box ids "
                        "(default $GATE_TEST_BOXES)")
    p.add_argument("--backend-box",
                   default=os.environ.get("GATE_BACKEND_BOX", ""),
                   help="backend shard box id (default $GATE_BACKEND_BOX)")
    p.add_argument("--static-box",
                   default=os.environ.get("GATE_STATIC_BOX", ""),
                   help="static shard box id (default $GATE_STATIC_BOX)")
    p.add_argument("--client",
                   default=os.environ.get("BOX_CLIENT", DEFAULT_CLIENT),
                   help="Upstash Box connector client path")
    p.add_argument("--keep-running", action="store_true")
    p.add_argument("--dry-run", action="store_true",
                   help="print the plan and exit; touch no box")
    args = p.parse_args(argv)
    if not re.fullmatch(r"[0-9a-f]{40}", args.tip):
        print(f"FAIL gate_tip: {args.tip!r} is not a full SHA")
        return 1
    test_boxes = [b.strip() for b in args.test_boxes.split(",")
                  if b.strip()]
    if args.dry_run:
        print(f"dry-run: phase 0 on static box {args.static_box or '?'}; "
              f"phase 1 test partitions={len(test_boxes) or '?'} "
              f"backend={args.backend_box or '?'} "
              f"static-rest={args.static_box or '?'}; tip={args.tip} "
              f"base={args.base} evidence={args.evidence_dir}")
        return 0
    if not test_boxes or not args.backend_box or not args.static_box:
        print("FAIL gate_boxes_unconfigured: set GATE_TEST_BOXES, "
              "GATE_BACKEND_BOX, GATE_STATIC_BOX (or the flags); "
              "refusing to guess infrastructure")
        return 1
    all_boxes = test_boxes + [args.backend_box, args.static_box]
    if len(set(all_boxes)) != len(all_boxes):
        print("FAIL gate_boxes_duplicate: each shard needs its own "
              "box; two shards on one box would clobber evidence")
        return 1
    try:
        return run_gate(args, test_boxes, args.backend_box,
                        args.static_box)
    except Exception as exc:
        print(f"FAIL gate_driver: {exc}")
        evdir = Path(args.evidence_dir)
        evdir.mkdir(parents=True, exist_ok=True)
        write_metrics(evdir, {"tip": args.tip, "base": args.base,
                              "test_partitions": len(test_boxes),
                              "shards": [], "error": str(exc)})
        return 1


if __name__ == "__main__":
    sys.exit(main())
