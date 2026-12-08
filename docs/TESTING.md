# Testing

How the workspace test suites are run, and how a failure is read.
The short version: use the repo runner.

```bash
scripts/test-app.sh
```

The runner is `scripts/test_app.py` behind the `scripts/test-app.sh`
wrapper, the same pair shape as `scripts/check-modules.sh` and
`scripts/check_modules.py`. It wraps the test leg of the gate in
CONTRIBUTING.md section 4; it does not replace or weaken any other
leg (fmt, check, clippy, the standalone backend and store checks,
the module fences), and it never ignores, deletes, or loosens a
test.

## Why not plain `cargo test --workspace`

The non-app suites are stable in a single process. The app suite
is not, on constrained machines: some CI and container venues cap
`pids.max` at 512, and one long-lived test process for the whole app suite
starves threads under that cap. The result is a machine-shaped
failure population, dozens of names in `live::events` panicking in
shared test helpers, that appears and disappears with the machine
rather than the tree. This document and the runner are that method.

## The method

1. Non-app suites run directly. One subtlety: a plain workspace
   run unifies in the features the app crate enables, so the
   runner runs `cargo test -p backend --features calls` and
   `cargo test -p core --features keyring-store` on their own,
   and the remaining non-app crates as
   `cargo test --workspace --exclude app --exclude backend
   --exclude core --no-fail-fast`. Anything less silently drops
   the feature-gated tests of those two crates from the total
   (28 backend calls tests and 3 core keyring tests on this
   tree).
2. The app suite runs in fresh-process chunks. The runner takes
   the sorted inventory from `cargo test -p app -- --list`, splits
   it into chunks (default 50 names, `--chunk-size N`, the proven
   band is 30 to 100), and runs each chunk as its own
   `cargo test -p app -- --exact <names>` invocation, so each
   process's thread demand stays far below the venue cap.
3. Every failed app name is re-run alone (single isolation), and
   classified (next section).
4. The report header records the tree HEAD and the venue's
   `pids.max` when readable, so a starvation-shaped run says so
   on its face. `--threads N` passes `--test-threads N` through
   when a venue needs a tighter cap.

Totals are printed per part and combined: non-app, app, and the
workspace total in the gate's own terms (passed / failed /
ignored). On a `pids.max`-capped machine a plain run may show extra venue
failures the chunked run does not; that difference is the venue,
and the isolation step is how a name is proven to belong to it.

## Platform-shaped tests

The full matrix runs only on pushes to main, so a test that
quietly assumes the pull-request venue (Linux, UTC) stays green
until it reddens main. Three shapes bit at once in December
2026 and are the pattern to avoid: date and weekday labels
built from raw epoch or UTC day starts (the windows-arm runner
sits west of UTC, so the epoch is the previous local day; name
the local wall time and convert it), call action disc counts
that ignore the Windows row having no video disc (no camera
capture there), and path comparisons through the display form
(the separator is a backslash on Windows; compare paths).
The same venue blindness hides in clippy: code only the
Linux engine constructs (the passkey ceremony types, the
desktop installer) is dead code on Windows and macOS, so it
is cfg-gated or carries a cfg_attr allow there. And process
globals are venue too: the stored-language test once flipped
the active locale for every parallel test asserting English
copy, because recording the override re-resolved the active
locale; the active locale is fixed at activation now.
Frame tests also never create a real tray: the macOS
menu panics off the main thread, so backend creation is
gated out of test builds. Database key tests load
through a unique keyring service per call: a persisting
keyring would otherwise hand one test the key another
test mirrored under the production identity.

## Partitioned runs on gate boxes

The sharded gate (`scripts/gate_orchestrate.py`)
splits the same suite across test boxes:
`scripts/gate-classify-nextest.py --partition=i/n` runs partition
`i` of `n` of every scope under cargo nextest (hash partitioning
assigns each test to exactly one partition, so the union is the
whole suite), deals the doctest scopes round-robin, and re-runs
its own partition's failures in isolation with the classification
below. The driver aggregates the partitions into the single test
step and fails it closed if any partition is missing or
unrecorded, so partitioning changes wall time only, never scope
or verdict.

## Classification

A failure is printed with exactly one of these labels:

