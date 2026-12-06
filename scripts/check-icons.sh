#!/bin/sh
# Icon pipeline checks (DX-11). See docs/I18N.md and
# scripts/check-icons.py.
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/check-icons.py "$@"
