#!/bin/sh
# Sharded whatNext gate, phase 1, backend shard (feature matrix).
# Usage: sh ~/gate-shard-backend.sh <TIP>
# Writes backend-summary.txt and backend-status (done).
set -u
TIP="$1"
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
: > "$OUT/backend-summary.txt"
echo "== step backend: scripts/ci/feature-matrix.sh"
scripts/ci/feature-matrix.sh > "$OUT/steps/backend.log" 2>&1
code=$?
gate_cache_report "$OUT"
echo "step backend exit $code" >> "$OUT/backend-summary.txt"
echo "== step backend exit $code"
echo done > "$OUT/backend-status"
echo "backend done $(date -u +%FT%TZ)"
