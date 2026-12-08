#!/usr/bin/env python3
"""Synthetic proof for the gate speed lane (worker box, stdlib only).

Covers the parts that must never shrink the gate: test-partition
aggregation fails closed on a missing partition, summary assembly
keeps the 13-step shape and baseline notes, the merge-tree
precheck ejects exactly the conflicting lane, cache stats parse,
and batch metrics carry gate wall time. No box, no cargo: run it
anywhere python3 and git exist.

  python3 scripts/test_gate_orchestrate.py
"""
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


gate = load("gate_orchestrate", "gate_orchestrate.py")
precheck_mod = load("check_merge_tree", "check-merge-tree.py")
mq = load("merge_queue", "merge_queue.py")


class PartitionAggregation(unittest.TestCase):
    def test_all_green(self):
        self.assertEqual(gate.aggregate_test_partitions(
            ["step test exit 0\n"] * 4), 0)

    def test_one_red_wins(self):
        self.assertEqual(gate.aggregate_test_partitions(
            ["step test exit 0\n", "step test exit 1\n",
             "step test exit 0\n"]), 1)

    def test_missing_partition_fails_closed(self):
        # A partition that produced nothing may have shrunk the
        # suite; that is exit 2, never green.
        self.assertEqual(gate.aggregate_test_partitions(
            ["step test exit 0\n", None]), 2)
        self.assertEqual(gate.aggregate_test_partitions(
            ["step test exit 0\n", ""]), 2)
        self.assertEqual(gate.aggregate_test_partitions([]), 2)


class SummaryAssembly(unittest.TestCase):
    def test_shape_and_notes(self):
        with tempfile.TemporaryDirectory() as tmp:
            ev = Path(tmp)
            (ev / "phase0-summary.txt").write_text(
                "step fmt exit 1\nstep fences exit 1\n"
                "step fences-ratchet exit 1\nstep token-fence exit 0\n"
                "step locales exit 0\nstep docs-tip exit 1\n"
                "step icons exit 0\nstep no-evidence exit 0\n")
            (ev / "backend-summary.txt").write_text(
                "step backend exit 101\n")
            (ev / "rest-summary.txt").write_text(
                "step check exit 0\nstep clippy exit 101\n"
                "step inventory exit 0\n")
            (ev / "test-summary-1.txt").write_text("step test exit 0\n")
            (ev / "test-summary-2.txt").write_text("step test exit 0\n")
            (ev / "step-fences-ratchet.log").write_text(
                "NEW fence violations introduced by this change:\n"
                "  - a\n  - b\n\nWORSENED:\n  - c\n")
            (ev / "step-docs-tip.log").write_text(
                "  docs/X.md: version literal 0.3.0 does not match "
                "workspace version 0.6.0\n")
            (ev / "step-docs-base.log").write_text(
                "  docs/X.md: version literal 0.3.0 does not match "
                "workspace version 0.5.0\n")
            nonzero, exits = gate.assemble_summary(ev, 2)
            summary = (ev / "summary.txt").read_text()
            self.assertEqual(exits["test"], "0")
            self.assertEqual(exits["docs"], "1")
            self.assertIn("note fences-ratchet new: 2", summary)
            # Same stale literal across releases is not new drift.
            self.assertIn("note docs new vs base: 0", summary)
            self.assertEqual(nonzero, 6)
            self.assertEqual((ev / "exit-code").read_text(), "1\n")

    def test_missing_partition_summary_is_red(self):
        with tempfile.TemporaryDirectory() as tmp:
            ev = Path(tmp)
            (ev / "test-summary-1.txt").write_text("step test exit 0\n")
            _, exits = gate.assemble_summary(ev, 3)
            self.assertEqual(exits["test"], "2")


class CacheStats(unittest.TestCase):
    def test_parse(self):
        stats = gate.parse_cache_stats(
            "Compile requests  100\nCache hits  80\nCache misses  20\n")
        self.assertEqual(stats, {"requests": 100, "hits": 80,
                                 "misses": 20})
        self.assertEqual(gate.parse_cache_stats(""), {})


def sh(cwd, *args):
    subprocess.run(args, cwd=cwd, check=True, capture_output=True,
                   text=True)


class MergeTreePrecheck(unittest.TestCase):
    def test_conflict_ejected_rest_clean(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            sh(repo, "git", "init", "-q", "-b", "main")
            sh(repo, "git", "config", "user.email", "t@t")
            sh(repo, "git", "config", "user.name", "t")
            (repo / "f").write_text("a\n")
            (repo / "g").write_text("x\n")
            sh(repo, "git", "add", ".")
            sh(repo, "git", "commit", "-qm", "base")
            for lane, fname, content in (("lane1", "f", "b\n"),
                                         ("lane2", "g", "y\n"),
                                         ("lane3", "f", "c\n")):
                sh(repo, "git", "checkout", "-qb", lane, "main")
                (repo / fname).write_text(content)
                sh(repo, "git", "commit", "-qam", lane)
            sh(repo, "git", "checkout", "-q", "main")
            result, code = precheck_mod.precheck(
                repo, "main",
                [("lane1", "lane1"), ("lane2", "lane2"),
                 ("lane3", "lane3")])
            self.assertEqual(code, 1)
            self.assertEqual(result["clean"], ["lane1", "lane2"])
            self.assertEqual(result["ejected"], ["lane3"])
            verdict = result["lanes"][2]
            self.assertEqual(verdict["verdict"], "conflict")
            self.assertEqual(verdict["conflicted_files"], ["f"])
            # Unknown head fails closed with exit 2.
            _, code = precheck_mod.precheck(
                repo, "main", [("nope", "0" * 40)])
            self.assertEqual(code, 2)


class BatchWallMetrics(unittest.TestCase):
    def test_metrics_row_and_summary_carry_wall(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = str(Path(tmp) / "metrics.jsonl")
            manifest = {
                "batch_id": "b1", "state": "promoted",
                "base_main_sha": "a" * 40, "gated_sha": "b" * 40,
                "main_sha": "b" * 40, "lanes": [{}, {}],
                "included": [{}, {}], "ejects": [], "red": False,
                "queue_depth": 2,
                "gate_runs": [{"label": "batch", "wall_s": 600.0},
                              {"label": "bisect", "wall_s": 300.0}],
                "precheck_wall_s": 0.5, "precheck_ejects": ["x"],
            }
            row = mq.append_metrics(path, manifest)
            self.assertEqual(row["gate_wall_s"], 900.0)
            self.assertEqual(row["gate_runs"], 2)
            self.assertEqual(row["precheck_ejects"], 1)
            summary = mq.metrics_summary(path)
            self.assertEqual(summary["avg_gate_wall_s"], 900.0)
            self.assertEqual(summary["median_gate_wall_s"], 900.0)
            # Idempotent: same batch and state never double-counts.
            mq.append_metrics(path, manifest)
            rows = Path(path).read_text().strip().splitlines()
            self.assertEqual(len(rows), 1)
            json.loads(rows[0])


if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0], "-v"])
