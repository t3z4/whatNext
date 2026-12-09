#!/bin/sh
# Module boundary fences plus the DX-11 asset pipelines (locale
# catalogs and icon registries) and the documentation drift
# checker. See MODULES.md, scripts/check_modules.py,
# scripts/check-locales.py, scripts/check-icons.py and
# scripts/check-docs.py.
# Usage: scripts/check-modules.sh [--ratchet <git-ref>]
# The --ratchet argument applies to the module fences only; the
# locale, icon and docs checks take no ref. Every checker runs
# even when another one fails, so one red fence never hides the
# other verdicts; the exit code is nonzero if any checker
# failed.
set -u
cd "$(dirname "$0")/.."
status=0
python3 scripts/check_modules.py "$@" || status=1
python3 scripts/check-locales.py || status=1
python3 scripts/check-icons.py || status=1
python3 scripts/check-docs.py || status=1
exit $status
