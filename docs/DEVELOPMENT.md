# Development

From clone to a running demo in one command per platform, and the
fast loop to iterate in afterwards. Section 3 of
[`CONTRIBUTING.md`](../CONTRIBUTING.md) is the short version of this
page; this page is the full one.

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

The lists below are what `scripts/setup.py` installs. The Debian set
is the CI and release workflow set, plus three packages the workflow
runner images preinstall but a bare machine may not have:
pkg-config, libudev-dev (the hidapi build script links libudev), and
libssl-dev (SQLCipher's amalgamation includes `openssl/crypto.h`;
without it the libsqlite3-sys build script fails).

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
  Setup. Neither is needed to develop or to run the checks.
- A compile-only cross-check of the Windows target from a Linux
  host uses the GNU target recipe in section 3 of
  [`CONTRIBUTING.md`](../CONTRIBUTING.md);
  `crates/store` vendors the OpenSSL its SQLCipher build needs for
  that target only.

### macOS

```bash
xcode-select --install
brew install cmake perl
```

The Build workflow ships Linux, Windows, and macOS artifacts
from a version tag on `main`, and only from a version tag.
Release checksum signing is covered by
[`packaging/RELEASE-SIGNING.md`](../packaging/RELEASE-SIGNING.md).
That is separate from macOS code signing and notarization:
without Apple signing credentials configured, the macOS app
and DMG ship unsigned and Gatekeeper can block the first
launch; see the macOS section of
[`docs/INSTALL.md`](INSTALL.md).

### Runtime note (Linux)

Running the app (not building it) also wants `libxkbcommon-x11-0`
present (it arrives with libxkbcommon-x11-dev above) and, for the
system tray, a D-Bus session. A headless machine has neither a
display nor a session bus; that affects running the app, not
building it.

## Toolchain and MSRV

- `rust-toolchain.toml` tracks the floating `stable` channel, with
  the rustfmt and clippy components, and CI installs stable the same
  way. The toolchain is deliberately not pinned to an older version:
  the locked dependency set in `Cargo.lock` requires a newer rustc
  than the declared floors below, so an older pin would fail before
  any project code compiles. A consequence is that a new stable
  release can change clippy or rustfmt results; if checks start
  failing after a toolchain update with no code change, compare the
  results on the previous stable (`rustup toolchain install
  <version>`) before assuming the tree regressed.
- Declared MSRV floors: the workspace floor is 1.85 (workspace
  `Cargo.toml`), and `crates/app` raises its floor to 1.89 (for
  `File::try_lock`). In practice the locked dependencies require a
  newer rustc than either floor, and cargo enforces that itself.
  Use current stable for development, and do not rely on language
  or standard library features newer than the floor of the crate
  you are editing.

## The fast loop

The fast loop is for iteration. It builds into `target-fast/` (a
separate, gitignored target directory) with the dev profile, so it
never touches the target directory the full checks and release
builds use.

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
- The full suite always goes through the repository runner
  (`scripts/dev.sh tests`, which delegates to
  `scripts/test-app.sh` in the default target directory); see
  [`docs/TESTING.md`](TESTING.md) for why a bare
  `cargo test --workspace` is not the suite interface.
- Before opening a pull request, run the full checks from section 4
  of [`CONTRIBUTING.md`](../CONTRIBUTING.md) in the default target
  directory. A green fast loop is not a substitute for them.

## Building and running

```bash
cargo run -p app                    # the real client
cargo run -p app -- --demo          # offline demo mode with sample data
cargo build --release -p app        # release build of the app
```

Demo mode never touches the network, which makes it the safest way
to explore the interface and to capture screenshots (see
[`docs/SCREENSHOTS.md`](SCREENSHOTS.md)). Live mode links or
reconnects a real account, so treat it accordingly.

Release artifacts for Linux, Windows, and macOS are built by the
Build workflow (`.github/workflows/build.yml`) from a version tag
on `main`; see section 8 of
[`CONTRIBUTING.md`](../CONTRIBUTING.md) for the release flow.
