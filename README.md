<p align="center">
  <img src="docs/assets/icon-white.png#gh-dark-mode-only" width="120" alt="whatNext">
  <img src="docs/assets/icon.png#gh-light-mode-only" width="120" alt="whatNext">
</p>

<h1 align="center">whatNext</h1>

<p align="center">An unofficial WhatsApp client for desktop, written in Rust.</p>

![Chats](docs/assets/showcase-home.webp)

## Features

- Chats, groups, communities, and the channels you follow
  and own
- Status updates: post, view, reply, and react
- Share a thought with emoji, visibility, and duration
- Voice notes, photos, videos, documents, and stickers
- Location sharing
- Voice and video calls
- Polls, reactions, replies, and forwards
- Disappearing messages, starred messages, archive, and
  labels
- Dark and light themes, with chat wallpaper
- Notifications with per-category settings
- Business information editing: description, address,
  opening hours, categories, and website links
- Profile, privacy, and chat settings

## Install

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

For Debian and Ubuntu, Windows, and macOS, see
[docs/INSTALL.md](docs/INSTALL.md).

Run whatNext, then link your phone with the QR code or a
pairing code, the same way as WhatsApp Web.

Inspired by [ZapZap](https://github.com/rafatosta/zapzap),
powered by
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust).
Technical details are in
[docs/TECHNICAL.md](docs/TECHNICAL.md).
