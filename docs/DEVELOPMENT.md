# Development

From clone to a running demo in one command per platform, and the
fast loop to iterate in afterwards. CONTRIBUTING.md section 3 is the
short version of this page; this page is the full one, including the
measured numbers.

## Quick start

```bash
git clone https://github.com/t3z4/whatNext
cd whatNext
scripts/setup.sh                  # Linux and macOS
cargo run -p app -- --demo        # offline demo mode with sample data
```

On Windows, from PowerShell: `scripts/setup.ps1`, then the same
`cargo run` commands.

`scripts/setup.sh` installs the system packages for your distro
family (Debian/Ubuntu, Fedora/RPM, Arch) or Homebrew packages on
macOS, adds the rustfmt and clippy components through rustup (and
installs rustup itself through the official installer when it is
absent), and finishes by running the doctor. The Windows script
installs what winget can (CMake, Strawberry Perl), adds the Rust
components, and reports the one piece it cannot install for you:
Visual Studio Build Tools with the C++ workload, whose selection
needs the installer UI.

## The doctor

```bash
scripts/setup.sh --doctor         # Linux and macOS
scripts/setup.ps1 -Doctor         # Windows
```

The doctor reports, before the first compile error does:

- cargo/rustc presence and version against the MSRV floors below,
- the rustfmt and clippy components,
- the build commands (cc, cmake, perl, clang, pkg-config),
- on Linux, every pkg-config module the native build links:
  alsa, libpipewire-0.3, xkbcommon, xkbcommon-x11, wayland-client,
  gl, gtk+-3.0, opus, libudev, libcrypto.

It exits nonzero and names a fix for each problem it finds. Run it
first whenever a build fails on a new machine; most "does not
compile" reports are one of its lines.

## Per-OS dependencies

The lists below are what `scripts/setup.py` encodes. The Debian set
is the CI/release workflow set, plus three packages the workflow
runner images preinstall but a bare machine does not have:
pkg-config, libudev-dev (the hidapi build script links libudev),
and libssl-dev (SQLCipher's amalgamation includes
`openssl/crypto.h`; without it `cargo check -p app` dies inside
the libsqlite3-sys build script, measured on a bare Debian box).

### Debian/Ubuntu

```bash
sudo apt-get install -y build-essential cmake perl clang \
  libclang-dev libasound2-dev libpipewire-0.3-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libgl1-mesa-dev libgtk-3-dev libopus-dev pkg-config \
  libudev-dev libssl-dev
```

### Fedora/RPM

```bash
sudo dnf install -y gcc gcc-c++ make cmake perl clang clang-devel \
  alsa-lib-devel pipewire-devel libxkbcommon-devel \
  libxkbcommon-x11-devel wayland-devel mesa-libGL-devel \
  gtk3-devel opus-devel pkgconf-pkg-config systemd-devel \
  openssl-devel
```

(systemd-devel ships the libudev headers and libudev.pc.)

### Arch

```bash
sudo pacman -S --needed base-devel cmake perl clang alsa-lib \
  pipewire libxkbcommon libxkbcommon-x11 wayland mesa gtk3 opus \
  pkgconf systemd-libs openssl
```

(systemd-libs ships libudev on Arch.)

### Windows

- Visual Studio Build Tools, "Desktop development with C++"
  workload (manual install; the doctor detects it via vswhere).
- CMake and Strawberry Perl on PATH
  (`winget install Kitware.CMake`,
  `winget install StrawberryPerl.StrawberryPerl`); the setup script
  runs both when winget is present.
- Dev builds need nothing else. The release build additionally
  needs OpenSSL from vcpkg, exactly as the Build workflow does it:
  `vcpkg install openssl:x64-windows` and the `OPENSSL_DIR`,
  `OPENSSL_LIB_DIR`, `OPENSSL_INCLUDE_DIR` variables pointed at
  the installed triplet. Packaging a release also needs Inno
  Setup. Neither is needed to develop or to run the gate.
- A compile-only cross-check of the Windows target from a Linux
  host uses the GNU target recipe in CONTRIBUTING.md section 3;
  `crates/store` vendors the OpenSSL its SQLCipher build needs for
  that target only.

### macOS

```bash
xcode-select --install
brew install cmake perl
```

The stable Build workflow ships Linux and Windows artifacts;
macOS artifacts exist only in the nightly prerelease, so macOS is
a supported development platform and an experimental release one.
Signing and notarization for macOS builds are covered by
`packaging/RELEASE-SIGNING.md` and the nightly workflow, not here.

### Runtime note (Linux)

Running the app (not building it) also wants `libxkbcommon-x11-0`
present (it arrives with libxkbcommon-x11-dev above) and, for the
system tray, a D-Bus session; headless boxes have neither a display
nor a session bus, which is what demo screenshots work around, not
a build problem.

## Toolchain and MSRV

