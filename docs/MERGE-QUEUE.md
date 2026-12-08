# Merge queue

Lanes land on `main` through a merge queue (`scripts/merge_queue.py`,
stdlib only) instead of one full gate per lane. The gate itself is
unchanged: the same checks, the same baseline adjudication, the same
independent critic per diff. What changes is who pays for the gate:
one full gate per batch of up to five lanes, on the exact tree that
becomes `main`.

## Ticket

A lane enters the queue only with a complete ticket, recorded in the
queue JSON the coordinator hands the driver:

- phase 0 static checks green, evidence recorded;
- independent critic PASS for that diff, critic id and evidence
  recorded. Critic review is per lane, never batched;
- PR open to `main` and mergeable against current `main` (the driver
  re-checks this mechanically with `git merge-tree`; a stale ticket
  halts the batch and returns to the worker);
- docs changed in the same change as the code.

A lane without a full ticket is rejected by name and never queued.

## Batch

- FIFO by program priority, then queue time.
- A batch closes at five lanes or after a 15 minute flush timer,
  whichever comes first. A thin queue (nothing still being prepared)
  closes immediately at any size, including one lane: a lone lane
  never waits for a train that is not coming, and batch-of-1 is
  exactly the old single-lane protocol.
- The staging tip starts at the `main` tip. Lane branches are
  real-merged in queue order with real merge commits. Every commit
  lands whole; there is no cherry-picking and no selective replay.
- A lane that conflicts against the staging tip is ejected whole,
  branch intact, reason recorded in the manifest. Conflicts are never
  resolved silently inside staging; the worker merges current `main`
  into its branch and requeues.
- One full gate runs on the staging tip. The caller passes the gate
  as a command template (`{tip} {base} {evidence_dir} {batch_id}`);
  for whatNext it wraps the verified sharded gate driver and exits 0
  only on a green verdict, baseline adjudication included.

## Green, red, bisect

- Green: `main` fast-forwards to exactly the gated SHA (plain push,
  never force; git itself rejects a non-fast-forward). Lane branches
  are deleted, ledger rows are written, issues move to Shipped to
  Main. GitHub marks each lane PR merged because its head is now an
  ancestor of `main`. One PR per job still holds.
- Red: `main` is not touched. The failed shard is re-run once to
  filter flakes. Still red, the batch is bisected: halves are staged
  and gated in parallel until the guilty lane is isolated, ejected
  with its gate evidence, and returned to its worker. If both halves
  are green alone but the combination is red, that is a lane
  interaction: the manifest records the interacting lane set, merge
  order, base, and failing tests, the last lane requeues after the
  rest land. The remainder is re-staged and re-gated as the final
  tree before any fast-forward.

## Binding safety rules

These hold from the first batch and are enforced by the driver, not
by convention:

- Ancestry: every manifest lane head must pass
  `git merge-base --is-ancestor <head> <staging-tip>`, and the
  first-parent chain from the base to the tip must equal the recorded
  merge commits exactly. No missing lane, no extra merge.
- SHA identity: the gated SHA is asserted identical to the
  fast-forward SHA, and the previous `main` is asserted to be the
  expected parent before pushing. After pushing, `main` is read back
  and must equal the gated SHA. Any mismatch cancels promotion and
  halts the queue for escalation.
- Fail-closed: driver, manifest, ancestry, or recovery failure halts
  the queue. The manifest (one JSON file per batch, checksum
  protected, atomically written) is the only persistent state.
  Recovery (`merge_queue.py recover`) starts from the recorded
  manifest only and promotes only a tree the manifest proves was
  gated green; anything else requeues with fresh tickets. There is
  no manual shortcut around a halt.
- Ejects are explicit, with reasons, in the manifest and the batch
  report. A lane is never dropped silently.

## Metrics, fallback, retirement

Every batch appends one metrics row: lanes attempted and landed, red
or green, ejects with lane ids, interactions, flake reruns, suspected
masking (interactions are the observable suspect; a batch gate cannot
see a broken lane patched by a batchmate by construction), and queue
depth. `merge_queue.py metrics` summarises red rate, eject count, and
suspected masking, and applies two clauses decided by the numbers:

- review after 19 landed lanes; if the red rate is above 0.4 or
  ejects exceed half the landed lanes, shrink batches to two or three
  lanes and fix the driver or ticket quality. Falling back to serial
  one-lane-at-a-time gating is not an option;
- retirement: if the average queue depth over the last ten batches
  drops below 2, retire the queue. Batch-of-1 is the same protocol
  without the driver overhead.

## Reporting

One report per batch: merged lanes and changelog lines, gate verdict,
`main` SHA with the gated-SHA proof, branches deleted. A red batch is
handled without escalation and appears as one calm line in the next
batch report. Escalate only when the driver cannot prove the gated
SHA equals the `main` SHA, the queue is stuck past its threshold, or
the same lane is ejected twice.

## Commands

```bash
python3 scripts/merge_queue.py plan --queue queue.json
python3 scripts/merge_queue.py run --repo . --queue queue.json \
  --manifest batches/<batch>.json \
  --gate-cmd '<gate wrapper> {tip} {base} {evidence_dir}' \
  --ledger <fixes-ledger> --report batches/<batch>-report.json \
  --metrics batches/metrics.jsonl
python3 scripts/merge_queue.py run ... --dry-run   # stage + ancestry only
python3 scripts/merge_queue.py verify-manifest --repo . --manifest batches/<batch>.json
python3 scripts/merge_queue.py recover --repo . --manifest batches/<batch>.json
python3 scripts/merge_queue.py metrics --metrics batches/metrics.jsonl
python3 scripts/test_merge_queue.py   # synthetic proof, worker box
```
