#!/usr/bin/env python3
"""Merge queue driver (Gate Kereta). Stdlib only.

One full gate per batch of up to five ticketed lanes. Lane branches are
real-merged, in queue order, onto a staging tip that starts at the main
tip. Main only ever fast-forwards to the exact SHA that passed the gate.
No cherry-picking, no selective replay, no silent conflict resolution,
no silent eject: every eject is recorded with its reason in the batch
manifest, which is the only persistent state. The manifest carries an
unkeyed sha256 checksum: torn-write and corruption detection, not
tamper-proofing (anyone who can edit the manifest can recompute it).

Fail-closed contract (binding, from the gate protocol judges):
- automated ancestry verification for every manifest lane head against
  the staging tip, with no missing and no extra merge commits;
- the gated SHA is asserted identical to the fast-forward SHA, and the
  previous main is asserted to be the expected parent; any mismatch
  cancels promotion and halts the queue;
- driver, manifest, ancestry, or recovery failure halts the queue.
  There is no manual shortcut. Recovery starts from the recorded
  manifest only (see the recover subcommand).

The gate itself is not reimplemented here. The caller passes a gate
command template; for whatNext that is scripts/merge_queue_gate.py,
which runs the verified sharded gate driver
(scripts/gate_orchestrate.py) as-is
and exits 0 only when its baseline adjudication of the evidence is
green. Placeholders: {tip} {base} {evidence_dir} {batch_id}
{worktree}. Every gate run gets its own throwaway worktree checked
out at {tip} as cwd, never the shared queue repository, so parallel
bisect halves cannot check out over each other or gate the wrong
tree.

Ticket (one JSON object per lane in the queue file):
  {
    "lane_id": "RIF-123",
    "branch": "fix/example",
    "head_sha": "<full sha of the branch head>",
    "fix_summary": "<one-line fix description for the fixes ledger>",
    "release": "v0.7.0",             // optional target release
    "priority": 10,                  // lower runs first, FIFO inside
    "queued_at": "2026-12-08T13:00:00+08:00",
    "phase0":  {"status": "green", "evidence": "<path or note>"},
    "critic":  {"verdict": "PASS", "critic_id": "<agent id>",
                "evidence": "<path or note>"},
    "pr":      {"number": 123, "url": "https://...",
                "mergeable": true, "base": "main"},
    "docs_sync": true
  }

Queue file: {"lanes": [ticket, ...], "preparing": <int, lanes still
being prepared that may join soon; 0 or absent means the queue is thin
and a batch closes immediately instead of waiting for the flush timer>}

Subcommands: plan, run, verify-manifest, recover, metrics.
Exit codes: 0 ok, 2 ticket/plan rejected, 3 batch waiting for flush,
4 halted fail-closed (promotion cancelled or never attempted).
"""

import argparse
import concurrent.futures
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from datetime import datetime, timezone
from pathlib import Path

SCHEMA = 1
BATCH_SIZE = 5
FLUSH_MINUTES = 15
RETIRE_QUEUE_THRESHOLD = 2
REVIEW_AFTER_LANES = 19
FAIL_LINE = re.compile(r"(?i)\b(FAIL(?:ED)?|ERROR)\b[: ]+([A-Za-z0-9_:\-./]+)")
# git worktree add/remove on one repository is not safe to race;
# gate execution itself runs in parallel, bookkeeping is serial.
WORKTREE_LOCK = threading.Lock()


def _load_precheck():
    # scripts/check-merge-tree.py is the standalone precheck; the
    # driver reuses its exact logic instead of a second copy.
    import importlib.util
    path = Path(__file__).resolve().parent / "check-merge-tree.py"
    spec = importlib.util.spec_from_file_location("check_merge_tree",
                                                  path)
    if spec is None or spec.loader is None:
        raise Halt(f"merge-tree precheck missing at {path}; halting "
                   "fail-closed")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.precheck


class Halt(Exception):
    """Fail-closed halt: promotion is cancelled, queue stops."""


def now_iso():
    return datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds")


def parse_time(text):
    return datetime.fromisoformat(text.replace("Z", "+00:00"))


def canonical(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":")).encode()


def checksum(manifest):
    body = {k: v for k, v in manifest.items() if k != "checksum"}
    return hashlib.sha256(canonical(body)).hexdigest()


def write_manifest(path, manifest):
    manifest["updated_at"] = now_iso()
    manifest["checksum"] = checksum(manifest)
    tmp = Path(str(path) + ".tmp")
    tmp.parent.mkdir(parents=True, exist_ok=True)
    tmp.write_text(json.dumps(manifest, indent=2) + "\n")
    os.replace(tmp, path)  # atomic: a crash never leaves a torn manifest


def read_manifest(path):
    try:
        manifest = json.loads(Path(path).read_text())
    except Exception as exc:
        raise Halt(f"manifest unreadable, halting fail-closed: {exc}")
    if manifest.get("schema") != SCHEMA:
        raise Halt("manifest schema mismatch, halting fail-closed")
    if manifest.get("checksum") != checksum(manifest):
        raise Halt("manifest checksum mismatch (torn write or "
                   "corruption; the unkeyed checksum is not "
                   "tamper-proof), halting fail-closed; no promotion, "
                   "no shortcut")
    return manifest


def git(repo, *args, check=True, env=None):
    full_env = dict(os.environ)
    if env:
        full_env.update(env)
    r = subprocess.run(["git", "-C", str(repo), *args],
                       capture_output=True, text=True, env=full_env)
    if check and r.returncode != 0:
        raise Halt(f"git {' '.join(args)} failed: {r.stderr.strip()[:400]}")
    return r


def git_out(repo, *args, **kw):
    return git(repo, *args, **kw).stdout.strip()


def is_ancestor(repo, anc, desc):
    return git(repo, "merge-base", "--is-ancestor", anc, desc,
               check=False).returncode == 0


