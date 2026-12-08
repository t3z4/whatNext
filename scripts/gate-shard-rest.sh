#!/bin/sh
# Sharded whatNext gate, phase 1, static-box remainder:
# check + clippy + test inventory. Usage: sh ~/gate-shard-rest.sh <TIP>
# Writes rest-summary.txt and rest-status (done).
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
: > "$OUT/rest-summary.txt"
run_step() {
  name="$1"; shift
  echo "== step $name: $*"
  "$@" > "$OUT/steps/$name.log" 2>&1
  code=$?
  echo "step $name exit $code" >> "$OUT/rest-summary.txt"
  echo "== step $name exit $code"
}
run_step check cargo check --workspace --all-targets
run_step clippy cargo clippy --workspace --all-targets --all-features -- -D warnings
scripts/test-app.sh --inventory --inventory-out "$OUT/inventory.txt" > "$OUT/steps/inventory.log" 2>&1
echo "step inventory exit $?" >> "$OUT/rest-summary.txt"
sha256sum "$OUT/inventory.txt" > "$OUT/inventory.sha256" || true
gate_cache_report "$OUT"
echo done > "$OUT/rest-status"
echo "rest done $(date -u +%FT%TZ)"
