#!/bin/sh
# Fast inner dev loop. See docs/DEVELOPMENT.md.
#
# Every command here builds into target-fast/ (already in .gitignore),
# the throwaway dev target dir, with the dev profile. The fast loop
# is for iteration only: gate and release evidence always comes from
# the default target dir and the commands in CONTRIBUTING.md
# section 4, never from target-fast.
#
# Usage:
#   scripts/dev.sh check [crate]        cargo check -p <crate> (default: app)
#   scripts/dev.sh check-all            cargo check --workspace --all-targets
#   scripts/dev.sh run [app args...]    cargo run -p app (e.g. run -- --demo)
#   scripts/dev.sh test <filter> [crate]  cargo test -p <crate> -- <filter>
#   scripts/dev.sh test-one <name> [crate]  one test, --exact
#   scripts/dev.sh tests                the full suite via the repo
#                                       runner (scripts/test-app.sh)
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target-fast}"

cmd="${1:-}"
case "$cmd" in
    check)
        crate="${2:-app}"
        exec cargo check -p "$crate" --all-targets
        ;;
    check-all)
        exec cargo check --workspace --all-targets
        ;;
    run)
        shift
        exec cargo run -p app "$@"
        ;;
    test)
        filter="${2:?usage: scripts/dev.sh test <filter> [crate]}"
        crate="${3:-app}"
        exec cargo test -p "$crate" -- "$filter"
        ;;
    test-one)
        name="${2:?usage: scripts/dev.sh test-one <exact-test-name> [crate]}"
        crate="${3:-app}"
        exec cargo test -p "$crate" -- --exact "$name"
        ;;
    tests)
        # The full suite belongs to the DX-01 runner, in the default
        # target dir: unset the fast target so runner numbers stay
        # comparable with the gate's.
        unset CARGO_TARGET_DIR
        exec scripts/test-app.sh
        ;;
    *)
        echo "usage: scripts/dev.sh check [crate] | check-all | run [args] | test <filter> [crate] | test-one <name> [crate] | tests" >&2
        exit 2
        ;;
esac
