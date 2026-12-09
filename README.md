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

- [What's new in 0.9.0](#whats-new-in-090)
- [Screenshots](#screenshots)
- [Features](#features)
- [Install](#install)
- [Build from source](#build-from-source)
- [Technical reference](#technical-reference)
- [Credits](#credits)
- [Disclaimer](#disclaimer)

## What's new in 0.9.0

0.9.0 adds multiple accounts and a demo session, complete
Indonesian localization, advanced whatNext settings with an
opt-in Custom Theme, a bug center with issue management, and
business information editing that saves in place. Channels
now list only the channels you follow and own. See the full
list of changes in [CHANGELOG.md](CHANGELOG.md).

## Screenshots

| Conversation | Communities |
| --- | --- |
| ![Conversation](docs/assets/showcase-conversation.webp) | ![Communities](docs/assets/showcase-community.webp) |
| Group chat, with quotes, replies, and media | Communities, with announcements and member groups |

| Channels | Settings |
| --- | --- |
| ![Channels](docs/assets/showcase-channels.webp) | ![Settings](docs/assets/showcase-settings.webp) |
| Channels you follow and own | Settings, with profile, privacy, and chats |

## Features

- Chats, groups, communities, and channels (the channels
  you follow and own, no directory)
- Native loading spinner while content syncs, no skeleton screens
- Share a thought with emoji, visibility, and duration
- Multiple accounts on one device, switched from the profile menu
- A demo session from the link screen, no pairing needed
- Voice notes
- Location picker with an OpenStreetMap map and place search
- Voice and video calls
- Polls, reactions, replies, and forwards
- Dark and light themes, plus an opt-in Custom Theme (accent colors, gradient, corner radius) in whatNext settings
- Desktop notifications with per-category settings
- Business information editing: description, address,
  opening hours, categories, and website links
- A bug center that names where an error came from, with
  repeated errors grouped into one entry
- Advanced settings for whatNext itself, separate from the
  WhatsApp settings: renderer, render scale, frame rate
  cap, animations, media quality, cache size, and an
  optional app lock code that gates the window at launch
  (a casual-access gate on this device, not encryption)
- English and Indonesian interface languages
- An offline demo mode (`-- --demo`) with sample data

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

Clone the repo, install the per-OS system packages listed
in [CONTRIBUTING.md](CONTRIBUTING.md), then:

```sh
cargo run -p app              # live mode, link with QR or pairing code
cargo run -p app -- --demo    # offline demo with sample data
cargo test --workspace        # full test suite
```

## Technical reference

A map for readers and contributors. Deeper documents are
linked per topic; this section stays accurate to the code
in this repository.

### Architecture

whatNext is a native Rust desktop client. The interface is
drawn with egui; the WhatsApp protocol is handled by the
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust)
library, pinned to a reviewed revision. Data flows one way
in each direction: protocol events become app events, app
commands become protocol calls, and chats and messages are
written through to a local encrypted archive that loads at
start. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Interface motion is spring-based and morphs from each
surface's anchor; the contract is
[docs/MOTION.md](docs/MOTION.md).

### Workspace layout

| Crate | Responsibility |
| --- | --- |
| `crates/app` | The desktop binary: screens, settings, live session wiring, demo data |
| `crates/backend` | The backend trait and event/command protocol, the whatsapp-rust implementation, and a deterministic fake backend for tests and demos |
| `crates/core` | Pure logic with no GUI: model, theme tokens, credentials, crash reports, update logic |
| `crates/store` | The local chat archive: SQLite with versioned migrations |
| `crates/ui-kit` | Pure drawing: widgets, icons, fonts, theme helpers |
| `crates/camera` | Camera capture for video calls, one module per platform |
| `crates/features` | Compiled-in feature crates (stickers) |
| `crates/macos-url` | macOS delivery of clicked `whatNext://` links to the running app |

[MODULES.md](MODULES.md) maps the modules inside each
crate and the test command that covers each one.

### Platforms

| Platform | Package |
| --- | --- |
| Windows | `whatNext-Setup.exe` installer |
| macOS (Apple silicon) | `.dmg` and bare binary |
| Debian / Ubuntu | `.deb` (lowercase package name: `whatnext`) |
| Fedora / RPM distributions | `.rpm`, or the one-line install script |
| Any Linux (x86_64) | AppImage and bare binary |
| Arch Linux | `PKGBUILD` in `packaging/arch/` (not a release asset yet) |

Install steps per platform are in
[docs/INSTALL.md](docs/INSTALL.md). Release assets are
listed with checksums and a signature in `SHA256SUMS` and
`SHA256SUMS.sig` on every release.

### Settings, themes, and languages

WhatsApp settings (profile, privacy, chats, notifications,
business information) live in Settings and follow the
WhatsApp layout. Settings for whatNext itself (renderer,
render scale, frame rate cap, animations, media quality,
cache size, debug logging) live in their own Advanced
section, separate from the WhatsApp settings. Colors and
corner radii come from central theme tokens in
`crates/core/src/theme.rs`, with dark and light schemes.
Interface text is localized through the locale files
described in [docs/I18N.md](docs/I18N.md); English and
Indonesian ship today.

### Diagnostics

Errors surface in the bug center popup with their exact
origin (subsystem, operation, kind, and cause chain), and
repeated identical errors group into one entry with a
count. Copied or reported details are redacted: no phone
numbers, chat identifiers, message contents, or contact
names. Debug builds add a local inspector and structured
logs; release builds keep those inert.

### Protocol integration

How the whatsapp-rust integration follows the library's
documented guidance, and where it deliberately differs, is
recorded in [docs/WHATSAPP-RUST.md](docs/WHATSAPP-RUST.md).
Per-feature status is in
[docs/FEATURE-MATRIX.md](docs/FEATURE-MATRIX.md).

## Credits

whatNext is inspired by
[ZapZap](https://github.com/rafatosta/zapzap), the WhatsApp
desktop client for Linux, and is powered by
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust).
Thank you to both projects and their maintainers. The full
credit list is in [CREDITS.md](CREDITS.md).

## Disclaimer

whatNext is an unofficial client. It is not affiliated with, endorsed by, or sponsored by WhatsApp LLC or Meta Platforms, Inc. "WhatsApp" is a trademark of its respective owner.
