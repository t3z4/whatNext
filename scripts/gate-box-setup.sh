#!/bin/sh
# One-time setup for a dedicated whatNext gate box.
# Runs on the box (never on the maintainer machine). Usage:
#   sh ~/gate-box-setup.sh [--nextest]
# Test-partition boxes need --nextest; every gate box gets sccache
# for the shared compile cache (scripts/gate-cache.sh). The remote
# cache backend, if any, is operator config in ~/gate-cache.env and
# is deliberately not set up here: it holds credentials.
# Writes ~/setup-gate.log and ~/setup-gate.status (done) when finished.
set -u
LOG="$HOME/setup-gate.log"
exec > "$LOG" 2>&1
echo "setup start $(date -u +%FT%TZ)"
# 1. checkout (HTTPS; boxes carry no SSH key)
if [ ! -d "$HOME/whatNext/.git" ]; then
  git clone https://github.com/t3z4/whatNext.git "$HOME/whatNext" || exit 1
fi
cd "$HOME/whatNext" || exit 1
git fetch origin || exit 1
git checkout -B main origin/main || exit 1
echo "head: $(git rev-parse HEAD)"
# 2. system packages (CONTRIBUTING.md section 3)
export DEBIAN_FRONTEND=noninteractive
sudo apt-get update -qq || exit 1
sudo apt-get install -y build-essential cmake perl clang libclang-dev libasound2-dev libpipewire-0.3-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev libgtk-3-dev libopus-dev pkg-config libudev-dev libssl-dev || exit 1
# 3. toolchain components (inside the repo: the pinned stable toolchain)
rustup component add rustfmt clippy || exit 1
echo "rustc: $(rustc --version)"
echo "cargo: $(cargo --version)"
# 4. helpers: sweep (disk hygiene), sccache (shared compile cache),
# nextest on test-partition boxes.
cargo install cargo-sweep --locked || exit 1
cargo install sccache --locked || exit 1
if [ "${1:-}" = "--nextest" ]; then
  cargo install cargo-nextest --locked || exit 1
fi
echo "cargo-nextest: $(cargo nextest --version 2>/dev/null || echo 'not installed')"
echo "cargo-sweep: $(cargo sweep --version)"
echo "sccache: $(sccache --version)"
# 5. disk
df -h "$HOME" | tail -1
echo "setup done $(date -u +%FT%TZ)"
echo done > "$HOME/setup-gate.status"
