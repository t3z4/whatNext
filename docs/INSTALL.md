# Install

### Linux (RPM)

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

### Linux (Debian and Ubuntu)

Download the `.deb` for the release, for example
`whatnext_0.5.0_amd64.deb`, from
[Releases](https://github.com/t3z4/whatNext/releases) and
install it yourself:

```sh
sudo apt install ./whatnext_0.5.0_amd64.deb
```

### Windows

Download `whatNext-Setup.exe` from
[Releases](https://github.com/t3z4/whatNext/releases) and
run it. It installs per user, no administrator rights
needed, and adds a Start menu shortcut. Run it again to
update or repair.

### macOS (Apple Silicon)

Download `whatNext-macos-arm64.dmg` from
[Releases](https://github.com/t3z4/whatNext/releases),
open it, and drag whatNext into Applications. The macOS
build is arm64 only; there is no Intel build.

Run whatNext, then link your phone with the QR code or a pairing code, the same way as WhatsApp Web.
