#!/bin/sh
# Screenshot / QC rig: named scenario captures and before/after pairs
# under Xvfb with the demo dataset or the fake backend. See
# docs/SCREENSHOTS.md and scripts/shots.toml.
# Usage: scripts/shots.sh --list
#        scripts/shots.sh --check-catalog
#        scripts/shots.sh <scenario> [more scenarios] [--out DIR]
#        scripts/shots.sh --all
#        scripts/shots.sh --pair --base <ref> --candidate <ref> <scenario>
#        scripts/shots.sh --verify-stability <scenario>
set -eu
cd "$(dirname "$0")/.."
exec python3 scripts/shots.py "$@"
