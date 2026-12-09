#!/bin/sh
# The feature-matrix legs: exactly the steps the feature-matrix
# job of .github/workflows/ci.yml runs, in the same order. The
# workflow calls this script and a developer can run it locally;
# scripts/check-ci-parity.sh proves the wiring mechanically.
#
# These are the feature combinations the workspace build cannot
# see: the app crate enables the backend calls feature, so
# feature unification hides a broken standalone backend resolve,
# and the store crate is never resolved on its own.
set -eu
cd "$(dirname "$0")/../.."

echo "== feature-matrix: backend, default features =="
cargo check --locked -p backend

echo "== feature-matrix: backend, calls feature =="
cargo check --locked -p backend --features calls

echo "== feature-matrix: backend, no default features =="
cargo check --locked -p backend --no-default-features

echo "== feature-matrix: store, standalone resolve =="
cargo check --locked -p store

echo "== feature-matrix: clippy on the standalone resolves =="
cargo clippy --locked -p backend -p store --all-targets -- -D warnings

echo "== feature-matrix: ok =="
