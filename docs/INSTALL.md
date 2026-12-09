# Installing whatNext

Every release publishes its assets on the
[Releases](https://github.com/t3z4/whatNext/releases) page,
together with `SHA256SUMS` and its signature
`SHA256SUMS.sig`. The steps below download from the latest
release. Windows ships only the installer
(`whatNext-Setup.exe`). macOS (Apple silicon) ships a disk
image (`whatNext-macos-arm64.dmg`) and a bare binary
(`whatNext-macos-arm64`). Linux (x86_64) ships an RPM
(`whatNext-linux-x86_64.rpm`), a `.deb`
(`whatnext_<version>_amd64.deb`), an AppImage
(`whatNext-linux-x86_64.AppImage`), and a bare binary
(`whatNext-linux-x86_64`). Arch Linux builds from the
`PKGBUILD` in this repository.

## Verify a download

The one-line RPM installer and the in-app updater verify
the checksum and signature for you. For a manual download,
fetch `SHA256SUMS` from the same release and compare the
hash of the file you downloaded with the line for that
file. On Linux:

```sh
sha256sum --ignore-missing -c SHA256SUMS
```

On macOS, use `shasum -a 256 <file>`; on Windows, use
`certutil -hashfile <file> SHA256`. A mismatch means the
download is incomplete or altered: download it again and
do not install the mismatched file.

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

Download the `.deb` for the release
(`whatnext_<version>_amd64.deb`, where `<version>` is the
release version) from
[Releases](https://github.com/t3z4/whatNext/releases) and
install it yourself:

```sh
sudo apt install ./whatnext_<version>_amd64.deb
```

To update, download the newer `.deb` and install it the
same way, or let the in-app updater handle it.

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

## Linux and macOS (bare binary)

The bare binary (`whatNext-linux-x86_64` on Linux,
`whatNext-macos-arm64` on macOS) is the app with no
installer and no desktop integration. Download it, make
it executable, and run it:

```sh
chmod +x whatNext-linux-x86_64
./whatNext-linux-x86_64
```

Use the same two commands with `whatNext-macos-arm64` on
macOS. The packaged options above are the better default:
they add the desktop entry or app bundle and update
through the normal path.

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

The macOS build is not signed or notarized, so Gatekeeper
can block the first launch with a warning that the app
cannot be verified. If that happens, right-click (or
Control-click) whatNext in Applications and choose Open,
then confirm; or allow it under System Settings, Privacy
and Security. Verify the download against `SHA256SUMS`
first, as described above.

## First run

Run whatNext, then link your phone: on the phone, open
WhatsApp, then Settings, then Linked devices, then Link a
device, and scan the QR code whatNext shows or enter its
pairing code. The first sync can take a little while;
chats appear as it completes.

## Removing whatNext

Remove the package with the same tool that installed it:
`sudo dnf remove whatNext` on Fedora and RHEL,
`sudo apt remove whatnext` on Debian and Ubuntu,
`sudo pacman -R whatnext` on Arch, the Windows Settings
apps list for the installer, or dragging the app to the
Trash on macOS. For the AppImage and bare binary, delete
the file. Removing the app does not unlink it from your
phone: to end the link, remove the device under WhatsApp,
Settings, Linked devices on the phone.
