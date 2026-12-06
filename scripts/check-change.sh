#!/bin/sh
# Change preflight: module fences plus the CI cargo legs, run
# against the change's merge-base before merge. See
# scripts/check_change.py for the modes and CONTRIBUTING.md
# section 4 for the workflow.
# Usage: scripts/check-change.sh [--base <git-ref>] [--full]
#        [--fences-only] [--headroom] [--platform]
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/check_change.py "$@"
