#!/usr/bin/env python3
"""One-command development environment setup and doctor for whatNext.

Usage:
    scripts/setup.sh             install missing system packages and
                                 Rust components, then run the doctor
    scripts/setup.sh --doctor    check only: report every missing
                                 dependency, toolchain problem, and
                                 missing component, exit nonzero if
                                 anything is missing

The package lists are the ones the CI and release workflows install
(.github/workflows/ci.yml, .github/workflows/build.yml), translated
per distro family. Setup installs only distro-packaged dependencies
(plus Rust components through rustup, and rustup itself through the
official installer when it is absent). It handles no credentials and
touches no signing material. See docs/DEVELOPMENT.md for the per-OS
tables this script encodes.
"""

import os
import platform
import re
import shutil
import subprocess
import sys

# MSRV floors, named per crate (see docs/DEVELOPMENT.md): the
# workspace declares 1.85, crates/app raises its floor to 1.89.
WORKSPACE_RUST_FLOOR = (1, 85)
APP_RUST_FLOOR = (1, 89)

# Debian/Ubuntu names are the workflow set verbatim, plus three
# packages the workflow runner images preinstall but a bare machine
# does not have: pkg-config, libudev-dev (the app crate's hidapi
# build script links libudev), and libssl-dev (SQLCipher's amalgamation
# includes openssl/crypto.h; measured on a bare Debian box, where
# `cargo check -p app` fails in the libsqlite3-sys build script
# without it).
DEBIAN_PACKAGES = [
    "build-essential",
    "cmake",
    "perl",
    "clang",
    "libclang-dev",
    "libasound2-dev",
    "libpipewire-0.3-dev",
    "libxkbcommon-dev",
    "libxkbcommon-x11-dev",
    "libwayland-dev",
    "libgl1-mesa-dev",
    "libgtk-3-dev",
    "libopus-dev",
    "pkg-config",
    "libudev-dev",
    "libssl-dev",
]

# Fedora/RPM translations of the same set, in the same order:
# build-essential -> gcc/gcc-c++/make, libclang-dev -> clang-devel,
# libasound2-dev -> alsa-lib-devel, libwayland-dev -> wayland-devel,
# libgl1-mesa-dev -> mesa-libGL-devel, libgtk-3-dev -> gtk3-devel,
# pkg-config -> pkgconf-pkg-config, libudev-dev -> systemd-devel
# (systemd-devel ships libudev.pc and the libudev headers),
# libssl-dev -> openssl-devel.
FEDORA_PACKAGES = [
    "gcc",
    "gcc-c++",
    "make",
    "cmake",
    "perl",
    "clang",
    "clang-devel",
    "alsa-lib-devel",
    "pipewire-devel",
    "libxkbcommon-devel",
    "libxkbcommon-x11-devel",
    "wayland-devel",
    "mesa-libGL-devel",
    "gtk3-devel",
    "opus-devel",
    "pkgconf-pkg-config",
    "systemd-devel",
    "openssl-devel",
]

# Arch translations of the same set, in the same order. libudev on
# Arch ships in systemd-libs; libclang ships in clang; the OpenSSL
# headers ship in openssl.
ARCH_PACKAGES = [
    "base-devel",
    "cmake",
    "perl",
    "clang",
    "alsa-lib",
    "pipewire",
    "libxkbcommon",
    "libxkbcommon-x11",
    "wayland",
    "mesa",
    "gtk3",
    "opus",
    "pkgconf",
    "systemd-libs",
    "openssl",
]

MACOS_BREW_PACKAGES = ["cmake", "perl"]

# pkg-config modules the native build links on Linux, checked by the
# doctor so a missing -dev package is named before the first compile
# error is.
LINUX_PKG_CONFIG_MODULES = [
    "alsa",
    "libpipewire-0.3",
    "xkbcommon",
    "xkbcommon-x11",
    "wayland-client",
    "gl",
    "gtk+-3.0",
    "opus",
    "libudev",
    "libcrypto",
]

