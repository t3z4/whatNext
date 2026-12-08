#!/bin/sh
# Run the project gate on an Upstash Box worker and collect an evidence
# bundle on this (maintainer) machine.
#
# Usage:
#   scripts/box-gate.sh --box <box-id> --branch <branch> [options]
#
# Options:
#   --base <branch>       Branch the fences ratchet compares against
#                         (default: main).
#   --evidence-dir <dir>  Where the evidence bundle lands
#                         (default: box-evidence/<branch>-<UTC timestamp>).
#   --client <path>       Path to the Upstash Box connector client
#                         (default: $BOX_CLIENT, else
#                         ~/workspace/custom-connectors/custom.upstash-box/bin/client.py).
#   --timeout-min <n>     Give up waiting for the gate after n minutes
#                         (default: 120).
#   --keep-running        Leave the box running when done (default: the
#                         box is paused, because large boxes bill per
#                         active CPU hour).
#
# The script holds no credentials. The connector client injects the box
# API key itself. Boxes carry no SSH key: the box clones over HTTPS and
# never pushes; publishing stays a maintainer-side SSH operation.
set -eu

box_id=""
branch=""
base="main"
evidence_dir=""
client="${BOX_CLIENT:-$HOME/workspace/custom-connectors/custom.upstash-box/bin/client.py}"
timeout_min=120
keep_running=0

while [ $# -gt 0 ]; do
    case "$1" in
        --box) box_id="$2"; shift 2 ;;
        --branch) branch="$2"; shift 2 ;;
        --base) base="$2"; shift 2 ;;
        --evidence-dir) evidence_dir="$2"; shift 2 ;;
        --client) client="$2"; shift 2 ;;
        --timeout-min) timeout_min="$2"; shift 2 ;;
        --keep-running) keep_running=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
[ -n "$box_id" ] || { echo "error: --box is required" >&2; exit 2; }
[ -n "$branch" ] || { echo "error: --branch is required" >&2; exit 2; }
[ -f "$client" ] || { echo "error: box client not found: $client" >&2; exit 2; }
command -v python3 >/dev/null || { echo "error: python3 is required" >&2; exit 2; }

slug=$(printf '%s' "$branch" | tr '/_' '--')
if [ -z "$evidence_dir" ]; then
    stamp=$(date -u +%Y%m%dT%H%M%SZ)
    evidence_dir="box-evidence/$slug-$stamp"
fi
mkdir -p "$evidence_dir"

# Run one short shell command on the box and print only its stdout.
box_exec() {
    python3 "$client" exec "$box_id" "$1" | python3 -c '
import json, sys
payload = json.load(sys.stdin)
result = payload.get("result") or {}
sys.stdout.write(result.get("output") or "")
if result.get("exit_code", 0) != 0:
    sys.exit(1)
'
}

pause_box() {
    if [ "$keep_running" -eq 0 ]; then
        echo "pausing box $box_id"
        python3 "$client" pause "$box_id" >/dev/null || true
    fi
}
trap pause_box EXIT

echo "resuming box $box_id"
python3 "$client" resume "$box_id" >/dev/null
# Resume is asynchronous; wait until the box answers a trivial command.
waited=0
until box_exec 'true' 2>/dev/null; do
    waited=$((waited + 5))
    [ "$waited" -lt 300 ] || { echo "error: box did not wake in 5 minutes" >&2; exit 1; }
    sleep 5
done

