# Installing whatNext

Every release publishes its assets on the
[Releases](https://github.com/t3z4/whatNext/releases) page,
together with `SHA256SUMS` and its signature
`SHA256SUMS.sig`. The steps below download from the latest
release. Windows ships only the installer
(`whatNext-Setup.exe`). Linux ships an RPM, a `.deb`, an AppImage, and
the raw binary.

## Linux (RPM)

One line, using the install script. It downloads the latest
release, verifies its checksum and signature, and installs,
updates, or repairs whatNext in place:

```sh
curl -fsSL https://github.com/t3z4/whatNext/releases/latest/download/install.sh | sh
```

Or download `whatNext-linux-x86_64.rpm` from
[Releases](https://github.com/t3z4/whatNext/releases) and
install it yourself:

```sh
sudo dnf install ./whatNext-linux-x86_64.rpm
```

## Linux (Debian and Ubuntu)

Download the `.deb` for the release, for example
`whatnext_0.8.0_amd64.deb`, from
[Releases](https://github.com/t3z4/whatNext/releases) and
install it yourself:

```sh
sudo apt install ./whatnext_0.8.0_amd64.deb
```

## Linux (Arch)

Arch is not a release asset yet. Build the package from
the `PKGBUILD` in this repository:

```sh
git clone https://github.com/t3z4/whatNext.git
cd whatNext/packaging/arch
makepkg -si
```

That builds whatNext from source and installs it with
pacman, including the desktop entry and icon. The
AppImage above also runs on Arch as-is.

## Linux (AppImage)

Download the AppImage, make it executable, and run it.
No installation and no administrator rights needed:

```sh
curl -LO https://github.com/t3z4/whatNext/releases/latest/download/whatNext-linux-x86_64.AppImage
chmod +x whatNext-linux-x86_64.AppImage
./whatNext-linux-x86_64.AppImage
```

To update, download the new AppImage the same way and
replace the old file, or let the in-app updater handle it.

## Windows

Download `whatNext-Setup.exe` from
[Releases](https://github.com/t3z4/whatNext/releases) and
run it. It installs per user, no administrator rights
needed, and adds a Start menu shortcut. Run it again to
update or repair. The in-app updater does the same thing:
it downloads and verifies `whatNext-Setup.exe`, then launches
it and closes whatNext while the installer runs.

## macOS (Apple Silicon)

Download `whatNext-macos-arm64.dmg` from
[Releases](https://github.com/t3z4/whatNext/releases),
open it, and drag whatNext into Applications. The macOS
build is arm64 only; there is no Intel build.

Run whatNext, then link your phone with the QR code or a
pairing code, the same way as WhatsApp Web.
