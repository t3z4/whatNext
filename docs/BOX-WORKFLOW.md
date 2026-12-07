# Box workflow: heavy work on worker boxes

whatNext is developed with one hard split of labour:

- **Maintainer machine** (a laptop or a small VM): editing, git, and
  publishing. It is the only side that holds an SSH key, so it is the
  only side that pushes.
- **Worker boxes** (Upstash Box, large, Rust runtime, aarch64): every
  heavy job. Compiles, clippy, the test suite, and release builds run
  on a box, never on the maintainer machine.

This document is the whole workflow. A new operator should be able to
run a full gate on a box from this page alone.

## Box selection

- One box per branch or task. Two jobs never share a box, so their
  results stay attributable and their target caches never interleave.
- Size `large`, runtime `rust`. The app suite needs the memory; a small
  box starves it.
- Each job gets its own checkout directory on the box,
  `~/whatNext-<branch-slug>`, and its own target directory,
  `CARGO_TARGET_DIR=<checkout>/target`. Never share a target directory
  between branches: feature unification makes a shared cache lie.
- Boxes are driven through the maintainer-side Upstash Box connector
  client (`client.py` in the maintainer's connector checkout; it is not
  part of this repo). It lists, inspects, creates, pauses, and resumes
  boxes and runs one shell command per call:

```bash
python3 <client.py> list
python3 <client.py> get <box-id>
python3 <client.py> resume <box-id>
python3 <client.py> exec <box-id> 'df -h'
python3 <client.py> pause <box-id>
```

## Lifecycle and cost discipline

Boxes bill per active CPU hour at the large rate, so the lifecycle is
part of the job, not an afterthought:

1. `resume` the box at the start of the job. Resume is asynchronous;
   poll with a trivial `exec 'true'` until the box answers.
2. Do the work (below).
3. `pause` the box when the job ends, pass or fail. Pausing keeps the
   files and drops the processes. Anything that resumes a box pauses
   it again; `scripts/box-gate.sh` does this with a trap, including on
   failure and on timeout.
4. Delete a box only when its checkouts and evidence are worthless.
   Deleting removes the files with it.

A box left running by accident is a billing bug. If a run dies on the
maintainer side, check `list` and pause the box by hand.

## Getting code onto a box

Boxes carry **no SSH key** and no GitHub credential for this repo's
SSH remote. Two transfer routes exist, and only these two:

- **Clone or fetch over HTTPS.** The box clones
  `https://github.com/t3z4/whatNext.git` and checks out the branch.
  This is the normal route for gating a pushed branch.
- **Patch transfer for unpushed work.** On the maintainer side, export
  the work and hash it:

  ```bash
  git format-patch <base>..HEAD --stdout > work.patch
  sha256sum work.patch
  ```

  Move the patch to the box (base64 through the connector's `exec`
  works for patch-sized payloads), then verify before applying:

  ```bash
  sha256sum work.patch   # must match the maintainer-side hash
  git am work.patch      # or: git apply work.patch
  ```

  A hash mismatch means the transfer is corrupt; re-send, never apply.

Work never flows back as a push from the box. Results flow back as
evidence (below); code flows back as a patch through the same
hash-verified route, and the maintainer commits and pushes it over SSH
from their own machine.

## Disk hygiene

A box has 30 GB of storage and a full workspace target directory is
several GB, so caches are managed, not accumulated:

- Before a gate, check `df -h`. Below roughly 3 GB free, clean first.
- Only target directories are disposable. Deleting a stale checkout's
  `target/` (or the whole checkout of a merged branch) is always safe;
  sources, patches, and evidence are never deleted to make room.
- One checkout per branch per box, removed when the branch merges.
- A fresh box image needs the system packages from CONTRIBUTING.md
  section 3 (Debian/Ubuntu list) plus two the list does not name:
  `libudev-dev` (the `app` crate's build script links `libudev` via
  `hidapi`) and `libssl-dev` (the SQLCipher build compiles against
  the OpenSSL headers). Install them once, before the first build.
