#!/bin/sh
# Locale catalog checks (DX-11). See docs/I18N.md and
# scripts/check-locales.py.
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/check-locales.py "$@"
