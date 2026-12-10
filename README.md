<p align="center">
  <img src="docs/assets/icon-white.png#gh-dark-mode-only" width="120" height="120" alt="whatNext">
  <img src="docs/assets/icon.png#gh-light-mode-only" width="120" height="120" alt="whatNext">
</p>

<h1 align="center">whatNext</h1>

<p align="center">An unofficial WhatsApp client for desktop, written in Rust.</p>

<p align="center">
  <a href="https://github.com/t3z4/whatNext/releases/latest"><img src="https://img.shields.io/github/v/release/t3z4/whatNext?style=flat-square&color=25d366&label=release" height="28" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-25d366?style=flat-square" height="28" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-25d366?style=flat-square" height="28" alt="Platform: Windows, macOS, Linux">
  <img src="https://img.shields.io/badge/built%20with-Rust-25d366?style=flat-square" height="28" alt="Built with Rust">
</p>


> Your chats, groups, status, and calls, native on your desktop.

whatNext is a native Rust application, not a web wrapper. No
browser engine, no Electron, just a fast desktop binary. The
interface is rebuilt surface by surface to match WhatsApp
native, so chats, status, calls,
settings, and menus feel like the app you already know.

![whatNext chats](docs/assets/showcase-home.webp)

## Screenshots

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-conversation.webp" alt="Conversation">
      <p align="center">Conversation</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-community.webp" alt="Communities">
      <p align="center">Communities</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-channels.webp" alt="Channels">
      <p align="center">Channels you follow and own</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-status.webp" alt="Text status composer">
      <p align="center">Text status, full screen</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-calls.webp" alt="Incoming call">
      <p align="center">Voice and video calls</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-location.webp" alt="Location picker">
      <p align="center">Location picker</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-settings.webp" alt="Settings">
      <p align="center">Settings</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-theme.webp" alt="Chat theme">
      <p align="center">Chat theme and wallpaper</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-new-chat.webp" alt="New chat">
      <p align="center">New chat</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-search.webp" alt="Search">
      <p align="center">Search chats and messages</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-group-info.webp" alt="Group info">
      <p align="center">Group info</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-media-gallery.webp" alt="Media gallery">
      <p align="center">Media, links, and docs</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-emoji-picker.webp" alt="Emoji picker">
      <p align="center">Emoji picker</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-privacy.webp" alt="Privacy settings">
      <p align="center">Privacy settings</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-archived.webp" alt="Archived chats">
      <p align="center">Archived chats</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-about.webp" alt="About whatNext">
      <p align="center">About</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/showcase-lock.webp" alt="App lock">
      <p align="center">App lock</p>
    </td>
  </tr>
</table>

## Install

whatNext runs on Windows, macOS, and Linux. Pick your platform:

| Platform | Package | Notes |
| --- | --- | --- |
| Windows (x86_64) | `whatNext-Setup.exe` | Per-user install, no administrator rights |
| macOS (Apple silicon) | `whatNext-macos-arm64.dmg` | Drag whatNext into Applications; no Intel build |
| Debian, Ubuntu (x86_64) | `whatnext_<version>_amd64.deb` | Install with your package manager |
| Fedora, RHEL (x86_64) | `whatNext-linux-x86_64.rpm` | Or the one-line installer below |
| Any Linux (x86_64) | `whatNext-linux-x86_64.AppImage` | No installation, no administrator rights |
| Arch Linux | `PKGBUILD` | In `packaging/arch`, build with `makepkg -si` |

Linux and macOS releases also include a bare binary
(`whatNext-linux-x86_64` and `whatNext-macos-arm64`) for
people who prefer to manage the file themselves. Every
release includes `SHA256SUMS` and its signature
`SHA256SUMS.sig` so downloads can be verified before
installing.

Download the package for your platform from the
[latest release](https://github.com/t3z4/whatNext/releases/latest).
Full step-by-step instructions for every platform are in
[docs/INSTALL.md](docs/INSTALL.md).

One line on Linux (RPM). It downloads the latest release, verifies
its checksum and signature, and installs, updates, or repairs
whatNext in place:

```sh
curl -fsSL https://github.com/t3z4/whatNext/releases/latest/download/install.sh | sh
```

Linux (AppImage), no installation and no administrator rights:

```sh
curl -LO https://github.com/t3z4/whatNext/releases/latest/download/whatNext-linux-x86_64.AppImage
chmod +x whatNext-linux-x86_64.AppImage
./whatNext-linux-x86_64.AppImage
```

Arch Linux:

```sh
git clone https://github.com/t3z4/whatNext.git
cd whatNext/packaging/arch
makepkg -si
```

## Getting started

1. Install whatNext for your platform and open it.
2. On your phone, open WhatsApp, then Settings, then Linked
   devices, then Link a device.
3. Scan the QR code whatNext shows, or choose the pairing
   code option and enter the code on your phone.
4. Wait for the first sync to finish. Chats, groups,
   communities, channels, status, and calls then appear in
   the left panel.

whatNext links as a companion device, the same way WhatsApp
Web does, so your phone stays the primary device. You can
add another account later from the profile menu without
unlinking the first one, and the link screen also offers a
demo session with sample data if you want to look around
before pairing.


## Usage

Chats, groups, communities, channels, status, and calls live in
the left panel and the conversation beside it. Settings opens
from the rail, and the profile, privacy, notification, theme,
and wallpaper choices are there. Search finds chats and
messages, and the attach menu sends photos, videos, documents,
voice notes, stickers, polls, and locations.

whatNext is an unofficial client and is not affiliated
with WhatsApp or Meta. Feature coverage and known limits
are listed in [docs/FEATURE-MATRIX.md](docs/FEATURE-MATRIX.md),
and technical details are in
[docs/TECHNICAL.md](docs/TECHNICAL.md).

## For developers and agents

whatNext can be driven and verified without clicking through
the window. A headless test runner exercises the backend
contract against a deterministic fake backend, a demo mode and
surface flags open any screen for screenshots, and a local dev
protocol can navigate, search, and assert state in debug
builds. Real-device live testing is opt-in, owner-present,
and allowlist-gated. The full guide is in
[FOR_YOUR_AGENT.md](FOR_YOUR_AGENT.md), and building from
source is covered in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## License

whatNext is released under the [MIT License](LICENSE).

Inspired by [ZapZap](https://github.com/rafatosta/zapzap),
powered by
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust).
See [CREDITS.md](CREDITS.md) for the full credit list.