# ---------------------------------------------------------------- tickets

def validate_ticket(ticket, main_branch):
    """Return a list of ticket defects; empty means the ticket is valid.
    A lane without a full ticket never enters the queue."""
    problems = []
    for field in ("lane_id", "branch", "head_sha", "queued_at",
                  "fix_summary"):
        if not ticket.get(field):
            problems.append(f"missing {field}")
    if not re.fullmatch(r"[0-9a-f]{40}", str(ticket.get("head_sha", ""))):
        problems.append("head_sha is not a full sha")
    if (ticket.get("phase0") or {}).get("status") != "green":
        problems.append("phase0 not green")
    if not (ticket.get("phase0") or {}).get("evidence"):
        problems.append("phase0 evidence not recorded")
    critic = ticket.get("critic") or {}
    if critic.get("verdict") != "PASS":
        problems.append("independent critic PASS not recorded")
    if not critic.get("critic_id") or not critic.get("evidence"):
        problems.append("critic id/evidence not recorded")
    pr = ticket.get("pr") or {}
    if pr.get("mergeable") is not True:
        problems.append("PR not mergeable against current main")
    if pr.get("base") != main_branch:
        problems.append(f"PR base is not {main_branch}")
    if not pr.get("number"):
        problems.append("PR number not recorded")
    if ticket.get("docs_sync") is not True:
        problems.append("docs sync not confirmed")
    return problems


def select_batch(queue, main_branch, batch_size=BATCH_SIZE,
                 flush_minutes=FLUSH_MINUTES, now=None):
    """FIFO by priority. Returns (batch, rejected, waiting_reason).
    A batch closes at batch_size lanes or when the flush timer expires,
    but a thin queue (nothing still being prepared) closes immediately,
    even with one lane: a lone lane never waits for a train that is not
    coming."""
    now = now or datetime.now(timezone.utc).astimezone()
    # Hard cap: a batch is at most BATCH_SIZE lanes, whatever the
    # caller asks for. The floor of 2 means batch-of-1 can only come
    # from a thin queue or an expired flush timer, never from a
    # serial-fallback flag.
    batch_size = min(max(int(batch_size), 2), BATCH_SIZE)
    lanes, rejected = [], []
    for ticket in queue.get("lanes", []):
        problems = validate_ticket(ticket, main_branch)
        if problems:
            rejected.append({"lane_id": ticket.get("lane_id", "?"),
                             "problems": problems})
        else:
            lanes.append(ticket)
    lanes.sort(key=lambda t: (t.get("priority", 100),
                              parse_time(t["queued_at"]), t["lane_id"]))
    batch = lanes[:batch_size]
    if not batch:
        return [], rejected, "queue empty"
    if len(batch) >= batch_size:
        return batch, rejected, None
    if int(queue.get("preparing", 0)) <= 0:
        return batch, rejected, None  # thin queue: close now, any size
    oldest = min(parse_time(t["queued_at"]) for t in batch)
    waited = (now - oldest).total_seconds() / 60.0
    if waited >= flush_minutes:
        return batch, rejected, None
    return batch, rejected, (f"waiting for flush: {len(batch)} lane(s), "
                             f"{waited:.1f}/{flush_minutes} min, "
                             f"{queue.get('preparing')} still preparing")


# ---------------------------------------------------------------- staging

def build_staging(repo, base_sha, lanes, worktree_parent, label):
    """Real-merge lane branches in order onto base_sha in a throwaway
    worktree. Returns (staging_tip, included, ejects, merge_commits).
    A lane that conflicts against staging is ejected whole, branch
    intact, reason recorded; conflicts are never resolved in staging."""
    wt = Path(tempfile.mkdtemp(prefix=f"mq-{label}-", dir=worktree_parent))
    branch = f"mq/staging-{label}-{uuid.uuid4().hex[:12]}"
    git(repo, "worktree", "add", "-b", branch, str(wt), base_sha)
    included, ejects, merges = [], [], []
    try:
        for lane in lanes:
            head = lane["head_sha"]
            if is_ancestor(wt, head, "HEAD"):
                ejects.append({"lane_id": lane["lane_id"],
                               "branch": lane["branch"], "head_sha": head,
                               "reason": "already ancestor of staging tip"})
                continue
            r = git(wt, "merge", "--no-ff", "-m",
                    f"merge: {lane['branch']} into main (merge queue)",
                    head, check=False)
            if r.returncode != 0:
                git(wt, "merge", "--abort", check=False)
                ejects.append({
                    "lane_id": lane["lane_id"], "branch": lane["branch"],
                    "head_sha": head,
                    "reason": "conflict against staging tip; returned to "
                              "worker to merge current main and requeue",
                    "detail": (r.stdout + r.stderr).strip()[:600]})
                continue
            included.append(lane)
            merges.append(git_out(wt, "rev-parse", "HEAD"))
        tip = git_out(wt, "rev-parse", "HEAD")
    finally:
        git(repo, "worktree", "remove", "--force", str(wt), check=False)
        # Keep the staging branch ref until promotion is decided: the
        # gated tree must stay reachable for recovery from the
        # manifest. Callers delete it via delete_staging_refs once
        # the batch is promoted, superseded, or dry-run.
    return tip, included, ejects, merges, branch


def delete_staging_refs(repo, branches):
    """Delete local mq/staging-* refs (never pushed anywhere)."""
    for branch in branches or []:
        if branch and branch.startswith("mq/staging-"):
            git(repo, "branch", "-D", branch, check=False)