# The on-box runner: sync the branch checkout, run the gate from
# CONTRIBUTING.md section 4 plus the module fences (plain and ratchet),
# and record a test inventory. It runs detached because one gate takes
# far longer than a single box exec call may last.
runner=$(cat <<EOF
#!/bin/sh
set -u
OUT="\$HOME/box-gate-out"
rm -rf "\$OUT"
mkdir -p "\$OUT"
echo running > "\$OUT/status"
exec >> "\$OUT/gate.log" 2>&1
DIR="\$HOME/whatNext-$slug"
if [ -d "\$DIR/.git" ]; then
    cd "\$DIR"
    git fetch origin
else
    git clone https://github.com/t3z4/whatNext.git "\$DIR"
    cd "\$DIR"
fi
git checkout -B "$branch" "origin/$branch"
export CARGO_TARGET_DIR="\$DIR/target"
# Shared compile cache: same sccache setup as the sharded gate.
# The helper is uploaded from the tool revision running this gate,
# not read from the gated checkout, so branches predating it still
# report completion. A configured-but-broken remote cache aborts
# the runner instead of silently gating uncached.
. "\$HOME/gate-cache.sh"
gate_cache_enable "\$OUT" || { echo 2 > "\$OUT/exit-code"; echo done > "\$OUT/status"; exit 2; }
{
    echo "branch: $branch"
    echo "base: $base"
    echo "head: \$(git rev-parse HEAD)"
    echo "box host: \$(uname -a)"
    echo "rustc: \$(rustc --version)"
    echo "cargo: \$(cargo --version)"
    df -h "\$HOME" | tail -n 1
} > "\$OUT/meta.txt"
overall=0
run_step() {
    name="\$1"
    shift
    echo ""
    echo "===== step: \$name ====="
    echo "cmd: \$*"
    if "\$@"; then
        code=0
    else
        code=\$?
    fi
    echo "step \$name exit \$code" >> "\$OUT/summary.txt"
    if [ "\$code" -ne 0 ] && [ "\$overall" -eq 0 ]; then
        overall=\$code
    fi
}
run_step fmt cargo fmt --all -- --check
run_step check cargo check --workspace --all-targets
run_step clippy cargo clippy --workspace --all-targets --all-features -- -D warnings
run_step test cargo test --workspace --no-fail-fast
run_step backend-default cargo check -p backend
run_step backend-calls cargo check -p backend --features calls
run_step backend-no-default cargo check -p backend --no-default-features
run_step store-standalone cargo check -p store
run_step fences scripts/check-modules.sh
run_step fences-ratchet scripts/check-modules.sh --ratchet "origin/$base"
run_step token-fence scripts/check-tokens.sh
run_step no-evidence scripts/check-no-evidence.sh
gate_cache_report "\$OUT"
cargo test --workspace -- --list 2>/dev/null | grep ': test\$' | sed 's/: test\$//' | sort > "\$OUT/inventory.txt" || true
sha256sum "\$OUT/inventory.txt" > "\$OUT/inventory.sha256" || true
echo "\$overall" > "\$OUT/exit-code"
echo done > "\$OUT/status"
EOF
)

echo "starting gate for $branch on the box"
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cache_encoded=$(base64 < "$script_dir/gate-cache.sh" | tr -d '\n')
box_exec "printf '%s' '$cache_encoded' | base64 -d > \$HOME/gate-cache.sh"
encoded=$(printf '%s' "$runner" | base64 | tr -d '\n')
box_exec "printf '%s' '$encoded' | base64 -d > \$HOME/run-box-gate.sh && chmod +x \$HOME/run-box-gate.sh && nohup \$HOME/run-box-gate.sh >/dev/null 2>&1 &"

deadline=$(( $(date +%s) + timeout_min * 60 ))
status=""
while [ "$(date +%s)" -lt "$deadline" ]; do
    sleep 30
    status=$(box_exec 'cat $HOME/box-gate-out/status 2>/dev/null' || true)
    if [ "$status" = "done" ]; then
        break
    fi
done
[ "$status" = "done" ] || { echo "error: gate did not finish within $timeout_min minutes" >&2; exit 1; }

# Download one file from the box as base64 in line ranges, because one
# exec response is size limited. Reassembles the exact bytes locally.
fetch_file() {
    remote="$1"
    local_path="$2"
    lines=$(box_exec "base64 $remote 2>/dev/null | wc -l" | tr -d ' ')
    : > "$local_path.b64"
    start=1
    while [ "$start" -le "${lines:-0}" ]; do
        end=$((start + 39))
        box_exec "base64 $remote | sed -n '${start},${end}p'" >> "$local_path.b64"
        start=$((end + 1))
    done
    base64 -d "$local_path.b64" > "$local_path"
    rm -f "$local_path.b64"
}

echo "collecting evidence into $evidence_dir"
fetch_file '$HOME/box-gate-out/meta.txt' "$evidence_dir/meta.txt"
fetch_file '$HOME/box-gate-out/gate.log' "$evidence_dir/gate.log"
fetch_file '$HOME/box-gate-out/summary.txt' "$evidence_dir/summary.txt"
fetch_file '$HOME/box-gate-out/inventory.txt' "$evidence_dir/inventory.txt"
fetch_file '$HOME/box-gate-out/inventory.sha256' "$evidence_dir/inventory.sha256"
fetch_file '$HOME/box-gate-out/cache-mode.txt' "$evidence_dir/cache-mode.txt" || true
fetch_file '$HOME/box-gate-out/cache-stats.txt' "$evidence_dir/cache-stats.txt" || true

gate_code=$(box_exec 'cat $HOME/box-gate-out/exit-code' | tr -d ' ')
echo "gate exit code: ${gate_code:-unknown}"
cat "$evidence_dir/summary.txt" || true
echo "evidence bundle: $evidence_dir"
exit "${gate_code:-1}"
