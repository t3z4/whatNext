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
      <img src="docs/assets/showcase-lock.webp" alt="App lock">
      <p align="center">App lock</p>
    </td>
  </tr>
</table>

## Install

whatNext runs on Windows, macOS, and Linux. Pick your platform:

| Platform | Package | Notes |
| --- | --- | --- |
| Windows | `Setup.exe` installer | Per-user install, no administrator rights |
| macOS | `.dmg` | Apple silicon |
| Debian, Ubuntu | `.deb` | Install with your package manager |
| Fedora, RHEL | `.rpm` | Or the one-line installer below |
| Any Linux | `.AppImage` | No installation, no administrator rights |
| Arch Linux | `PKGBUILD` | In `packaging/arch`, build with `makepkg -si` |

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

Install whatNext, run it, then link your phone with the QR code or
a pairing code, the same way as WhatsApp Web. Your chats, groups,
status, and calls are there, native on your desktop.


## Usage

Chats, groups, communities, channels, status, and calls live in
the left panel and the conversation beside it. Settings opens
from the rail, and the profile, privacy, notification, theme,
and wallpaper choices are there. Search finds chats and
messages, and the attach menu sends photos, videos, documents,
voice notes, stickers, polls, and locations.

whatNext is an unofficial client. It links as a companion
device, the same way WhatsApp Web does, and it is not affiliated
with WhatsApp or Meta.

## License

whatNext is released under the [MIT License](LICENSE).

Inspired by [ZapZap](https://github.com/rafatosta/zapzap),
powered by
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust).
Technical details are in
[docs/TECHNICAL.md](docs/TECHNICAL.md).
