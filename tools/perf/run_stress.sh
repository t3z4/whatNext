#!/bin/sh
# One-command driver for the store-level stress scenarios: S1
# (store reopen), S3 (search) and S4 (heaviest chat) from
# tools/perf/stress-catalog.md.
#
# Usage:
#   tools/perf/run_stress.sh --tier 10k --seed 7 --workdir /tmp/stress-10k
#   tools/perf/run_stress.sh --tier 1m --seed 7 --workdir /tmp/stress-1m --keep-db
#
# Runs on a worker box (it builds the store test harness in
# release mode), never on the maintainer VM. It generates the
# dataset with tools/perf/synthgen.py, loads it into a real store
# through crates/store/tests/perf_synthgen.rs, and merges the
# manifest and the measured numbers into stress-summary.json in
# the work directory. Frame-level scenarios (S2, S5 frame part,
# S6) are not driven here; see the catalog for their status.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
tier=""
seed=7
workdir=""
keep_db=0
skip_generate=0
box_class="upstash-large-$(uname -m)"

while [ $# -gt 0 ]; do
    case "$1" in
        --tier) tier="$2"; shift 2 ;;
        --seed) seed="$2"; shift 2 ;;
        --workdir) workdir="$2"; shift 2 ;;
        --keep-db) keep_db=1; shift ;;
        --skip-generate) skip_generate=1; shift ;;
        --box-class) box_class="$2"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
[ -n "$tier" ] || { echo "error: --tier is required (10k, 100k or 1m)" >&2; exit 2; }
[ -n "$workdir" ] || { echo "error: --workdir is required" >&2; exit 2; }
command -v python3 >/dev/null || { echo "error: python3 is required" >&2; exit 2; }
command -v cargo >/dev/null || { echo "error: cargo is required" >&2; exit 2; }

dataset="$workdir/dataset"
mkdir -p "$workdir"
if [ "$skip_generate" -eq 0 ]; then
    echo "generating $tier dataset (seed $seed) into $dataset"
    python3 "$ROOT/tools/perf/synthgen.py" --tier "$tier" --seed "$seed" --out "$dataset"
else
    echo "skipping generation, using existing dataset in $dataset"
    python3 "$ROOT/tools/perf/synthgen.py" --tier "$tier" --seed "$seed" --out "$dataset" --verify
fi

keep_flag=0
[ "$keep_db" -eq 1 ] && keep_flag=1
echo "loading dataset and measuring (tier $tier, seed $seed)"
cd "$ROOT"
PERF_SYNTHGEN_DIR="$dataset" \
PERF_SYNTHGEN_DB="$workdir/synthgen.db" \
PERF_SYNTHGEN_LABEL="$tier" \
PERF_SYNTHGEN_BOX="$box_class" \
PERF_SYNTHGEN_KEEP_DB="$keep_flag" \
    cargo test -p store --release --test perf_synthgen \
        -- --ignored --nocapture --exact bench_synthgen_load \
        > "$workdir/loader.log" 2>&1
grep '^synthgen\[' "$workdir/loader.log" || true

python3 - "$workdir" <<'PYEOF'
import json
import sys
from pathlib import Path

workdir = Path(sys.argv[1])
manifest = json.loads((workdir / "dataset" / "manifest.json").read_text())
measurements = None
for line in (workdir / "loader.log").read_text(errors="ignore").splitlines():
    if line.startswith("synthgen_json "):
        measurements = json.loads(line[len("synthgen_json "):])
if measurements is None:
    print("error: no synthgen_json line in loader.log", file=sys.stderr)
    sys.exit(1)
summary = {
    "tier": manifest["tier"],
    "seed": manifest["seed"],
    "box_class": measurements["box_class"],
    "manifest": manifest,
    "measurements": measurements,
}
(workdir / "stress-summary.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
print("stress-summary.json written: tier={tier} seed={seed}".format(**manifest))
PYEOF
echo "work directory: $workdir"
