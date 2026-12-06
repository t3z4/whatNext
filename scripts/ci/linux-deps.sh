#!/bin/sh
# System dependencies for the Linux jobs, shared by CI, the
# release build, the nightly build, and a local machine running
# the gate. This is the single source for the apt package list:
# the workflows call this script instead of carrying their own
# copies, and CONTRIBUTING.md section 3 points here too.
#
# Usage: scripts/ci/linux-deps.sh [--release]
#   --release   also install the packaging tools the Linux
#               release job needs (rpm, dpkg-dev).
#
# The list is the union of what the CI jobs installed inline
# before DX-06 and what CONTRIBUTING.md section 3 requires on a
# bare machine: pkg-config, libudev-dev, and libssl-dev were
# documented locally but missing from the workflow lists, which
# only worked because the GitHub runner images preinstall them.
# Installing them explicitly makes the CI environment and the
# documented local environment the same set.
set -eu

extra=""
for arg in "$@"; do
    case "$arg" in
        --release) extra="rpm dpkg-dev" ;;
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

SUDO=""
if [ "$(id -u)" -ne 0 ]; then
    SUDO="sudo"
fi

# shellcheck disable=SC2086
$SUDO apt-get update
# shellcheck disable=SC2086
$SUDO apt-get install -y build-essential cmake perl clang \
    libclang-dev libasound2-dev libpipewire-0.3-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
    libgl1-mesa-dev libgtk-3-dev libopus-dev pkg-config \
    libudev-dev libssl-dev $extra
