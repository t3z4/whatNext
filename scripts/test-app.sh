#!/bin/sh
# Workspace test runner: chunked app suite, isolation, classified
# failures, inventory hash. See docs/TESTING.md and
# scripts/test_app.py.
# Usage: scripts/test-app.sh [--chunk-size N] [--threads N] [--plain]
#        scripts/test-app.sh --inventory [--inventory-out FILE]
#        scripts/test-app.sh --inventory-diff SAVED-INVENTORY
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/test_app.py "$@"
