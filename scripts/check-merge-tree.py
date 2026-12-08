#!/usr/bin/env python3
"""Merge-tree precheck: which lanes conflict, before any gate runs.

Usage:
  python3 scripts/check-merge-tree.py --repo . --base <ref> \
      lane1=<head-sha> lane2=<head-sha> ...
  python3 scripts/check-merge-tree.py --repo . --base <ref> \
      --queue queue.json

Lanes are checked in order against the cumulative merge of the
lanes before them, exactly the tree a batch would build, using
`git merge-tree --write-tree` (no checkout, no worktree, seconds
for a whole batch). A lane that conflicts is reported with its
conflicted files and excluded from the cumulative tree, so later
lanes are judged against the tree that would actually be gated;
the caller ejects it before the gate instead of discovering the
conflict after paying for one. A lane already contained in the
cumulative tree is reported as already-ancestor.

The cumulative tree is carried as a synthetic commit object
(`git commit-tree`, parents: previous cumulative commit and the
lane head) because merge-tree merges commits, not bare trees.
Those objects are unreachable and garbage-collected by git; no ref
is created and no branch moves.

Output is one JSON object: base, per-lane verdicts in order
(clean / conflict / already-ancestor, conflicted files), and the
clean and ejected lane id lists. Exit codes: 0 every lane clean,
1 at least one conflict or already-ancestor (eject those lanes),
2 the precheck itself failed (unknown ref, git error): fail
closed, never treat an unchecked lane as clean.
"""
import argparse
import json
import subprocess
import sys


def git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args],
                          capture_output=True, text=True)


def resolve(repo, ref):
    r = git(repo, "rev-parse", "--verify", f"{ref}^{{commit}}")
    return r.stdout.strip() if r.returncode == 0 else None


def is_ancestor(repo, anc, desc):
    return git(repo, "merge-base", "--is-ancestor", anc,
               desc).returncode == 0


def precheck(repo, base_ref, lanes):
    """lanes: [(lane_id, head_ref)]. Returns (result, exit_code)."""
    base = resolve(repo, base_ref)
    if base is None:
        return {"error": f"base {base_ref!r} does not resolve"}, 2
    cumulative = base
    verdicts, clean, ejected = [], [], []
    for lane_id, head_ref in lanes:
        head = resolve(repo, head_ref)
        if head is None:
            return {"error": f"lane {lane_id} head {head_ref!r} "
                             "does not resolve",
                    "base": base, "lanes": verdicts}, 2
        if is_ancestor(repo, head, cumulative):
            verdicts.append({"lane_id": lane_id, "head": head,
                             "verdict": "already-ancestor",
                             "conflicted_files": []})
            ejected.append(lane_id)
            continue
        r = git(repo, "merge-tree", "--write-tree", "-z",
                "--name-only", cumulative, head)
        if r.returncode not in (0, 1):
            return {"error": f"merge-tree failed for {lane_id}: "
                             f"{r.stderr.strip()[:300]}",
                    "base": base, "lanes": verdicts}, 2
        # -z format: tree oid, then conflicted file names, then an
        # empty field, then informational messages.
        fields = r.stdout.split("\0")
        tree = fields[0].strip()
        conflicted = []
        for field in fields[1:]:
            if field == "":
                break
            conflicted.append(field)
        if r.returncode == 1 or conflicted:
            verdicts.append({"lane_id": lane_id, "head": head,
                             "verdict": "conflict",
                             "conflicted_files": conflicted})
            ejected.append(lane_id)
            continue
        # Clean: advance the cumulative tree with a synthetic merge
        # commit so the next lane merges against this exact tree.
        commit = git(repo, "commit-tree", tree, "-p", cumulative,
                     "-p", head, "-m",
                     f"merge-tree precheck: {lane_id}")
        if commit.returncode != 0:
            return {"error": f"commit-tree failed for {lane_id}: "
                             f"{commit.stderr.strip()[:300]}",
                    "base": base, "lanes": verdicts}, 2
        cumulative = commit.stdout.strip()
        verdicts.append({"lane_id": lane_id, "head": head,
                         "verdict": "clean", "conflicted_files": []})
        clean.append(lane_id)
    result = {"base": base, "cumulative": cumulative,
              "lanes": verdicts, "clean": clean, "ejected": ejected}
    return result, 0 if not ejected else 1


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--repo", default=".")
    p.add_argument("--base", required=True,
                   help="ref the batch merges onto (base tip)")
    p.add_argument("--queue", default=None,
                   help="queue JSON with lanes[{lane_id, head_sha}]")
    p.add_argument("lanes", nargs="*",
                   help="lane_id=head_ref pairs, in merge order")
    args = p.parse_args(argv)
    lanes = []
    if args.queue:
        with open(args.queue) as fh:
            queue = json.load(fh)
        lanes = [(lane["lane_id"], lane["head_sha"])
                 for lane in queue.get("lanes", [])]
    for pair in args.lanes:
        if "=" not in pair:
            print(json.dumps({"error": f"lane {pair!r} is not "
                                       "lane_id=head_ref"}))
            return 2
        lane_id, head = pair.split("=", 1)
        lanes.append((lane_id, head))
    if not lanes:
        print(json.dumps({"error": "no lanes given"}))
        return 2
    result, code = precheck(args.repo, args.base, lanes)
    print(json.dumps(result, indent=2))
    return code


if __name__ == "__main__":
    sys.exit(main())