- The repo's `rust-toolchain.toml` floats `stable`, so a fresh box
  may sync a newer toolchain than the one a recorded gate ran with,
  and a newer rustfmt or clippy can fail on code that did not change.
  When reproducing a recorded gate matters, pin the box's checkout to
  that gate's toolchain (a rustup override inside the checkout
  directory, never an edit to `rust-toolchain.toml`). Either way the
  runner records the exact `rustc --version` in the evidence bundle's
  `meta.txt`, so every bundle says which toolchain produced it.

## Running the gate: `scripts/box-gate.sh`

The gate is the one in CONTRIBUTING.md section 4 plus the module
fences, run on the box against a pushed branch:

```bash
scripts/box-gate.sh --box <box-id> --branch t3z4/<branch>
```

What it does, in order:

1. Resumes the box and waits until it answers.
2. Uploads a small runner script to the box (base64 through the
   connector's `exec`) and starts it detached, because a full gate
   takes far longer than one exec call may last. The script itself
   then polls the runner's status file every 30 seconds.
3. The runner syncs `~/whatNext-<branch-slug>` (clone over HTTPS on
   first use, fetch and reset to the branch's remote tip after that,
   so a force-pushed branch gates at its new tip, never at a stale
   local commit), pins
   `CARGO_TARGET_DIR` to that checkout, and records box, toolchain,
   and disk facts into `meta.txt`.
4. The runner executes the gate steps in order, appending every step's
   output to one `gate.log` and each step's exit code to
   `summary.txt`: `cargo fmt --all -- --check`,
   `cargo check --workspace --all-targets`,
   `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
   `cargo test --workspace --no-fail-fast`,
   the standalone `backend` checks (default, `calls`,
   no-default-features), the standalone `store` check, and
   `scripts/check-modules.sh` plain and with `--ratchet` against the
   base branch (`--base`, default `nightly`), and
   `scripts/check-tokens.sh` (token fence for the migrated surfaces,
   wave 0.5.0 T1). A failing step does not stop the later steps; the
   runner's exit code is the first failing step's code.
5. The runner writes the test inventory: the sorted test names from
   `cargo test --workspace -- --list` into `inventory.txt`, plus its
   SHA-256. Inventories are how test totals are reconciled between
   runs and refs by name, not by count alone.
6. The script downloads the bundle (base64 in chunks, reassembled
   byte-exact), pauses the box, and exits with the gate's exit code.

Options: `--evidence-dir <dir>`, `--client <path>` (or the
`BOX_CLIENT` environment variable), `--timeout-min <n>` (default
120), and `--keep-running` to leave the box up for follow-up work.

## Evidence bundles

Every gate run leaves one bundle, named
`box-evidence/<branch-slug>-<UTC timestamp>/` by default (the
directory is git-ignored; bundles are records, not repo content):

| File | Contents |
|---|---|
| `meta.txt` | Branch, base, exact HEAD commit, box host, rustc and cargo versions, free disk |
| `gate.log` | Full output of every gate step, in order |
| `summary.txt` | One line per step with its exit code |
| `inventory.txt` | Sorted list of every test name in the workspace |
| `inventory.sha256` | SHA-256 of `inventory.txt` |

A result is only reportable with its bundle: the totals from
`gate.log`, the inventory hash, and the HEAD commit from `meta.txt`
are the claim. "It passed on a box" without the bundle is not
evidence.

## Rules that do not bend

- No builds or test runs on the maintainer machine. It lacks the
  resources and its results would not match the box venues anyway.
- Pushes are SSH-only and maintainer-side only. The box never pushes.
- No credentials, keys, or box API tokens in this repo, in scripts, or
  in evidence bundles. The connector client injects the box API key
  itself; scripts only ever name a box by its public box id.
- The gate this workflow runs is the project gate from CONTRIBUTING.md
  section 4 plus the fences. The box workflow wraps that gate; it
  never redefines it weaker.
