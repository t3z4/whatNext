#!/usr/bin/env python3
"""Synthetic tests for scripts/merge_queue.py. Stdlib only.

Builds throwaway git repos with a bare remote and proves: green batch
promotion with gated SHA == main SHA, ancestry verification, conflict
eject, red bisect eject, interaction recording, tampered manifest
halt, batch-of-1 immediate close on a thin queue, ticket rejection.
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


if __name__ == "__main__":
    unittest.main(verbosity=2)
