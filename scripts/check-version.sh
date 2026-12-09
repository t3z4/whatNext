#!/bin/sh
# Version synchronization checks. See scripts/check-version.py.
# Usage: scripts/check-version.sh [--tag vX.Y.Z]
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/check-version.py "$@"
