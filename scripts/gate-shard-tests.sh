#!/bin/sh
# Sharded whatNext gate, phase 1, test partition shard.
# Usage: sh ~/gate-shard-tests.sh <TIP> <i>/<n>
# Partition i of n runs on this box; the driver launches one per
# test box and aggregates them into the single "test" step, failing
# closed if any partition is missing. Writes test-summary.txt and
# test-status (done) under $HOME/box-gate-out.
set -u
TIP="$1"
PARTITION="${2:-1/1}"
REPO="$HOME/whatNext"
OUT="$HOME/box-gate-out"
mkdir -p "$OUT/steps"
cd "$REPO" || exit 2
git fetch origin || exit 2
git checkout -B gate "$TIP" || exit 2
[ "$(git rev-parse HEAD)" = "$TIP" ] || exit 2
# Disk hygiene: test builds need ~12G headroom (ENOSPC killed the
# first main-tip run at 100% full). Sweep stale artifacts first.
cargo sweep --time 7 >/dev/null 2>&1 || true
USED_PCT="$(df --output=pcent "$HOME" | tail -1 | tr -d ' %')"
if [ "$USED_PCT" -ge 70 ]; then
  cargo sweep --maxsize 8G >/dev/null 2>&1 || true
fi
FREE="$(df --output=avail -k "$HOME" | tail -1)"
if [ "$FREE" -lt 8388608 ]; then echo "disk free ${FREE}K < 8G, aborting"; exit 2; fi
export CARGO_TARGET_DIR="$REPO/target"
# Shared compile cache (scripts/gate-cache.sh): sccache in front of
# rustc, remote backend when the operator configured one on the box.
# Fail-closed when a remote backend is configured but broken.
. "$REPO/scripts/gate-cache.sh"
gate_cache_enable "$OUT" || exit 2
: > "$OUT/test-summary.txt"
echo "== step test partition $PARTITION: gate-classify-nextest.py"
python3 ~/gate-classify-nextest.py "$REPO" --partition="$PARTITION" > "$OUT/steps/test.log" 2>&1
code=$?
gate_cache_report "$OUT"
echo "step test exit $code" >> "$OUT/test-summary.txt"
echo "== step test partition $PARTITION exit $code"
echo done > "$OUT/test-status"
echo "test partition $PARTITION done $(date -u +%FT%TZ)"
