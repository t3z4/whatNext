# Changelog

All notable changes to whatNext are recorded here. The format
follows Keep a Changelog, and the project uses semantic
versioning.

## [0.4.0] - 2026-12-07

### Fixed

- Link preview settings no longer show a syncing error before pairing
- Media gallery overlay no longer freezes the window on large archives
- Rail and portrait bottom bar icons keep their outline style on hover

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
