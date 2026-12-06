#!/bin/sh
# One-command development setup and environment doctor.
# See docs/DEVELOPMENT.md and scripts/setup.py.
# Usage: scripts/setup.sh [--doctor]
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/setup.py "$@"