def verify_ancestry(repo, base_sha, tip, included, merges):
    """Binding check: every manifest lane head is an ancestor of the
    staging tip, and the first-parent chain from base to tip is exactly
    the recorded merge commits, in order: no missing, no extra."""
    for lane in included:
        if not is_ancestor(repo, lane["head_sha"], tip):
            raise Halt(f"ancestry failure: {lane['lane_id']} head "
                       f"{lane['head_sha']} is not an ancestor of staging "
                       f"tip {tip}; promotion cancelled")
    chain = git_out(repo, "rev-list", "--first-parent", "--reverse",
                    f"{base_sha}..{tip}").splitlines() if merges else []
    if chain != merges:
        raise Halt(f"manifest/staging mismatch: first-parent chain {chain} "
                   f"!= recorded merges {merges}; promotion cancelled")
    if not is_ancestor(repo, base_sha, tip):
        raise Halt("base main is not an ancestor of staging tip; "
                   "promotion cancelled")


# ---------------------------------------------------------------- gate

def run_gate(template, repo, tip, base, evidence_dir, batch_id, label,
             worktree_parent=None):
    """Run one gate in its own throwaway worktree checked out at tip.
    Parallel bisect halves therefore never share a cwd or a checkout:
    a wrapper may build, check out, or write files in {worktree}
    without touching the other half or the queue repository."""
    Path(evidence_dir).mkdir(parents=True, exist_ok=True)
    # A stale adjudicated exit-code from an earlier run in this
    # evidence dir must never colour this run.
    (Path(evidence_dir) / "exit-code").unlink(missing_ok=True)
    parent = Path(worktree_parent) if worktree_parent else \
        Path(tempfile.mkdtemp(prefix="mq-gate-"))
    wt = Path(tempfile.mkdtemp(prefix=f"mq-gate-{label}-", dir=parent))
    with WORKTREE_LOCK:
        git(repo, "worktree", "add", "--detach", "--force", str(wt), tip)
    try:
        head = git_out(wt, "rev-parse", "HEAD")
        if head != tip:
            raise Halt(f"gate worktree HEAD {head} != tip {tip}; "
                       "refusing to gate the wrong tree")
        cmd = template.format(tip=tip, base=base,
                              evidence_dir=str(evidence_dir),
                              batch_id=batch_id, worktree=str(wt))
        started = time.time()
        r = subprocess.run(cmd, shell=True, cwd=str(wt),
                           capture_output=True, text=True)
    finally:
        with WORKTREE_LOCK:
            git(repo, "worktree", "remove", "--force", str(wt),
                check=False)
    output = (r.stdout or "") + (r.stderr or "")
    log = Path(evidence_dir) / f"gate-{label}-{tip[:12]}.log"
    log.write_text(output)
    # If the wrapper left an adjudicated exit-code file, it is
    # authoritative too: a green process exit over a red adjudication
    # is a red gate. (The raw sharded-gate exit-code counts baseline
    # failures; scripts/merge_queue_gate.py overwrites it with the
    # adjudicated verdict.)
    summary_exit = Path(evidence_dir) / "exit-code"
    green = r.returncode == 0
    if summary_exit.exists():
        green = green and summary_exit.read_text().strip() == "0"
    failing = sorted({m.group(2) for m in FAIL_LINE.finditer(output)})
    return {"label": label, "tip": tip, "green": green,
            "exit_code": r.returncode, "failing": failing[:50],
            "log": str(log), "wall_s": round(time.time() - started, 1)}


def bisect(repo, base_sha, lanes, gate_template, evidence_dir, batch_id,
           manifest, manifest_path, worktree_parent):
    """Parallel bisect of a red batch. Returns (guilty_lane_ids, records).
    Halves are staged and gated in parallel. If both halves are green
    but the whole was red, that is a lane interaction: the last lane in
    merge order is ejected and the interaction set is recorded, not
    just the ejected lane."""
    if len(lanes) == 1:
        return [lanes[0]["lane_id"]], []
    mid = len(lanes) // 2
    halves = [lanes[:mid], lanes[mid:]]
    staged = []
    staging_branches = []
    try:
        for i, half in enumerate(halves):
            tip, included, ejects, merges, branch = build_staging(
                repo, base_sha, half, worktree_parent,
                f"bisect{len(half)}-{i}")
            staging_branches.append(branch)
            verify_ancestry(repo, base_sha, tip, included, merges)
            # A half must partition exactly into included + ejected.
            # Staging ejects inside a half (conflict or already
            # ancestor against the half alone) are real ejects: the
            # lane is guilty for this batch and requeues, it is never
            # silently dropped from the bisect accounting.
            half_ids = [l["lane_id"] for l in half]
            accounted = [l["lane_id"] for l in included] + \
                [e["lane_id"] for e in ejects]
            if sorted(accounted) != sorted(half_ids):
                raise Halt(f"bisect half staging mismatch: half "
                           f"{half_ids} != included+ejected "
                           f"{accounted}; halting fail-closed")
            for eject in ejects:
                eject = dict(eject)
                eject["reason"] = ("bisect half staging eject: " +
                                   eject["reason"])
                if eject["lane_id"] not in {
                        x["lane_id"] for x in manifest["ejects"]}:
                    manifest["ejects"].append(eject)
            staged.append((half, included, ejects, tip))
        write_manifest(manifest_path, manifest)
        # Each half gates in its own worktree (run_gate) and its own
        # evidence dir; the two threads share nothing mutable.
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(
                lambda s: run_gate(
                    gate_template, repo, s[3], base_sha,
                    Path(evidence_dir) / f"bisect-{s[3][:8]}",
                    batch_id, "bisect", worktree_parent)
                if s[1] else {"green": False, "failing": []}, staged))
        records = [{"lanes": [l["lane_id"] for l in half],
                    "included": [l["lane_id"] for l in included],
                    "staging_ejects": [e["lane_id"] for e in ejects],
                    "tip": tip, "green": res["green"],
                    "wall_s": res.get("wall_s"),
                    "failing": res["failing"]}
                   for (half, included, ejects, tip), res
                   in zip(staged, results)]
        manifest.setdefault("bisect", []).extend(records)
        # Bisect gates are gate wall time this batch paid for too.
        for res in results:
            if res.get("wall_s") is not None:
                manifest.setdefault("gate_runs", []).append(
                    {"label": "bisect", "tip": res.get("tip"),
                     "green": res["green"], "wall_s": res["wall_s"]})
        write_manifest(manifest_path, manifest)
        guilty = []
        for (half, included, ejects, _tip), res in zip(staged, results):
            guilty.extend(e["lane_id"] for e in ejects)
            if included and not res["green"]:
                sub, _ = bisect(repo, base_sha, included, gate_template,
                                evidence_dir, batch_id, manifest,
                                manifest_path, worktree_parent)
                guilty.extend(sub)
    finally:
        delete_staging_refs(repo, staging_branches)
    if not guilty:
        # Interaction: each half green alone, the combination red.
        last = lanes[-1]
        manifest.setdefault("interactions", []).append({
            "lane_set": [l["lane_id"] for l in lanes],
            "merge_order": [l["branch"] for l in lanes],
            "base": base_sha, "ejected": last["lane_id"],
            "failing": manifest.get("last_failing", []),
            "note": "halves green alone, combination red; last lane "
                    "requeues after the rest land"})
        write_manifest(manifest_path, manifest)
        guilty = [last["lane_id"]]
    return guilty, records


