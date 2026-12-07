#!/bin/sh
# Guard: evidence/ must never be tracked in the public repo.
# Lane evidence lives only in the internal program workspace
# (~/workspace/zaprust-scratch/whatnext-program/evidence/).
# Fails when `git ls-files` lists anything under evidence/.
# Wired into the gate in scripts/box-gate.sh (step no-evidence).
set -eu
cd "$(dirname "$0")/.."
tracked=$(git ls-files evidence/ || true)
if [ -n "$tracked" ]; then
    echo "error: evidence/ files are tracked in the repo; move them to the internal program evidence workspace first:" >&2
    printf '%s\n' "$tracked" >&2
    exit 1
fi
echo "ok: no evidence/ files tracked"