- `rust-toolchain.toml` tracks floating `stable`, with the rustfmt
  and clippy components. This is a deliberate resolution, not an
  oversight: pinning the toolchain the lint ceilings were measured
  on was tried in this package and measured broken. `clippy.toml`'s
  thresholds were measured on clippy 1.93.1, but the locked egui
  0.37 set in Cargo.lock declares `rust-version 1.95`, so a 1.93.1
  pin makes `cargo check -p app` fail before any project code is
  compiled. Until the ceilings are re-measured and the pin becomes
  possible again, stable floats and CI floats with it.
- Consequence, stated plainly: a new stable release can move
  clippy results and fence maxima. When that happens, re-measure
  before assuming the tree regressed: run the gate on the previous
  stable (rustup toolchain install <version>) and on the new one,
  and diff the failure sets. The DX-02 measurement run is an
  example: on stable 1.100.1 the base tree shows 127 pre-existing
  rustfmt diffs and 2 pre-existing clippy errors in `core` that
  1.93.1-era tooling did not produce.
- MSRV floors, named per crate: the workspace floor is 1.85
  (workspace `Cargo.toml`), and `crates/app` raises its floor to
  1.89 (`File::try_lock`). The effective floor today is higher:
  locked dependencies (egui 0.37) require 1.95, and cargo enforces
  that itself. Floors are documented truthfully here; raising a
  declared floor is a maintainer decision, not a docs fix.

## The fast loop

The fast loop is for iteration. It builds into `target-fast/` (a
separate, gitignored target dir) with the dev profile, so it never
touches the target dir the gate and release builds use, and its
results are never gate or release evidence.

```bash
scripts/dev.sh check [crate]          # cargo check -p <crate> --all-targets (default: app)
scripts/dev.sh check-all              # cargo check --workspace --all-targets
scripts/dev.sh run -- --demo          # cargo run -p app, args after --
scripts/dev.sh test <filter> [crate]  # cargo test -p <crate> -- <filter>
scripts/dev.sh test-one <name> [crate]  # one test, --exact
scripts/dev.sh tests                  # the full suite via scripts/test-app.sh
```

Rules of thumb:

- One test by name beats the suite while iterating: `test-one`
  runs exactly one test in a warm target-fast in seconds.
- The full suite always goes through the repo runner
  (`scripts/dev.sh tests`, which delegates to
  `scripts/test-app.sh` in the default target dir); see
  docs/TESTING.md for why a bare `cargo test --workspace` is not
  the suite interface.
- Before opening a PR, run the real gate from CONTRIBUTING.md
  section 4 in the default target dir. The fast loop being green
  is not the gate being green.

## Driving the app as an agent

`--surface <name>` opens any screen or dialog surface at
startup, `--state-dump <path>` writes a machine-readable JSON
state summary (counts and mode only), `--diagnostic-bundle`
exports the one-click debug bundle, and `--dev-protocol`
opens a local file channel (state, navigate, select_chat,
surfaces, export_bundle, screenshot) for driving the running
app. The full contract is in `FOR_YOUR_AGENT.md` at the repo
root; keep it in lockstep with the code.

### Why there is no [profile.dev] override

Measured on the reference box (below), a `[profile.dev]`
`debug = 1` override bought nothing for the loop's main verb:
cold `cargo check -p backend` took 70 s at the default `debug = 2`
and 70 s at `debug = 1`, and a warm re-check after touching
`crates/backend/src/lib.rs` took 1 s either way. Check builds are
frontend-bound, not debuginfo-bound, so the workspace `Cargo.toml`
keeps the default dev profile. If a future measurement on a
different verb (a full `cargo build` of the app, say) shows a real
win, add the override with the numbers in the commit, the same
standard the release profile's comments follow.

## Measured times (reference venue)

Venue: an Upstash Box, large (8 vCPU, 16 GiB), aarch64, Debian 13,
rustc 1.100.1 (floating stable at measurement time), pids.max 512,
30 GB disk. Measured 2026-12-06 for DX-02. Your laptop will differ;
the shape (what dominates what) is the point.

| Command | Cold | Warm |
|---|---|---|
| `scripts/setup.sh` on the bare box (16 apt packages, components, doctor) | 52 s | n/a |
| `scripts/dev.sh check core` (fresh target-fast) | 6 s | n/a |
| `cargo check -p backend` (fresh target dir) | 70 s | 1 s after touching `crates/backend/src/lib.rs` |
| `cargo check -p store` (standalone resolve) | 47 s | n/a |
| `scripts/dev.sh test-one bidi::tests::latin_text_is_byte_identical core` | n/a | 9 s |
| `cargo check -p app` | blocked | blocked |

`cargo check -p app` is blocked on this tree by a backend defect
that predates this package: with the `calls` feature unified in
through the app, `cargo check -p backend --features calls` fails
with 3 errors (E0364, E0603, E0308 around
`decline_ringing_call`), and the app check reaches the same failure
after 82 s of dependency builds. The backend without `calls`
checks clean (70 s above). When that fix lands, this row gets a
real number in the same commit that verifies it.

No full-gate time is published here on purpose: while base legs
are red (the calls defect above, plus the fences and fmt/clippy
drift recorded in the DX-02 evidence), a single gate number would
be fiction of the same kind this package exists to remove.