LINUX_COMMANDS = ["cc", "cmake", "perl", "clang", "pkg-config"]
MACOS_COMMANDS = ["cmake", "perl"]


def run(cmd, **kwargs):
    return subprocess.run(cmd, capture_output=True, text=True, **kwargs)


def distro_family():
    """Return (family, label) for this Linux distro."""
    os_release = {}
    try:
        with open("/etc/os-release", encoding="utf-8") as handle:
            for line in handle:
                if "=" in line:
                    key, _, value = line.partition("=")
                    os_release[key.strip()] = value.strip().strip('"')
    except OSError:
        pass
    ids = {os_release.get("ID", ""), *os_release.get("ID_LIKE", "").split()}
    label = os_release.get("PRETTY_NAME", "Linux")
    if ids & {"debian", "ubuntu"}:
        return "debian", label
    if ids & {"fedora", "rhel", "centos"}:
        return "fedora", label
    if ids & {"arch"}:
        return "arch", label
    return "unknown", label


def pinned_toolchain():
    """The channel named in rust-toolchain.toml, or None."""
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    try:
        with open(os.path.join(root, "rust-toolchain.toml"), encoding="utf-8") as handle:
            for line in handle:
                match = re.match(r'\s*channel\s*=\s*"([^"]+)"', line)
                if match:
                    return match.group(1)
    except OSError:
        pass
    return None


class Doctor:
    def __init__(self):
        self.problems = []

    def ok(self, what):
        print(f"  ok        {what}")

    def missing(self, what, fix):
        self.problems.append(what)
        print(f"  MISSING   {what}  (fix: {fix})")

    def check_command(self, name, fix=None):
        if shutil.which(name):
            self.ok(f"command {name}")
        else:
            self.missing(f"command {name}", fix or "run scripts/setup.sh")

    def check_rust(self):
        if not shutil.which("cargo") or not shutil.which("rustc"):
            self.missing(
                "rust toolchain (cargo/rustc)",
                "install rustup from https://rustup.rs, then re-run setup",
            )
            return
        out = run(["rustc", "--version"]).stdout.strip()
        match = re.search(r"rustc (\d+)\.(\d+)\.(\d+)", out)
        if match:
            version = tuple(int(part) for part in match.groups())
            self.ok(f"rustc {out}")
            if version < WORKSPACE_RUST_FLOOR:
                self.missing(
                    f"rustc {version} is below the workspace MSRV 1.85",
                    "rustup update",
                )
            elif version < APP_RUST_FLOOR:
                self.missing(
                    f"rustc {version} builds the library crates but not "
                    "crates/app (app MSRV is 1.89)",
                    "rustup update",
                )
        pin = pinned_toolchain()
        if (
            pin
            and match
            and pin[0].isdigit()
            and ".".join(str(p) for p in match.groups()) != pin
        ):
            print(
                f"  note      rust-toolchain.toml pins {pin}; rustup "
                "selects it automatically inside the repo"
            )
        for component_cmd, label in (
            (["cargo", "fmt", "--version"], "rustfmt component"),
            (["cargo", "clippy", "--version"], "clippy component"),
        ):
            if run(component_cmd).returncode == 0:
                self.ok(label)
            else:
                self.missing(label, "rustup component add rustfmt clippy")

    def check_pkg_config_modules(self):
        if not shutil.which("pkg-config"):
            return  # already reported as a missing command
        for module in LINUX_PKG_CONFIG_MODULES:
            if run(["pkg-config", "--exists", module]).returncode == 0:
                self.ok(f"pkg-config module {module}")
            else:
                self.missing(
                    f"pkg-config module {module}",
                    "run scripts/setup.sh (installs the -dev package)",
                )

    def check_macos(self):
        if run(["xcode-select", "-p"]).returncode == 0:
            self.ok("Xcode command line tools")
        else:
            self.missing(
                "Xcode command line tools", "xcode-select --install"
            )
        for name in MACOS_COMMANDS:
            self.check_command(name, "brew install cmake perl")

    def report(self):
        print()
        if self.problems:
            print(f"doctor: {len(self.problems)} problem(s) found")
            return 1
        print("doctor: environment is complete")
        return 0


