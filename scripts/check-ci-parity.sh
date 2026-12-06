#!/bin/sh
# CI parity checker: proves the workflows and the local gate are
# the same thing. See scripts/check_ci_parity.py and
# docs/CI-PARITY.md.
# Usage: scripts/check-ci-parity.sh
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/check_ci_parity.py "$@"
