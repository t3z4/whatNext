#!/usr/bin/env bash
# PGO release build for the Linux x86_64 release job.
#
# Regenerates the profile-guided optimization (PGO) profile from the
# in-tree benchmark harnesses on every release build, then builds the
# app against it. No profile blob is checked in: the profile is
# retrained here, on the release runner, so it always matches the
# toolchain and the tree being released.
#
# Recipe (Stage 2, re-validated on the modularized base; see the
# re-validation report in whatNext-scratch/properf-resume/REPORT.md,
# Part 2): the release profile in Cargo.toml (PR #137) plus a profile
# trained on the drain bench (crates/store/tests/perf_drain_bench.rs)
# and the search bench (crates/core/tests/perf_search_bench.rs),
# merged with llvm-profdata and consumed with one consistent
# toolchain via -Cprofile-use=<merged profile>.
#
# Backend-trained only: the instrumented app binary is never built
# (it OOM-kills even at 16 GiB), so the training runs exercise the
# store and core benches only. The profile still applies to the
# whole app build; crates without coverage simply get no
# profile-guided layout for their cold code.
#
# Measured on aarch64 (re-validation, 7 interleaved reps per cell):
# drain upsert -4.2%..-5.6%, filter_chats -13.2% (zero overlap),
# frame p50 better in 4 of 5 demo scenarios, startup -4.6% in the
# capture set, RSS flat (+0.2%). The x86_64 release runner retrains
# the profile itself on every run, so its gain is its own
# measurement; no x86_64 number is claimed here.
#
# The Windows and macOS release jobs still build the plain release
# profile; wiring them to this script is follow-up work.
#
# Usage: run from the repository root.
#   bash scripts/pgo-release-build.sh
# Env overrides:
#   PGO_PROFILE_DIR  where the .profraw/.profdata files live
#                      (default: target/pgo-profiles)
#   PGO_TRAIN_DIR    tmpfs dir for the drain bench store files
#                      (default: /dev/shm)
set -euo pipefail

profile_dir="${PGO_PROFILE_DIR:-target/pgo-profiles}"
case "$profile_dir" in
  /*) ;;
  *) profile_dir="$PWD/$profile_dir" ;;
esac
train_dir="${PGO_TRAIN_DIR:-/dev/shm}"
merged="$profile_dir/merged.profdata"

llvm_profdata="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n "s/^host: //p")/bin/llvm-profdata"
if [ ! -x "$llvm_profdata" ]; then
  echo "llvm-profdata not found at $llvm_profdata; install it with: rustup component add llvm-tools-preview" >&2
  exit 1
fi

# A stale profile dir would mix profraw files from an earlier run
# into this merge, so start clean.
rm -rf "$profile_dir"
mkdir -p "$profile_dir"
mkdir -p "$train_dir"

# One RUSTFLAGS value for both instrumented builds, so the shared
# dependencies are instrumented once: --cap-lints allow and the
# whatNext_perf_bench cfg are what the documented invocation for
# the search bench sets (the drain bench ignores the cfg), and
# -Cprofile-generate points at the profile dir.
export RUSTFLAGS="--cap-lints allow --cfg whatNext_perf_bench -Cprofile-generate=$profile_dir"

# Instrumented build of the training harnesses only. The app crate
# is deliberately not built here: an instrumented app build
# OOM-kills even at 16 GiB.
cargo test --locked --release -p store --test perf_drain_bench --no-run --jobs 2
cargo test --locked --release -p core --features perf-bench --test perf_search_bench --no-run --jobs 2

# Training, the Stage 2 recipe: drain 20k twice and 100k once,
# filter_chats twice, message_text_matches once. Each bench runs
# in its own process, exactly as its header documents.
PERF_DRAIN_N=20000 PERF_DRAIN_DIR="$train_dir" cargo test --release -p store --test perf_drain_bench -- --ignored --nocapture --exact bench_drain
PERF_DRAIN_N=20000 PERF_DRAIN_DIR="$train_dir" cargo test --release -p store --test perf_drain_bench -- --ignored --nocapture --exact bench_drain
PERF_DRAIN_N=100000 PERF_DRAIN_DIR="$train_dir" cargo test --release -p store --test perf_drain_bench -- --ignored --nocapture --exact bench_drain
cargo test --release -p core --features perf-bench --test perf_search_bench -- --ignored --nocapture --exact bench_filter_chats_search
cargo test --release -p core --features perf-bench --test perf_search_bench -- --ignored --nocapture --exact bench_filter_chats_search
cargo test --release -p core --features perf-bench --test perf_search_bench -- --ignored --nocapture --exact bench_message_text_matches

profraw_count="$(find "$profile_dir" -name "*.profraw" | wc -l)"
if [ "$profraw_count" -eq 0 ]; then
  echo "no .profraw files in $profile_dir after training; the instrumented runs did not record a profile" >&2
  exit 1
fi

"$llvm_profdata" merge -sparse "$profile_dir"/*.profraw -o "$merged"
echo "merged $profraw_count profraw files into $merged ($(stat -c %s "$merged") bytes)"

# Profile-use build of the app. The RUSTFLAGS change rebuilds the
# workspace against the merged profile; -j1 keeps the fat-LTO
# link inside the runner memory (the instrumented app build
# OOM-kills even at 16 GiB, and this link is the same shape).
export RUSTFLAGS="-Cprofile-use=$merged"
cargo build --locked --release -p app --jobs 1

echo "PGO release binary: target/release/whatNext ($(stat -c %s target/release/whatNext) bytes)"
