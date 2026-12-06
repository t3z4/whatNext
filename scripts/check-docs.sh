#!/bin/sh
# Documentation drift checker. See scripts/check-docs.py.
# Usage: scripts/check-docs.sh
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/check-docs.py "$@"