# ---------------------------------------------------------------- metrics

def append_metrics(path, manifest):
    """Append one metrics row, idempotently: recovery completing a
    crashed batch must not double-count it. The dedupe key is
    (batch_id, state), so a halted row and a later promoted row for
    the same batch both count, but a repeated promoted row does not."""
    if not path:
        return
    if Path(path).exists():
        for line in Path(path).read_text().splitlines():
            if not line.strip():
                continue
            try:
                old = json.loads(line)
            except ValueError:
                continue
            if old.get("batch_id") == manifest["batch_id"] and \
                    old.get("state") == manifest.get("state"):
                return old
    landed = len(manifest.get("included", []))
    row = {
        "batch_id": manifest["batch_id"], "at": now_iso(),
        "state": manifest.get("state"),
        "base": manifest["base_main_sha"],
        "gated_sha": manifest.get("gated_sha"),
        "main_sha": manifest.get("main_sha"),
        "lanes_attempted": len(manifest["lanes"]),
        "lanes_landed": landed if manifest.get("state") == "promoted" else 0,
        "red": bool(manifest.get("red")),
        "ejects": len(manifest.get("ejects", [])),
        "ejected_lane_ids": [e["lane_id"] for e in manifest.get("ejects", [])],
        "interactions": len(manifest.get("interactions", [])),
        "flake_rerun_green": bool(manifest.get("flake_rerun_green")),
        # Masking (a broken lane patched by a batchmate) cannot be seen
        # by a batch gate by construction; interactions and flake reruns
        # are the observable suspects, recorded honestly as such.
        "suspected_masking": len(manifest.get("interactions", [])),
        "queue_depth": manifest.get("queue_depth"),
        # Wall time per batch: every gate run this batch paid for
        # (batch gate, flake rerun, bisect halves, remainder gate),
        # so gate-speed work is judged by recorded numbers.
        "gate_runs": len(manifest.get("gate_runs", [])),
        "gate_wall_s": round(sum(
            run.get("wall_s") or 0
            for run in manifest.get("gate_runs", [])), 1),
        "last_gate_wall_s": (manifest.get("gate_runs") or [{}])[-1]
            .get("wall_s"),
        "precheck_wall_s": manifest.get("precheck_wall_s"),
        "precheck_ejects": len(manifest.get("precheck_ejects", [])),
    }
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    with open(path, "a") as fh:
        fh.write(json.dumps(row) + "\n")
    return row


