#!/bin/sh
# The Linux gate: exactly the legs the linux job of
# .github/workflows/ci.yml runs, in the same order, plus one
# optional leg. The workflow calls this script, and a developer
# runs the same script locally, so the two cannot drift apart;
# scripts/check-ci-parity.sh proves the wiring mechanically.
#
# Usage: scripts/ci/gate.sh [--with-check] [--skip-test]
#        [--skip-release] [--skip-fmt] [--skip-clippy]
#   (default)       cargo fmt --all -- --check
#                   cargo clippy --workspace --all-targets
#                     --all-features -- -D warnings
#                   cargo test --workspace
#                   cargo build --release -p app
#   --with-check    also run cargo check --workspace
#                   --all-targets, after the format leg. This
#                   leg was in CONTRIBUTING.md section 4 but
#                   not in CI before DX-06; it stays opt-in
#                   because clippy --all-targets already type
#                   checks the same targets, and the parity
#                   checker records it as a known local-only
#                   leg rather than letting it drift silently.
#   --skip-test     skip the test leg (fast loop only; the
#                   result is not the gate).
#   --skip-release  skip the release build leg.
#   --skip-fmt --skip-clippy
#                   skip those legs. The linux-arm CI job uses
#                   this pair: the ARM jobs run tests and the
#                   release build only, and the x86_64 linux
#                   job owns the format and clippy legs.
set -eu
cd "$(dirname "$0")/../.."

with_check=0
skip_test=0
skip_release=0
skip_fmt=0
skip_clippy=0
for arg in "$@"; do
    case "$arg" in
        --with-check) with_check=1 ;;
        --skip-test) skip_test=1 ;;
        --skip-release) skip_release=1 ;;
        --skip-fmt) skip_fmt=1 ;;
        --skip-clippy) skip_clippy=1 ;;
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

if [ "$skip_fmt" -eq 0 ]; then
    echo "== gate: format =="
    cargo fmt --all -- --check
fi

if [ "$with_check" -eq 1 ]; then
    echo "== gate: workspace check (local-only leg) =="
    cargo check --workspace --all-targets
fi

if [ "$skip_clippy" -eq 0 ]; then
    echo "== gate: clippy =="
    cargo clippy --workspace --all-targets --all-features -- -D warnings
fi

if [ "$skip_test" -eq 0 ]; then
    echo "== gate: tests =="
    cargo test --workspace
fi

if [ "$skip_release" -eq 0 ]; then
    echo "== gate: release build =="
    cargo build --release -p app
fi

echo "== gate: ok =="
