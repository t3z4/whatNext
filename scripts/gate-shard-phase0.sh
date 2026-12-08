#!/bin/sh
# Sharded whatNext gate, phase 0 (fail-fast) on the static box.
# Cheap static checks only, no compilation. Usage:
#   sh ~/gate-shard-phase0.sh <TIP> <BASE>
# TIP is the full commit SHA to gate; BASE is the previous release
# tag (e.g. v0.5.0) used for the fences ratchet and the docs diff.
# Writes $HOME/box-gate-out/phase0-verdict.txt (PASS or ABORT + reason)
# and $HOME/box-gate-out/phase0-status (done) when finished.
set -u
TIP="$1"
BASE="$2"
REPO="$HOME/whatNext"
OUT="$HOME/box-gate-out"
mkdir -p "$OUT/steps"
cd "$REPO" || exit 2
git fetch origin || exit 2
git checkout -B gate "$TIP" || exit 2
[ "$(git rev-parse HEAD)" = "$TIP" ] || { echo "head mismatch" >> "$OUT/meta.txt"; exit 2; }
# Disk hygiene: phase 0 compiles nothing, but the docs worktree and
# checkouts need headroom; abort early if the disk is nearly full.
FREE="$(df --output=avail -k "$HOME" | tail -1)"
if [ "$FREE" -lt 1048576 ]; then
  echo "disk free ${FREE}K < 1G, aborting" >> "$OUT/meta.txt"
  exit 2
fi
echo "head: $TIP" > "$OUT/meta.txt"
echo "base: $BASE" >> "$OUT/meta.txt"
echo "phase0 start $(date -u +%FT%TZ)" >> "$OUT/meta.txt"
: > "$OUT/phase0-summary.txt"
run_step() {
  name="$1"; shift
  echo "== step $name: $*"
  "$@" > "$OUT/steps/$name.log" 2>&1
  code=$?
  echo "step $name exit $code" >> "$OUT/phase0-summary.txt"
  echo "== step $name exit $code"
}
run_step fmt cargo fmt --all -- --check
run_step fences scripts/check-modules.sh
run_step fences-ratchet scripts/check-change.sh --base "$BASE" --fences-only
run_step token-fence scripts/check-tokens.sh
run_step locales scripts/check-locales.sh
run_step docs-tip scripts/check-docs.sh
run_step icons scripts/check-icons.sh
run_step no-evidence scripts/check-no-evidence.sh
# Docs drift vs the base: run the checker with --root on a worktree
# of the base tag, then diff the problem lists.
git worktree add --detach "$HOME/base-check" "$BASE" > /dev/null 2>&1
python3 scripts/check-docs.py --root "$HOME/base-check" > "$OUT/steps/docs-base.log" 2>&1 || true
git worktree remove --force "$HOME/base-check"
python3 - "$OUT" <<'PYEOF'
import re, sys
out = sys.argv[1]
summary = open(f"{out}/phase0-summary.txt").read()
exits = dict(re.findall(r"step (\S+) exit (\d+)", summary))

def section_count(log_path, header):
    try:
        text = open(log_path).read()
    except OSError:
        return -1
    lines = text.splitlines()
    n = 0
    in_section = False
    for line in lines:
        if line.startswith(header):
            in_section = True
            continue
        if in_section:
            if line.startswith("  - ") or line.startswith("  "):
                if line.strip().startswith("- ") or line.strip():
                    n += 1
                continue
            break
    return n

def problem_set(log_path):
    """Drift problem lines, normalized so a version-literal drift is
    keyed by (doc, literal) only: the workspace version in the
    message changes every release, but the same stale literal is
    the same pre-existing issue, while a literal the bump missed
    (e.g. a 0.5.0 literal on the 0.6.0 tree) is genuinely new."""
    import re as _re
    try:
        text = open(log_path).read()
    except OSError:
        return set()
    out = set()
    for l in text.splitlines():
        if not (l.startswith("  ") and l.strip()):
            continue
        line = l.strip()
        m = _re.match(r"^(.*): version literal (\d+\.\d+\.\d+) does not match workspace version (\d+\.\d+\.\d+)$", line)
        if m:
            line = f"{m.group(1)}: version literal {m.group(2)}"
        out.add(line)
    return out

reasons = []
ratchet_exit = exits.get("fences-ratchet")
if ratchet_exit not in ("0", "1"):
    reasons.append(f"fences-ratchet exit {ratchet_exit} (script error)")
else:
    try:
        ratchet_text = open(f"{out}/steps/fences-ratchet.log").read()
    except OSError:
        ratchet_text = ""
    if "preflight verdict:" not in ratchet_text:
        reasons.append("fences-ratchet log has no verdict (script error)")
for header, label in (
        ("NEW fence violations introduced by this change:", "NEW"),
        ("WORSENED fence violations (grew past the base):", "WORSENED"),
        ("RATCHET violations versus the base:", "RATCHET")):
    count = section_count(f"{out}/steps/fences-ratchet.log", header)
    if count < 0:
        reasons.append("fences-ratchet log unreadable")
        break
    if count > 0:
        reasons.append(f"fences-ratchet: {count} {label} violations")
for name in ("locales", "icons", "no-evidence"):
    if exits.get(name) not in ("0",):
        reasons.append(f"{name} exit {exits.get(name)}")
for name in ("docs-tip", "docs-base"):
    try:
        docs_text = open(f"{out}/steps/{name}.log").read()
    except OSError:
        docs_text = ""
    if ("check-docs: documentation drift found:" not in docs_text
            and "check-docs: docs match the tree" not in docs_text):
        reasons.append(f"{name} checker did not complete (script error)")
tip_docs = problem_set(f"{out}/steps/docs-tip.log")
base_docs = problem_set(f"{out}/steps/docs-base.log")
new_docs = sorted(tip_docs - base_docs)
if new_docs:
    reasons.append(f"docs: {len(new_docs)} new drift lines vs base: " + "; ".join(new_docs[:5]))
verdict = "ABORT: " + "; ".join(reasons) if reasons else "PASS"
open(f"{out}/phase0-verdict.txt", "w").write(verdict + "\n")
print("phase0 verdict:", verdict)
PYEOF
echo done > "$OUT/phase0-status"
echo "phase0 done $(date -u +%FT%TZ)" >> "$OUT/meta.txt"