def metrics_summary(path):
    rows = [json.loads(l) for l in Path(path).read_text().splitlines() if l.strip()] \
        if Path(path).exists() else []
    landed = sum(r["lanes_landed"] for r in rows)
    reds = sum(1 for r in rows if r["red"])
    ejects = sum(r["ejects"] for r in rows)
    masking = sum(r["suspected_masking"] for r in rows)
    depths = [r["queue_depth"] for r in rows[-10:] if r.get("queue_depth") is not None]
    walls = sorted(r["gate_wall_s"] for r in rows
                   if r.get("gate_wall_s") is not None)
    summary = {
        "batches": len(rows), "lanes_landed": landed,
        "red_batches": reds,
        "red_rate": round(reds / len(rows), 3) if rows else None,
        "ejects": ejects, "suspected_masking": masking,
        "review_due": landed >= REVIEW_AFTER_LANES,
        "avg_queue_depth_last10": round(sum(depths) / len(depths), 2) if depths else None,
        "avg_gate_wall_s": round(sum(walls) / len(walls), 1) if walls else None,
        "median_gate_wall_s": walls[len(walls) // 2] if walls else None,
        "total_gate_wall_s": round(sum(walls), 1) if walls else None,
    }
    # Fallback and retirement clauses, decided by the recorded numbers.
    if summary["review_due"] and rows and (summary["red_rate"] > 0.4
                                          or ejects > landed / 2):
        summary["recommendation"] = ("shrink batches to 2-3 lanes and fix "
                                     "the driver or ticket quality: red "
                                     "rate or eject rate too high after "
                                     f"{REVIEW_AFTER_LANES} landed lanes; "
                                     "never fall back to serial "
                                     "one-lane-at-a-time gating")
    elif len(depths) >= 10 and \
            summary["avg_queue_depth_last10"] < RETIRE_QUEUE_THRESHOLD:
        # The last-ten window must actually be full: one thin batch
        # is not evidence the queue should retire.
        summary["recommendation"] = ("retire the queue: average queue depth "
                                     f"below {RETIRE_QUEUE_THRESHOLD}; "
                                     "batch-of-1 is the same protocol "
                                     "without the driver overhead")
    else:
        summary["recommendation"] = "keep batching"
    return summary


# ---------------------------------------------------------------- promotion

def remote_main(repo, remote, main_branch):
    out = git_out(repo, "ls-remote", remote, f"refs/heads/{main_branch}")
    if not out:
        raise Halt(f"remote {remote} has no {main_branch}; halting")
    return out.split()[0]


def remote_branch_tip(repo, remote, branch):
    out = git_out(repo, "ls-remote", remote, f"refs/heads/{branch}")
    return out.split()[0] if out else None


def assert_lane_tips(repo, remote, lanes):
    """Every lane branch tip on the remote must still be exactly the
    ticket head. A branch that advanced after its ticket was issued
    carries work the critic never saw and the gate never gated:
    landing the stale head and deleting the branch would silently
    lose that work. Halt instead, branch intact."""
    for lane in lanes:
        tip = remote_branch_tip(repo, remote, lane["branch"])
        if tip != lane["head_sha"]:
            raise Halt(
                f"stale ticket: {lane['lane_id']} branch "
                f"{lane['branch']} tip is {tip}, ticket head_sha is "
                f"{lane['head_sha']}; promotion cancelled, branch "
                "left intact, re-ticket at the real head")


def delete_lane_branches(repo, manifest, manifest_path, remote):
    """Delete landed lane branches, idempotently. The tip is
    re-checked immediately before each deletion: a branch that moved
    after promotion is never deleted (its new work is not on main);
    it is recorded as a warning for the coordinator instead."""
    warnings = manifest.setdefault("branch_delete_warnings", [])
    for lane in manifest["included"]:
        if lane.get("branch_deleted"):
            continue
        tip = remote_branch_tip(repo, remote, lane["branch"])
        if tip is None:
            lane["branch_deleted"] = True
        elif tip != lane["head_sha"]:
            lane["branch_deleted"] = False
            lane["branch_delete_skipped"] = (
                f"branch tip {tip} != ticket head {lane['head_sha']}; "
                "left intact, new work is not on main")
            warning = {"lane_id": lane["lane_id"],
                       "branch": lane["branch"],
                       "reason": lane["branch_delete_skipped"]}
            if warning not in warnings:
                warnings.append(warning)
        else:
            git(repo, "push", remote, "--delete", lane["branch"],
                check=False)
            lane["branch_deleted"] = \
                remote_branch_tip(repo, remote, lane["branch"]) is None
        write_manifest(manifest_path, manifest)
    return warnings


def ledger_row(manifest, lane):
    """One row in the fixes ledger's real 3-column shape:
    | Fix | Lane | Status |. Landed on main is not shipped in a
    release, and the row says so."""
    fix = str(lane.get("fix_summary") or lane["lane_id"]) \
        .replace("|", "/").strip()
    target = f", target {lane['release']}" if lane.get("release") else ""
    return (f"| {fix} | {lane['lane_id']} ({lane['branch']}, "
            f"main {manifest['main_sha'][:12]}, "
            f"batch {manifest['batch_id']}) | "
            f"IN MAIN (landed on main "
            f"{manifest['main_sha'][:12]}{target}; "
            f"not yet released) |")


def complete_side_effects(repo, manifest, manifest_path, remote,
                          push, delete_branches, ledger_path,
                          report_path, metrics_path):
    """Finish everything promotion owes, idempotently: lane branch
    deletion, ledger rows, batch report, metrics row, staging ref
    cleanup. Safe to re-run from recovery after a crash in any of
    these steps; nothing is appended or deleted twice."""
    if push and delete_branches:
        delete_lane_branches(repo, manifest, manifest_path, remote)
    report = write_ledger_and_report(manifest, ledger_path, report_path)
    append_metrics(metrics_path, manifest)
    delete_staging_refs(repo, [manifest.get("staging_branch")])
    manifest["side_effects_complete"] = True
    write_manifest(manifest_path, manifest)
    return report


def promote(repo, manifest, manifest_path, remote, main_branch, push):
    """Fast-forward main to exactly the gated SHA. Every assertion here
    is binding; any mismatch cancels promotion and halts the queue."""
    gated = manifest.get("gated_sha")
    staging = manifest.get("staging_tip")
    if not gated or gated != staging:
        raise Halt(f"gated SHA {gated} != staging tip {staging}; "
                   "promotion cancelled, queue halted for escalation")
    expected_prev = manifest["base_main_sha"]
    if not is_ancestor(repo, expected_prev, gated):
        raise Halt("previous main is not an ancestor of the gated SHA; "
                   "promotion cancelled")
    if push:
        # Re-assert lane tips at promotion time too: a branch may
        # have advanced while the gate was running.
        assert_lane_tips(repo, remote, manifest["included"])
        current = remote_main(repo, remote, main_branch)
        if current != expected_prev:
            raise Halt(f"remote main moved: {current} != expected previous "
                       f"main {expected_prev}; promotion cancelled, "
                       "requeue against the new main")
        # Plain push of an ancestor-descendant ref: git itself rejects
        # anything that is not a fast-forward. Never --force.
        git(repo, "push", remote, f"{gated}:refs/heads/{main_branch}")
        after = remote_main(repo, remote, main_branch)
        if after != gated:
            raise Halt(f"SHA proof failure: main is {after} after push, "
                       f"gated SHA was {gated}; escalate immediately")
        manifest["main_sha"] = after
    else:
        manifest["main_sha"] = gated
    assert manifest["main_sha"] == gated, "gated SHA != main SHA"
    manifest["state"] = "promoted"
    write_manifest(manifest_path, manifest)
    # Branch deletion, ledger, report, and metrics are the caller's
    # complete_side_effects step, so recovery can finish them
    # idempotently after a crash anywhere past this point.


def write_ledger_and_report(manifest, ledger_path, report_path):
    """Ledger rows are appended idempotently (exact-row dedupe, so
    recovery after a crash mid-append never duplicates a row) and
    match the ledger's 3-column Fix | Lane | Status table. The
    report is rewritten whole, which is idempotent by construction."""
    if ledger_path:
        existing = Path(ledger_path).read_text() \
            if Path(ledger_path).exists() else ""
        lines = [row for row in (ledger_row(manifest, lane)
                                 for lane in manifest["included"])
                 if row not in existing]
        if lines:
            Path(ledger_path).parent.mkdir(parents=True, exist_ok=True)
            with open(ledger_path, "a") as fh:
                fh.write("\n".join(lines) + "\n")
    report = {
        "batch_id": manifest["batch_id"],
        "merged": [l["lane_id"] for l in manifest["included"]],
        "ejected": manifest.get("ejects", []),
        "gate": "green" if manifest.get("gated_sha") else "not run",
        "red": bool(manifest.get("red")),
        "gated_sha": manifest.get("gated_sha"),
        "main_sha": manifest.get("main_sha"),
        "sha_proof": manifest.get("gated_sha") == manifest.get("main_sha"),
        "branches_deleted": [l["branch"] for l in manifest["included"]
                             if l.get("branch_deleted")],
        "branch_delete_warnings":
            manifest.get("branch_delete_warnings", []),
        "changelog": [f"+ {l.get('fix_summary') or l['lane_id']}"
                      for l in manifest["included"]],
    }
    if report_path:
        Path(report_path).parent.mkdir(parents=True, exist_ok=True)
        Path(report_path).write_text(json.dumps(report, indent=2) + "\n")
    return report


# ---------------------------------------------------------------- commands

def cmd_plan(args):
    queue = json.loads(Path(args.queue).read_text())
    batch, rejected, waiting = select_batch(
        queue, args.main_branch, args.batch_size, args.flush_minutes)
    print(json.dumps({"batch": [t["lane_id"] for t in batch],
                      "rejected": rejected, "waiting": waiting,
                      "mode": "batch-of-1-immediate"
                      if len(batch) <= 1 and not waiting else "batch"},
                     indent=2))
    if rejected and not batch:
        return 2
    return 3 if waiting else 0


def cmd_run(args):
    repo = Path(args.repo)
    queue = json.loads(Path(args.queue).read_text())
    batch, rejected, waiting = select_batch(
        queue, args.main_branch, args.batch_size, args.flush_minutes)
    if rejected:
        print(f"rejected tickets (never queued): {json.dumps(rejected)}")
    if waiting:
        print(waiting)
        return 3
    if not batch:
        print("queue empty, nothing to run")
        return 2
    if not args.dry_run and not args.gate_cmd:
        raise Halt("--gate-cmd is required for a real run; refusing to "
                   "promote an ungated tree")
    batch_id = args.batch_id or datetime.now().strftime("%Y%m%d-%H%M%S")
    manifest_path = Path(args.manifest)
    if manifest_path.exists():
        raise Halt(f"manifest {manifest_path} already exists; recover "
                   "from it or choose a new batch, never overwrite state")
    # Fetch first: tickets are checked against the real remote heads.
    if not args.no_fetch:
        git(repo, "fetch", args.remote, args.main_branch,
            *[t["branch"] for t in batch])
    base = git_out(repo, "rev-parse", f"{args.remote}/{args.main_branch}") \
        if not args.no_fetch else git_out(repo, "rev-parse", args.main_branch)
    if args.expected_main and base != args.expected_main:
        raise Halt(f"main is {base}, expected {args.expected_main}; halting")
    # The remote branch tip must be exactly the ticket head, checked
    # right after fetch: a branch that advanced after ticketing is a
    # stale ticket, and landing its old head would lose the new work
    # when the branch is deleted. (With --no-fetch there is no remote
    # truth to check; promote() still asserts before pushing.)
    if not args.no_fetch:
        assert_lane_tips(repo, args.remote, batch)
    for lane in batch:
        head = git_out(repo, "rev-parse", lane["head_sha"], check=False)
        if head != lane["head_sha"]:
            raise Halt(f"{lane['lane_id']} head {lane['head_sha']} not in "
                       "repo; halting fail-closed")
    manifest = {
        "schema": SCHEMA, "batch_id": batch_id, "created_at": now_iso(),
        "state": "staging", "base_main_sha": base,
        "expected_prev_main": base, "lanes": batch,
        # Depth counts ticketed lanes only; rejected tickets are not
        # queue depth.
        "queue_depth": len(queue.get("lanes", [])) - len(rejected),
        "included": [], "ejects": [], "gate_runs": [], "red": False,
    }
    # Merge-tree precheck before staging or any gate: lanes are
    # checked in order against the cumulative merge of the lanes
    # before them (scripts/check-merge-tree.py). A conflicting lane
    # is ejected whole, branch intact, before the gate is paid for;
    # the rest of the batch proceeds. A precheck error halts
    # fail-closed: an unchecked lane is never treated as clean.
    precheck_started = time.time()
    precheck, precheck_code = _load_precheck()(
        repo, base, [(lane["lane_id"], lane["head_sha"])
                     for lane in batch])
    manifest["precheck_wall_s"] = round(
        time.time() - precheck_started, 3)
    manifest["precheck"] = precheck
    if precheck_code == 2:
        write_manifest(manifest_path, manifest)
        raise Halt(f"merge-tree precheck failed: "
                   f"{precheck.get('error')}; halting fail-closed")
    verdicts = {v["lane_id"]: v for v in precheck["lanes"]}
    manifest["precheck_ejects"] = precheck["ejected"]
    for lane in batch:
        verdict = verdicts[lane["lane_id"]]
        if verdict["verdict"] == "clean":
            continue
        if verdict["verdict"] == "already-ancestor":
            reason = ("already ancestor of staging tip "
                      "(merge-tree precheck)")
        else:
            reason = ("conflict against staging tip "
                      "(merge-tree precheck, ejected before gate); "
                      "returned to worker to merge current main "
                      "and requeue")
        manifest["ejects"].append({
            "lane_id": lane["lane_id"], "branch": lane["branch"],
            "head_sha": lane["head_sha"], "reason": reason,
            "conflicted_files": verdict["conflicted_files"]})
    batch = [lane for lane in batch
             if verdicts[lane["lane_id"]]["verdict"] == "clean"]
    write_manifest(manifest_path, manifest)
    if not batch:
        manifest["state"] = "halted"
        write_manifest(manifest_path, manifest)
        append_metrics(args.metrics, manifest)
        raise Halt("merge-tree precheck ejected every lane; "
                   "nothing to gate or promote")
    evidence = Path(args.evidence_dir or f"merge-queue-evidence/{batch_id}")
    worktree_parent = Path(tempfile.mkdtemp(prefix="mq-worktrees-"))
    lanes = list(batch)
    try:
        while True:
            tip, included, ejects, merges, staging_branch = build_staging(
                repo, base, lanes, worktree_parent, batch_id)
            manifest["ejects"].extend(
                e for e in ejects
                if e["lane_id"] not in {x["lane_id"] for x in manifest["ejects"]})
            manifest["included"] = included
            manifest["merge_commits"] = merges
            manifest["staging_tip"] = tip
            previous_staging = manifest.get("staging_branch")
            manifest["staging_branch"] = staging_branch
            write_manifest(manifest_path, manifest)
            if previous_staging and previous_staging != staging_branch:
                # Superseded red staging tree: its ref is dead weight
                # once the remainder is re-staged.
                delete_staging_refs(repo, [previous_staging])
            verify_ancestry(repo, base, tip, included, merges)
            if args.dry_run:
                manifest["state"] = "dry-run"
                write_manifest(manifest_path, manifest)
                delete_staging_refs(repo, [staging_branch])
                print(json.dumps({
                    "dry_run": True, "batch_id": batch_id, "base": base,
                    "would_gate_tip": tip,
                    "included": [l["lane_id"] for l in included],
                    "ejected": manifest["ejects"],
                    "ancestry_verified": True}, indent=2))
                return 0
            if not included:
                raise Halt("every lane ejected; nothing to gate or promote")
            gate = run_gate(args.gate_cmd, repo, tip, base, evidence,
                            batch_id, "batch", worktree_parent)
            manifest["gate_runs"].append(gate)
            manifest["last_failing"] = gate["failing"]
            write_manifest(manifest_path, manifest)
            if not gate["green"]:
                manifest["red"] = True
                # Re-run the failed shard once before bisecting: flake
                # filter, same idea as the test classifier isolation rerun.
                rerun_template = args.rerun_cmd or args.gate_cmd
                rerun = run_gate(rerun_template, repo, tip, base,
                                 evidence / "rerun", batch_id, "rerun",
                                 worktree_parent)
                manifest["gate_runs"].append(rerun)
                write_manifest(manifest_path, manifest)
                if rerun["green"]:
                    manifest["flake_rerun_green"] = True
                    gate = rerun
                else:
                    guilty, _ = bisect(
                        repo, base, included, args.gate_cmd, evidence,
                        batch_id, manifest, manifest_path, worktree_parent)
                    already_ejected = {e["lane_id"]
                                       for e in manifest["ejects"]}
                    for lane in included:
                        if lane["lane_id"] in guilty and \
                                lane["lane_id"] not in already_ejected:
                            manifest["ejects"].append({
                                "lane_id": lane["lane_id"],
                                "branch": lane["branch"],
                                "head_sha": lane["head_sha"],
                                "reason": "gate red; bisect isolated this "
                                          "lane (see bisect/interactions "
                                          "in manifest)",
                                "failing": manifest.get("last_failing", []),
                                "base": base,
                                "merge_order": [l["branch"] for l in included]})
                    lanes = [l for l in included
                             if l["lane_id"] not in guilty]
                    write_manifest(manifest_path, manifest)
                    if not lanes:
                        raise Halt("bisect ejected every lane; main "
                                   "untouched, queue halted for review")
                    continue  # re-stage remainder, re-gate final tree
            manifest["gated_sha"] = tip
            manifest["state"] = "gated-green"
            write_manifest(manifest_path, manifest)
            break
        promote(repo, manifest, manifest_path, args.remote,
                args.main_branch, push=not args.no_push)
        report = complete_side_effects(
            repo, manifest, manifest_path, args.remote,
            push=not args.no_push,
            delete_branches=not args.keep_branches,
            ledger_path=args.ledger, report_path=args.report,
            metrics_path=args.metrics)
        print(json.dumps(report, indent=2))
        return 0
    except Halt:
        # A halt after promotion must not erase the promoted state:
        # recovery finishes the side effects from it. Any earlier
        # halt is recorded as halted (a gated-green tree whose push
        # never happened requeues; see cmd_recover for the crash
        # window where the push did happen).
        if manifest.get("state") != "promoted":
            manifest["state"] = "halted"
        write_manifest(manifest_path, manifest)
        append_metrics(args.metrics, manifest)
        raise


def cmd_verify_manifest(args):
    manifest = read_manifest(args.manifest)
    repo = Path(args.repo)
    if manifest.get("staging_tip") and manifest.get("included") is not None:
        verify_ancestry(repo, manifest["base_main_sha"],
                        manifest["staging_tip"], manifest["included"],
                        manifest.get("merge_commits", []))
    if manifest.get("gated_sha") and manifest.get("main_sha"):
        if manifest["gated_sha"] != manifest["main_sha"]:
            raise Halt("gated SHA != main SHA in manifest; escalate")
    print(json.dumps({"manifest_ok": True, "batch_id": manifest["batch_id"],
                      "state": manifest["state"],
                      "gated_sha": manifest.get("gated_sha"),
                      "main_sha": manifest.get("main_sha")}, indent=2))
    return 0


def cmd_recover(args):
    """Recovery from the recorded manifest only. Any state the manifest
    cannot prove halts; nothing is guessed. Both crash windows around
    promotion recover:

    - crash after the push but before state=promoted was written
      (manifest still gated-green, remote main == gated SHA, or a
      descendant containing it): the promotion factually happened, so
      record it and complete the side effects idempotently;
    - crash after state=promoted but before branch deletion, ledger,
      report, or metrics finished: complete them idempotently.

    A gated-green batch whose main never moved promotes normally. A
    main that moved somewhere not containing the gated SHA halts."""
    manifest = read_manifest(args.manifest)
    repo = Path(args.repo)
    manifest_path = Path(args.manifest)
    state = manifest["state"]
    gated = manifest.get("gated_sha")
    if state in ("promoted", "gated-green", "halted") and gated:
        if not args.no_push:
            # Make sure a descendant main is present locally for the
            # ancestry proof.
            git(repo, "fetch", args.remote, args.main_branch,
                check=False)
            current = remote_main(repo, args.remote, args.main_branch)
        else:
            current = manifest.get("main_sha") or gated
        contains_gated = current == gated or \
            is_ancestor(repo, gated, current)
        if state == "promoted" or contains_gated:
            if not contains_gated:
                raise Halt("manifest says promoted but main does not "
                           "contain the gated SHA; escalate, do not "
                           "repair by hand")
            verify_ancestry(repo, manifest["base_main_sha"],
                            manifest["staging_tip"],
                            manifest["included"],
                            manifest.get("merge_commits", []))
            if state != "promoted":
                manifest["recovered_from_state"] = state
            manifest["main_sha"] = gated
            manifest["state"] = "promoted"
            manifest["recovered_remote_main"] = current
            write_manifest(manifest_path, manifest)
            report = complete_side_effects(
                repo, manifest, manifest_path, args.remote,
                push=not args.no_push,
                delete_branches=not args.keep_branches,
                ledger_path=args.ledger, report_path=args.report,
                metrics_path=args.metrics)
            print(json.dumps(report, indent=2))
            return 0
        if state == "gated-green" and \
                current == manifest["base_main_sha"]:
            verify_ancestry(repo, manifest["base_main_sha"],
                            manifest["staging_tip"],
                            manifest["included"],
                            manifest.get("merge_commits", []))
            promote(repo, manifest, manifest_path, args.remote,
                    args.main_branch, push=not args.no_push)
            report = complete_side_effects(
                repo, manifest, manifest_path, args.remote,
                push=not args.no_push,
                delete_branches=not args.keep_branches,
                ledger_path=args.ledger, report_path=args.report,
                metrics_path=args.metrics)
            print(json.dumps(report, indent=2))
            return 0
        raise Halt(f"remote main is {current}, neither the expected "
                   f"previous main {manifest['base_main_sha']} nor "
                   f"the gated SHA {gated} (or a descendant of it); "
                   "promotion cancelled, requeue against the new main")
    raise Halt(f"manifest state {state!r} cannot be recovered into a "
               "promotion; main untouched, requeue the lanes with fresh "
               "tickets. No manual shortcut.")


def cmd_metrics(args):
    print(json.dumps(metrics_summary(args.metrics), indent=2))
    return 0


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = p.add_subparsers(dest="command", required=True)

    def common(sp):
        sp.add_argument("--main-branch", default="main")
        sp.add_argument("--batch-size", type=int, default=BATCH_SIZE)
        sp.add_argument("--flush-minutes", type=int, default=FLUSH_MINUTES)

    sp = sub.add_parser("plan"); common(sp)
    sp.add_argument("--queue", required=True); sp.set_defaults(fn=cmd_plan)

    sp = sub.add_parser("run"); common(sp)
    sp.add_argument("--repo", required=True)
    sp.add_argument("--queue", required=True)
    sp.add_argument("--manifest", required=True)
    sp.add_argument("--gate-cmd", default=None,
                    help="template with {tip} {base} {evidence_dir} {batch_id}")
    sp.add_argument("--rerun-cmd", default=None,
                    help="failed-shard rerun template; default: gate cmd")
    sp.add_argument("--evidence-dir", default=None)
    sp.add_argument("--batch-id", default=None)
    sp.add_argument("--remote", default="origin")
    sp.add_argument("--expected-main", default=None)
    sp.add_argument("--ledger", default=None)
    sp.add_argument("--report", default=None)
    sp.add_argument("--metrics", default=None)
    sp.add_argument("--dry-run", action="store_true")
    sp.add_argument("--no-fetch", action="store_true")
    sp.add_argument("--no-push", action="store_true")
    sp.add_argument("--keep-branches", action="store_true")
    sp.set_defaults(fn=cmd_run)

    sp = sub.add_parser("verify-manifest")
    sp.add_argument("--repo", required=True)
    sp.add_argument("--manifest", required=True)
    sp.set_defaults(fn=cmd_verify_manifest)

    sp = sub.add_parser("recover")
    sp.add_argument("--repo", required=True)
    sp.add_argument("--manifest", required=True)
    sp.add_argument("--remote", default="origin")
    sp.add_argument("--main-branch", default="main")
    sp.add_argument("--ledger", default=None)
    sp.add_argument("--report", default=None)
    sp.add_argument("--metrics", default=None)
    sp.add_argument("--no-push", action="store_true")
    sp.add_argument("--keep-branches", action="store_true")
    sp.set_defaults(fn=cmd_recover)

    sp = sub.add_parser("metrics")
    sp.add_argument("--metrics", required=True)
    sp.set_defaults(fn=cmd_metrics)

    args = p.parse_args(argv)
    try:
        return args.fn(args)
    except Halt as exc:
        print(f"HALT (fail-closed): {exc}", file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
