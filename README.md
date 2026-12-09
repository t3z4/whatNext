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

![Chats](docs/assets/showcase-home.webp)

## Contents

- [What's new in 0.8.0](#whats-new-in-080)
- [Screenshots](#screenshots)
- [Features](#features)
- [Install](#install)
- [Build from source](#build-from-source)
- [Disclaimer](#disclaimer)

## What's new in 0.8.0

0.8.0 adds chat multi-select with bulk actions, drag and drop
files into the open chat, a complete photo editor, the native
poll builder, and message search on a trigram full-text index.
See the full list of changes in [CHANGELOG.md](CHANGELOG.md).

## Screenshots

| Conversation | Communities |
| --- | --- |
| ![Conversation](docs/assets/showcase-conversation.webp) | ![Communities](docs/assets/showcase-community.webp) |
| Group chat, with quotes, replies, and media | Communities, with announcements and member groups |

| Channels | Settings |
| --- | --- |
| ![Channels](docs/assets/showcase-channels.webp) | ![Settings](docs/assets/showcase-settings.webp) |
| Channels, with search | Settings, with profile, privacy, and chats |

## Features

- Chats, groups, communities, and channels
- Multiple accounts on one device, switched from the profile menu
- A demo session from the link screen, no pairing needed
- Voice notes
- Voice and video calls
- Polls, reactions, replies, and forwards
- Dark and light themes
- Desktop notifications
- Advanced settings: renderer, render scale, frame rate cap, media quality, cache size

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

### Linux (AppImage)

Download the AppImage, make it executable, and run it.
No installation and no administrator rights needed:

```sh
curl -LO https://github.com/t3z4/whatNext/releases/latest/download/whatNext-linux-x86_64.AppImage
chmod +x whatNext-linux-x86_64.AppImage
./whatNext-linux-x86_64.AppImage
```

For Debian and Ubuntu, Windows, and macOS, see [docs/INSTALL.md](docs/INSTALL.md).

Run whatNext, then link your phone with the QR code or a pairing code, the same way as WhatsApp Web.

## Build from source

See the development setup in
[CONTRIBUTING.md](CONTRIBUTING.md): clone the repo,
install the per-OS system packages, then
`cargo run -p app` (add `-- --demo` for the offline demo
mode).

## Disclaimer

whatNext is an unofficial client. It is not affiliated with, endorsed by, or sponsored by WhatsApp LLC or Meta Platforms, Inc. "WhatsApp" is a trademark of its respective owner.
