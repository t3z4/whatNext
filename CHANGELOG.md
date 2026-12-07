# Changelog

All notable changes to whatNext are recorded here. The format
follows Keep a Changelog, and the project uses semantic
versioning.

## [0.5.0] - 2026-12-07

The big parity update: the interface is sliced surface by
surface against native WhatsApp, with shared design tokens
across the app.

### Added

- Centralized design tokens for radii, spacing, and surfaces,
  so every panel draws from the same values
- Calls family in native sliced form: floating call cards,
  call picker, call dialogs, and call links
- Notices wave: banner, crash, and update notices
- Call window audit fixes: floating card, end-of-call card,
  and call join flows

### Fixed

- Continued parity slicing across the shell, chat list,
  conversation, menus, panels, dock, media, and settings
  surfaces, tracked in the slicing audit
- Settings: removed the pinned Log out row and the Remove
  photo button, matching native

## [0.3.0] - 2026-12-06

The first release of whatNext, an unofficial WhatsApp client
for desktop, written in Rust. It links to an existing WhatsApp
account as a companion device and renders no web content:
every screen is drawn by the app itself.

### Added

- Chats, groups, communities, and channels with real-time messaging
- Voice notes with waveform playback, speed control, and seek
- Voice and video calls, group calls, call links, and in-call reactions
- Polls, reactions, replies, forwards, and quick replies
- Media end to end: photos, video, documents, stickers, link previews, locations
- Status updates and business catalogs
- Multiple accounts with per-account proxy support
- Chat lock, app lock, and blocked contacts
- Chat export to Markdown
- Built-in updater with signed checksum verification
- Dark and light themes
- Desktop notifications
- Linux RPM and .deb packages, a Windows per-user installer, and a macOS app bundle
