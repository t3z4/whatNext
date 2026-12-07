#!/bin/sh
# Token fence (wave 0.5.0, T1). See scripts/check-tokens.py.
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/check-tokens.py "$@"
