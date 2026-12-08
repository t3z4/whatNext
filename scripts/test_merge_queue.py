#!/usr/bin/env python3
"""Synthetic tests for scripts/merge_queue.py. Stdlib only.

Builds throwaway git repos with a bare remote and proves: green batch
promotion with gated SHA == main SHA, ancestry verification, conflict
eject, red bisect eject, interaction recording, tampered manifest
halt, batch-of-1 immediate close on a thin queue, ticket rejection,
stale-ticket head halt, both recovery crash windows with idempotent
side effects, parallel bisect worktree isolation, bisect staging
ejects, batch-size cap, retirement window, 3-column ledger rows,
staging ref cleanup, and the gate wrapper's baseline adjudication.
Run on a worker box, never as release evidence by itself:
  python3 -m unittest scripts.test_merge_queue  (from repo root)
or: python3 scripts/test_merge_queue.py
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import merge_queue as mq
import merge_queue_gate as mqg

ENV = dict(os.environ, GIT_AUTHOR_NAME="t3z4",
           GIT_AUTHOR_EMAIL="334409533+t3z4@users.noreply.github.com",
           GIT_COMMITTER_NAME="t3z4",
           GIT_COMMITTER_EMAIL="334409533+t3z4@users.noreply.github.com")

GATE = ("python3 -c \"import subprocess,sys; "
        "out=subprocess.run(['git','grep','-l','BAD','{tip}'],"
        "capture_output=True,text=True).stdout; "
        "print('FAIL synthetic_bad' if out else 'ok'); "
        "sys.exit(1 if out else 0)\"")


def sh(cwd, *args):
    r = subprocess.run(args, cwd=cwd, env=ENV, capture_output=True, text=True)
    assert r.returncode == 0, (args, r.stdout, r.stderr)
    return r.stdout.strip()


class QueueTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="mq-test-"))
        self.remote = self.tmp / "remote.git"
        sh(self.tmp, "git", "init", "--bare", "-b", "main", str(self.remote))
        self.repo = self.tmp / "repo"
        sh(self.tmp, "git", "clone", str(self.remote), str(self.repo))
        (self.repo / "base.txt").write_text("base\n")
        sh(self.repo, "git", "add", ".")
        sh(self.repo, "git", "commit", "-m", "chore: base")
        sh(self.repo, "git", "push", "origin", "main")
        self.base = sh(self.repo, "git", "rev-parse", "HEAD")

    def lane(self, name, filename, content, priority=10):
        sh(self.repo, "git", "checkout", "-b", name, "main")
        (self.repo / filename).write_text(content)
        sh(self.repo, "git", "add", ".")
        sh(self.repo, "git", "commit", "-m", f"feat: {name}")
        head = sh(self.repo, "git", "rev-parse", "HEAD")
        sh(self.repo, "git", "push", "origin", name)
        sh(self.repo, "git", "checkout", "main")
        return {"lane_id": name, "branch": name, "head_sha": head,
                "fix_summary": f"fix {name}", "release": "v0.7.0",
                "priority": priority,
                "queued_at": "2026-12-08T13:00:00+08:00",
                "phase0": {"status": "green", "evidence": "phase0.log"},
                "critic": {"verdict": "PASS", "critic_id": "critic-1",
                           "evidence": "critic.md"},
                "pr": {"number": 1, "url": "https://example.invalid/1",
                       "mergeable": True, "base": "main"},
                "docs_sync": True}

    def run_queue(self, lanes, extra=(), preparing=0):
        queue = self.tmp / "queue.json"
        queue.write_text(json.dumps({"lanes": lanes, "preparing": preparing}))
        manifest = self.tmp / "manifest.json"
        report = self.tmp / "report.json"
        metrics = self.tmp / "metrics.jsonl"
        code = mq.main(["run", "--repo", str(self.repo), "--queue", str(queue),
                        "--manifest", str(manifest), "--gate-cmd", GATE,
                        "--evidence-dir", str(self.tmp / "evidence"),
                        "--report", str(report), "--metrics", str(metrics),
                        "--ledger", str(self.tmp / "ledger.md"), *extra])
        return code, manifest, report, metrics

    def remote_main(self):
        return sh(self.tmp, "git", "--git-dir", str(self.remote),
                  "rev-parse", "main")

    def test_green_batch_gated_sha_equals_main_sha(self):
        lanes = [self.lane("feat/a", "a.txt", "a\n", 1),
                 self.lane("feat/b", "b.txt", "b\n", 2)]
        code, manifest_path, report_path, _ = self.run_queue(lanes)
        self.assertEqual(code, 0)
        manifest = mq.read_manifest(manifest_path)
        self.assertEqual(manifest["state"], "promoted")
        self.assertEqual(manifest["gated_sha"], manifest["main_sha"])
        self.assertEqual(self.remote_main(), manifest["gated_sha"])
        for lane in lanes:  # ancestry proof, lane by lane
            self.assertTrue(mq.is_ancestor(self.repo, lane["head_sha"],
                                           self.remote_main()))
            gone = sh(self.tmp, "git", "--git-dir", str(self.remote),
                      "branch", "--list", lane["branch"])
            self.assertEqual(gone, "")  # branch deleted after landing
        report = json.loads(report_path.read_text())
        self.assertTrue(report["sha_proof"])

    def test_dry_run_gates_nothing_and_pushes_nothing(self):
        lanes = [self.lane("feat/a", "a.txt", "a\n")]
        code, manifest_path, _, _ = self.run_queue(lanes, extra=["--dry-run"])
        self.assertEqual(code, 0)
        self.assertEqual(self.remote_main(), self.base)
        self.assertEqual(mq.read_manifest(manifest_path)["state"], "dry-run")

    def test_conflict_lane_ejected_explicitly_rest_lands(self):
        # Both lanes rewrite the same line: each merges cleanly against
        # main, the second conflicts against staging and is ejected.
        lanes = [self.lane("feat/a", "base.txt", "from a\n", 1),
                 self.lane("feat/b", "base.txt", "from b\n", 2)]
        code, manifest_path, _, _ = self.run_queue(lanes)
        self.assertEqual(code, 0)
        manifest = mq.read_manifest(manifest_path)
        self.assertEqual([l["lane_id"] for l in manifest["included"]],
                         ["feat/a"])
        self.assertEqual(manifest["ejects"][0]["lane_id"], "feat/b")
        self.assertIn("conflict", manifest["ejects"][0]["reason"])
        still = sh(self.tmp, "git", "--git-dir", str(self.remote),
                   "branch", "--list", "feat/b")
        self.assertIn("feat/b", still)  # ejected branch intact

    def test_red_batch_bisects_and_ejects_guilty(self):
        lanes = [self.lane("feat/good", "good.txt", "good\n", 1),
                 self.lane("feat/bad", "bad.txt", "BAD\n", 2),
                 self.lane("feat/good2", "good2.txt", "good\n", 3)]
        code, manifest_path, _, metrics = self.run_queue(lanes)
        self.assertEqual(code, 0)
        manifest = mq.read_manifest(manifest_path)
        self.assertTrue(manifest["red"])
        self.assertEqual(sorted(l["lane_id"] for l in manifest["included"]),
                         ["feat/good", "feat/good2"])
        self.assertIn("feat/bad",
                      [e["lane_id"] for e in manifest["ejects"]])
        self.assertEqual(manifest["gated_sha"], self.remote_main())
        row = json.loads(metrics.read_text().splitlines()[-1])
        self.assertTrue(row["red"])
        self.assertEqual(row["lanes_landed"], 2)

    def test_tampered_manifest_halts_fail_closed(self):
        lanes = [self.lane("feat/a", "a.txt", "a\n")]
        code, manifest_path, _, _ = self.run_queue(lanes, extra=["--dry-run"])
        self.assertEqual(code, 0)
        data = json.loads(manifest_path.read_text())
        data["staging_tip"] = "0" * 40  # tamper without fixing checksum
        manifest_path.write_text(json.dumps(data))
        with self.assertRaises(mq.Halt):
            mq.read_manifest(manifest_path)
        code = mq.main(["verify-manifest", "--repo", str(self.repo),
                        "--manifest", str(manifest_path)])
        self.assertEqual(code, 4)
        self.assertEqual(self.remote_main(), self.base)

    def test_thin_queue_batch_of_one_closes_immediately(self):
        lane = self.lane("feat/a", "a.txt", "a\n")
        batch, rejected, waiting = mq.select_batch(
            {"lanes": [lane], "preparing": 0}, "main")
        self.assertEqual([t["lane_id"] for t in batch], ["feat/a"])
        self.assertIsNone(waiting)
        # Same lane, more coming, timer not expired: waits for flush.
        _, _, waiting = mq.select_batch(
            {"lanes": [lane], "preparing": 3}, "main",
            now=mq.parse_time("2026-12-08T13:05:00+08:00"))
        self.assertIsNotNone(waiting)

    def test_ticket_without_critic_pass_never_queues(self):
        lane = self.lane("feat/a", "a.txt", "a\n")
        lane["critic"] = {"verdict": "FAIL", "critic_id": "c",
                          "evidence": "x"}
        batch, rejected, _ = mq.select_batch({"lanes": [lane]}, "main")
        self.assertEqual(batch, [])
        self.assertTrue(rejected)

    def test_fifo_by_priority_then_queue_time(self):
        lanes = [self.lane("feat/late", "l.txt", "l\n", 5),
                 self.lane("feat/first", "f.txt", "f\n", 1)]
        batch, _, _ = mq.select_batch({"lanes": lanes}, "main")
        self.assertEqual([t["lane_id"] for t in batch],
                         ["feat/first", "feat/late"])

    # --- critic regressions (RIF-276 FAIL fixes) ---

    def recover(self, manifest):
        return mq.main(["recover", "--repo", str(self.repo),
                        "--manifest", str(manifest),
                        "--ledger", str(self.tmp / "ledger.md"),
                        "--report", str(self.tmp / "report.json"),
                        "--metrics", str(self.tmp / "metrics.jsonl")])

    def test_stale_ticket_head_halts_branch_intact(self):
        lane = self.lane("feat/a", "a.txt", "a\n")
        # Branch advances after the ticket was issued.
        sh(self.repo, "git", "checkout", "feat/a")
        (self.repo / "extra.txt").write_text("extra\n")
        sh(self.repo, "git", "add", ".")
        sh(self.repo, "git", "commit", "-m", "feat: extra")
        extra = sh(self.repo, "git", "rev-parse", "HEAD")
        sh(self.repo, "git", "push", "origin", "feat/a")
        sh(self.repo, "git", "checkout", "main")
        code, _, _, _ = self.run_queue([lane])
        self.assertEqual(code, 4)
        self.assertEqual(self.remote_main(), self.base)
        tip = sh(self.tmp, "git", "--git-dir", str(self.remote),
                 "rev-parse", "feat/a")
        self.assertEqual(tip, extra)  # unmerged work not deleted

    def _crash_window(self, state):
        lane = self.lane("feat/a", "a.txt", "a\n")
        code, manifest_path, _, _ = self.run_queue([lane])
        self.assertEqual(code, 0)
        gated = self.remote_main()
        # Rewind to the crash moment: side effects undone, lane
        # branch back on the remote, manifest at the crash state.
        for name in ("ledger.md", "report.json", "metrics.jsonl"):
            (self.tmp / name).unlink(missing_ok=True)
        sh(self.repo, "git", "push", "origin",
           f"{lane['head_sha']}:refs/heads/feat/a")
        manifest = mq.read_manifest(manifest_path)
        manifest["state"] = state
        manifest.pop("side_effects_complete", None)
        for included in manifest["included"]:
            included.pop("branch_deleted", None)
        if state == "gated-green":
            manifest.pop("main_sha", None)
        mq.write_manifest(manifest_path, manifest)
        self.assertEqual(self.recover(manifest_path), 0)
        manifest = mq.read_manifest(manifest_path)
        self.assertEqual(manifest["state"], "promoted")
        self.assertEqual(manifest["main_sha"], gated)
        gone = sh(self.tmp, "git", "--git-dir", str(self.remote),
                  "branch", "--list", "feat/a")
        self.assertEqual(gone, "")
        ledger = (self.tmp / "ledger.md").read_text().strip().splitlines()
        self.assertEqual(len(ledger), 1)
        self.assertTrue((self.tmp / "report.json").exists())
        metrics = (self.tmp / "metrics.jsonl").read_text().strip() \
            .splitlines()
        self.assertEqual(len(metrics), 1)
        # Idempotent: recovering again duplicates nothing.
        self.assertEqual(self.recover(manifest_path), 0)
        self.assertEqual(len((self.tmp / "ledger.md").read_text()
                             .strip().splitlines()), 1)
        self.assertEqual(len((self.tmp / "metrics.jsonl").read_text()
                             .strip().splitlines()), 1)

    def test_recover_crash_after_push_before_promoted(self):
        self._crash_window("gated-green")

    def test_recover_crash_after_promoted_before_side_effects(self):
        self._crash_window("promoted")

    def test_interaction_ejects_last_lane_and_records_set(self):
        lanes = [self.lane("feat/a", "a.txt", "AAA\n", 1),
                 self.lane("feat/b", "b.txt", "BBB\n", 2)]
        gate = ("python3 -c \"import subprocess,sys; "
                "o=subprocess.run(['git','grep','-l','AAA','{tip}'],"
                "capture_output=True,text=True).stdout; "
                "p=subprocess.run(['git','grep','-l','BBB','{tip}'],"
                "capture_output=True,text=True).stdout; "
                "print('FAIL combo' if o and p else 'ok'); "
                "sys.exit(1 if o and p else 0)\"")
        queue = self.tmp / "queue.json"
        queue.write_text(json.dumps({"lanes": lanes, "preparing": 0}))
        manifest_path = self.tmp / "manifest.json"
        code = mq.main(["run", "--repo", str(self.repo),
                        "--queue", str(queue),
                        "--manifest", str(manifest_path),
                        "--gate-cmd", gate,
                        "--evidence-dir", str(self.tmp / "evidence")])
        self.assertEqual(code, 0)
        manifest = mq.read_manifest(manifest_path)
        self.assertEqual([l["lane_id"] for l in manifest["included"]],
                         ["feat/a"])
        self.assertEqual(manifest["interactions"][0]["lane_set"],
                         ["feat/a", "feat/b"])
        self.assertEqual(manifest["interactions"][0]["ejected"],
                         "feat/b")

    def test_parallel_gates_get_isolated_worktrees(self):
        import concurrent.futures
        a = self.lane("feat/a", "a.txt", "a\n", 1)
        b = self.lane("feat/b", "b.txt", "b\n", 2)
        # Each gate stamps its cwd and sleeps; a shared cwd would let
        # the other half overwrite the stamp (or the checkout).
        gate = ("python3 -c \"import pathlib,subprocess,sys,time; "
                "pathlib.Path('marker.txt').write_text('{tip}'); "
                "time.sleep(0.3); "
                "head=subprocess.run(['git','rev-parse','HEAD'],"
                "capture_output=True,text=True).stdout.strip(); "
                "ok=pathlib.Path('marker.txt').read_text()=='{tip}' "
                "and head=='{tip}'; sys.exit(0 if ok else 1)\"")
        parent = self.tmp / "gate-worktrees"
        parent.mkdir()
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(
                lambda lane: mq.run_gate(
                    gate, self.repo, lane["head_sha"], self.base,
                    self.tmp / f"ev-{lane['lane_id'].replace('/', '-')}",
                    "batch", "bisect", parent), [a, b]))
        self.assertTrue(all(r["green"] for r in results), results)

    def test_bisect_staging_eject_in_half_is_guilty_not_dropped(self):
        lanes = [self.lane("feat/a", "base.txt", "from a\n", 1),
                 self.lane("feat/b", "base.txt", "from b\n", 2),
                 self.lane("feat/c", "c.txt", "c\n", 3),
                 self.lane("feat/d", "d.txt", "d\n", 4)]
        manifest = {"ejects": []}
        manifest_path = self.tmp / "bisect-manifest.json"
        mq.write_manifest(manifest_path,
                          dict(manifest, schema=mq.SCHEMA,
                               batch_id="bisect-test"))
        manifest = mq.read_manifest(manifest_path)
        parent = self.tmp / "bisect-worktrees"
        parent.mkdir()
        guilty, records = mq.bisect(
            self.repo, self.base, lanes,
            "python3 -c \"import sys; sys.exit(0)\"",
            self.tmp / "evidence", "bisect-test", manifest,
            manifest_path, parent)
        self.assertIn("feat/b", guilty)
        self.assertIn("feat/b",
                      [e["lane_id"] for e in manifest["ejects"]])
        self.assertIn("feat/b", records[0]["staging_ejects"])
        refs = sh(self.repo, "git", "branch", "--list", "mq/staging-*")
        self.assertEqual(refs, "")

    def test_batch_size_capped_and_no_serial_flag(self):
        lanes = [self.lane(f"feat/l{i}", f"l{i}.txt", "x\n", i)
                 for i in range(9)]
        batch, _, _ = mq.select_batch({"lanes": lanes, "preparing": 0},
                                      "main", batch_size=99)
        self.assertEqual(len(batch), 5)
        # --batch-size 1 is not a serial fallback: with lanes still
        # preparing it does not close a batch of one immediately.
        batch, _, waiting = mq.select_batch(
            {"lanes": lanes[:1], "preparing": 3}, "main", batch_size=1,
            now=mq.parse_time("2026-12-08T13:05:00+08:00"))
        self.assertIsNotNone(waiting)

    def test_retirement_needs_full_last_ten_window(self):
        metrics = self.tmp / "metrics.jsonl"
        row = {"batch_id": "b", "lanes_landed": 1, "red": False,
               "ejects": 0, "suspected_masking": 0, "queue_depth": 1}
        metrics.write_text(json.dumps(row) + "\n")
        self.assertNotIn("retire",
                         mq.metrics_summary(str(metrics))["recommendation"])
        metrics.write_text("".join(
            json.dumps(dict(row, batch_id=f"b{i}")) + "\n"
            for i in range(10)))
        self.assertIn("retire",
                      mq.metrics_summary(str(metrics))["recommendation"])

    def test_ledger_row_three_columns_and_staging_refs_cleaned(self):
        lanes = [self.lane("feat/a", "a.txt", "a\n")]
        code, _, _, _ = self.run_queue(lanes)
        self.assertEqual(code, 0)
        row = (self.tmp / "ledger.md").read_text().strip()
        cells = [c.strip() for c in row.strip("|").split("|")]
        self.assertEqual(len(cells), 3)
        self.assertEqual(cells[0], "fix feat/a")
        self.assertIn("feat/a", cells[1])
        self.assertIn("IN NIGHTLY", cells[2])
        self.assertIn("not yet released", cells[2])
        self.assertIn("target v0.7.0", cells[2])
        refs = sh(self.repo, "git", "branch", "--list", "mq/staging-*")
        self.assertEqual(refs, "")

    def test_ticket_without_fix_summary_never_queues(self):
        lane = self.lane("feat/a", "a.txt", "a\n")
        del lane["fix_summary"]
        batch, rejected, _ = mq.select_batch({"lanes": [lane]}, "main")
        self.assertEqual(batch, [])
        self.assertTrue(rejected)

    def _evidence(self, name, overrides=None, verdict="PASS"):
        ev = self.tmp / name
        ev.mkdir(parents=True, exist_ok=True)
        steps = dict(mqg.KNOWN_BASELINE)
        steps.update(overrides or {})
        lines = [f"step {k} exit {v}" for k, v in steps.items()]
        lines += ["note fences-ratchet new: 0",
                  "note docs new vs base: 0"]
        (ev / "summary.txt").write_text("\n".join(lines) + "\n")
        (ev / "phase0-verdict.txt").write_text(verdict + "\n")
        (ev / "meta.txt").write_text(f"head: {self.base}\n")
        (ev / "exit-code").write_text("1\n")  # raw nonzero count
        return ev

    def test_gate_wrapper_adjudication_green_and_red(self):
        ev = self._evidence("ev-green")
        green, reasons = mqg.adjudicate(ev, self.base)
        self.assertTrue(green, reasons)
        ev = self._evidence("ev-red", {"test": 1})
        green, reasons = mqg.adjudicate(ev, self.base)
        self.assertFalse(green)
        self.assertTrue(any("test" in r for r in reasons))
        ev = self._evidence("ev-abort", verdict="ABORT: new fences")
        green, _ = mqg.adjudicate(ev, self.base)
        self.assertFalse(green)

    def test_gate_wrapper_dry_run_and_fake_orchestrate(self):
        self.assertEqual(mqg.main([self.base, self.base,
                                   str(self.tmp / "ev-dry"),
                                   "--dry-run"]), 0)
        # Fake orchestrate.py: writes a baseline-green evidence bundle
        # exactly like the real one (raw exit-code 1 included).
        fake = self.tmp / "fake_orchestrate.py"
        fake.write_text(
            "import pathlib, sys\n"
            "mode, tip, base, ev = sys.argv[1:5]\n"
            "assert mode == 'new'\n"
            "ev = pathlib.Path(ev); ev.mkdir(parents=True, exist_ok=True)\n"
            f"steps = {mqg.KNOWN_BASELINE!r}\n"
            "lines = [f'step {k} exit {v}' for k, v in steps.items()]\n"
            "lines += ['note fences-ratchet new: 0',\n"
            "          'note docs new vs base: 0']\n"
            "(ev / 'summary.txt').write_text('\\n'.join(lines) + '\\n')\n"
            "(ev / 'phase0-verdict.txt').write_text('PASS\\n')\n"
            "(ev / 'meta.txt').write_text(f'head: {tip}\\n')\n"
            "(ev / 'exit-code').write_text('1\\n')\n"
            "print('RESULT new ok=True')\n")
        ev = self.tmp / "ev-fake"
        code = mqg.main([self.base, self.base, str(ev),
                         "--orchestrate", str(fake), "--no-push-tip"])
        self.assertEqual(code, 0)
        self.assertEqual((ev / "exit-code").read_text().strip(), "0")
        self.assertIn("GREEN", (ev / "adjudication.txt").read_text())


if __name__ == "__main__":
    unittest.main(verbosity=2)
