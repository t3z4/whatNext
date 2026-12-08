<p align="center">
  <img src="docs/assets/icon-white.png#gh-dark-mode-only" width="120" alt="whatNext">
  <img src="docs/assets/icon.png#gh-light-mode-only" width="120" alt="whatNext">
</p>

<h1 align="center">whatNext</h1>

<p align="center">An unofficial WhatsApp client for desktop, written in Rust.</p>

<p align="center">
  <a href="https://github.com/t3z4/whatNext/stargazers"><img src="https://img.shields.io/github/stars/t3z4/whatNext" alt="GitHub stars"></a>
  <a href="https://github.com/t3z4/whatNext/releases"><img src="https://img.shields.io/github/v/release/t3z4/whatNext" alt="Latest release"></a>
  <a href="https://github.com/t3z4/whatNext/releases"><img src="https://img.shields.io/github/downloads/t3z4/whatNext/total" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/t3z4/whatNext" alt="License: MIT"></a>
  <a href="https://github.com/t3z4/whatNext/actions/workflows/ci.yml"><img src="https://github.com/t3z4/whatNext/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
</p>

![Chats](docs/assets/showcase-home.png)

## What's new in 0.6.0

0.6.0 continues the parity wave: settings, bubbles, mentions, status,
and the calls panel ship in their native sliced form, with dead code
and orphan locale keys cleaned up. The interface is sliced surface by
surface against native WhatsApp, with every deviation tracked in the
audit and fixed in the open. Every screenshot on this page comes from
an actual build, on the demo dataset.

## Screenshots

| Conversation | Communities |
| --- | --- |
| ![Conversation](docs/assets/showcase-conversation.png) | ![Communities](docs/assets/showcase-community.png) |
| Group chat, with quotes, replies, and media | Communities, with announcements and member groups |

| Channels | Settings |
| --- | --- |
| ![Channels](docs/assets/showcase-channels.png) | ![Settings](docs/assets/showcase-settings.png) |
| Channels, with discovery | Settings, with profile, privacy, and chats |

## Features

- Chats, groups, communities, and channels
- Voice notes
- Voice and video calls
- Polls, reactions, replies, and forwards
- Dark and light themes
- Desktop notifications

## Install

Full steps for every platform are in
[docs/INSTALL.md](docs/INSTALL.md).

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
`whatnext_0.6.0_amd64.deb`, from
[Releases](https://github.com/t3z4/whatNext/releases) and
install it yourself:

```sh
sudo apt install ./whatnext_0.6.0_amd64.deb
```

### Linux (AppImage)

Download the AppImage, make it executable, and run it.
No installation and no administrator rights needed:

```sh
curl -LO https://github.com/t3z4/whatNext/releases/latest/download/whatNext-linux-x86_64.AppImage
chmod +x whatNext-linux-x86_64.AppImage
./whatNext-linux-x86_64.AppImage
```

### Windows

Download `whatNext-Setup.exe` from
[Releases](https://github.com/t3z4/whatNext/releases) and
run it. It installs per user, no administrator rights
needed, and adds a Start menu shortcut. Run it again to
update or repair. The in-app updater does the same thing:
it downloads and verifies `whatNext-Setup.exe`, then launches
it and closes whatNext while the installer runs.

### macOS (Apple Silicon)

Download `whatNext-macos-arm64.dmg` from
[Releases](https://github.com/t3z4/whatNext/releases),
open it, and drag whatNext into Applications. The macOS
build is arm64 only; there is no Intel build.

Run whatNext, then link your phone with the QR code or a pairing code, the same way as WhatsApp Web.

## Build from source

See the development setup in
[CONTRIBUTING.md](CONTRIBUTING.md): clone the repo,
install the per-OS system packages, then
`cargo run -p app` (add `-- --demo` for the offline demo
mode).

## Disclaimer

whatNext is an unofficial client. It is not affiliated with, endorsed by, or sponsored by WhatsApp LLC or Meta Platforms, Inc. "WhatsApp" is a trademark of its respective owner.