def install_linux(family):
    if family == "debian":
        commands = [
            ["sudo", "apt-get", "update"],
            ["sudo", "apt-get", "install", "-y", *DEBIAN_PACKAGES],
        ]
    elif family == "fedora":
        commands = [["sudo", "dnf", "install", "-y", *FEDORA_PACKAGES]]
    elif family == "arch":
        commands = [
            ["sudo", "pacman", "-S", "--needed", "--noconfirm", *ARCH_PACKAGES]
        ]
    else:
        print(
            "setup: unsupported Linux distro family; install the "
            "packages listed in docs/DEVELOPMENT.md by hand, then "
            "run scripts/setup.sh --doctor"
        )
        return 1
    for cmd in commands:
        print("+", " ".join(cmd))
        if subprocess.run(cmd).returncode != 0:
            print("setup: package install failed")
            return 1
    return 0


def install_macos():
    if not shutil.which("brew"):
        print(
            "setup: Homebrew not found; install it from "
            "https://brew.sh, then re-run setup"
        )
        return 1
    if run(["xcode-select", "-p"]).returncode != 0:
        print(
            "setup: Xcode command line tools are missing; run "
            "xcode-select --install, accept, then re-run setup"
        )
        return 1
    cmd = ["brew", "install", *MACOS_BREW_PACKAGES]
    print("+", " ".join(cmd))
    return 0 if subprocess.run(cmd).returncode == 0 else 1


def install_rust_components():
    if not shutil.which("rustup"):
        if shutil.which("cargo"):
            print(
                "setup: cargo exists but rustup does not; component "
                "checks are the doctor's job, skipping component add"
            )
            return 0
        print(
            "setup: installing rustup via the official installer "
            "(https://sh.rustup.rs)"
        )
        if not shutil.which("curl"):
            print("setup: curl is required to install rustup")
            return 1
        fetch = run(["curl", "-sSf", "https://sh.rustup.rs"])
        if fetch.returncode != 0:
            print("setup: could not download the rustup installer")
            return 1
        proc = subprocess.run(
            ["sh", "-s", "--", "-y", "--profile", "minimal",
             "--component", "rustfmt,clippy"],
            input=fetch.stdout,
            text=True,
        )
        if proc.returncode != 0:
            print("setup: rustup install failed")
            return 1
        cargo_bin = os.path.expanduser("~/.cargo/bin")
        os.environ["PATH"] = cargo_bin + os.pathsep + os.environ["PATH"]
        return 0
    cmd = ["rustup", "component", "add", "rustfmt", "clippy"]
    print("+", " ".join(cmd))
    if subprocess.run(cmd).returncode != 0:
        print("setup: rustup component add failed")
        return 1
    return 0


def doctor():
    doc = Doctor()
    system = platform.system()
    print(f"whatNext doctor ({system}, {platform.machine()})")
    doc.check_rust()
    if system == "Linux":
        family, label = distro_family()
        print(f"  distro    {label} (family: {family})")
        for name in LINUX_COMMANDS:
            doc.check_command(name)
        doc.check_pkg_config_modules()
    elif system == "Darwin":
        doc.check_macos()
    else:
        print("  note      on Windows use scripts/setup.ps1")
    return doc.report()


def main(argv):
    if argv and argv[0] in ("-h", "--help"):
        print(__doc__.strip())
        return 0
    doctor_only = "--doctor" in argv
    system = platform.system()
    if system not in ("Linux", "Darwin"):
        print("setup: use scripts/setup.ps1 on Windows")
        return 1
    if not doctor_only:
        print("whatNext setup: installing system dependencies")
        if system == "Linux":
            family, _ = distro_family()
            rc = install_linux(family)
        else:
            rc = install_macos()
        if rc != 0:
            return rc
        if install_rust_components() != 0:
            return 1
    return doctor()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