- `known baseline`: the name is on the recorded baseline list
  below. Baseline failures do not fail the run.
- `suspected flake (needs a base control run)`: the name is on
  the known-flake list below. This still fails the run. Only a
  control run of the same name on the unmodified base tree,
  failing identically, clears it; the runner never passes it
  silently.
- `venue population (passes in isolation)`: the name failed in
  its chunk and passed alone. This still fails the run; it tells
  the reader the failure is venue-shaped, not that it is free.
- `real failure`: the name failed in its chunk and in isolation,
  and is on neither list. This is the tree, until proven
  otherwise.

Exit code is 0 only when the sole failures are known-baseline
names. Any other failure, and any cargo invocation that fails
without producing test results (a compile error, for example),
exits nonzero.

## The recorded baseline

The baseline is empty. Its last two entries, the found-channel
card truncation test and the demo sticker bubble test, were
stale fixtures (the card test never carried the answered query
the card paints for, and the sticker test built the app in live
mode, where no demo bubble is filed); both were fixed rather
than recorded away, so no failure is excused as baseline.

The baseline list lives in two places that must agree:
this section, and `BASELINE_FAILURES` in `scripts/test_app.py`.
It may only shrink, and only by a named commit that fixes or
root-causes an entry. Adding a name to make a run green is
forbidden; a new failure is investigated, not recorded away.

## The known flake

- `state::tests::theme_choice_round_trips_through_the_settings_document`

This test reads the machine's ambient settings file, so its
result depends on state outside the tree. On some machines it fails
identically on the unmodified base tree. The historical
mechanism: `App::new` loads the
ambient settings document, and when that document's motion
setting was `full`, the theme apply started a crossfade instead
of snapping the token set, so the test's token assertion saw
the old (dark) set. The motion setting and the theme
crossfade are gone, so theme applies snap now and that
mechanism is gone; any remaining failure is the
ambient-file dependence itself. The runner reports it as a
suspected flake and fails the run (see Classification);
clearing it takes a base control run, for example:

```bash
git worktree add ../whatNext-base <base-ref>
cd ../whatNext-base
cargo test -p app -- --exact state::tests::theme_choice_round_trips_through_the_settings_document
```

If the name fails there too, the failure is environmental; note
it in the pull request as such. If it passes there, the failure
on your tree is real.

## Inventory

Test inventories are reconciled by name, not by count.
The runner prints the sorted app inventory's SHA-256 in every
run, and can print, save, and diff inventories:

```bash
scripts/test-app.sh --inventory
scripts/test-app.sh --inventory --inventory-out inventory.txt
scripts/test-app.sh --inventory-diff inventory.txt
```

`--inventory-diff` exits nonzero and prints the differing names
(`+` only in the current tree, `-` only in the saved file). To
diff two refs, save the inventory at each ref and diff the second
run against the first file. Because the runner keys on test
names, it keeps working when test files are split or tests move
between files, as long as the names themselves are unchanged.

## Plain mode (control runs)

```bash
scripts/test-app.sh --plain
```

runs exactly one `cargo test --workspace --no-fail-fast` pass and
classifies its failures against the same baseline and flake
lists, without chunking or isolation. It exists as the control
shape: when the chunked run and the plain run disagree, the
plain run's extra failures are the venue population the chunking
exists to expose, and each such name can be confirmed by an
isolation re-run.

## Performance tooling

The stress-test tooling lives in
`tools/perf/` and is documented there, not in this file:

- `tools/perf/synthgen.py` generates seeded synthetic datasets
  at the 10k, 100k and 1m message tiers (see
  `tools/perf/synthgen.md` for the schema and the determinism
  rule).
- `tools/perf/stress-catalog.md` is the six-scenario catalog:
  what each scenario measures and the pass threshold it is
  judged against.
- `tools/perf/run_stress.sh` drives the store-level scenarios
  in one command and writes
  `stress-summary.json`.
- `crates/store/tests/perf_synthgen.rs` loads a generated
  dataset into a real store and measures ingest, reopen, search
  and heaviest-chat load. It is an ignored bench test; run it
  explicitly through the driver, never as part of the suite.

Performance claims state the measured before, the target, and
the measured after, on the same machine class and the same
dataset seed. A claim without that pair is unverified.
