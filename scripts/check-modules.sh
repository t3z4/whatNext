#!/bin/sh
# Module boundary fences plus the documentation drift checker.
# See MODULES.md, scripts/check_modules.py, and scripts/check-docs.py.
# Usage: scripts/check-modules.sh [--ratchet <git-ref>]
set -eu
cd "$(dirname "$0")/.."
python3 scripts/check_modules.py "$@"
python3 scripts/check-docs.py
