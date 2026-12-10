# Changelog

All notable changes to whatNext are recorded here. The format
follows Keep a Changelog, and the project uses semantic
versioning.

## [0.2.0] - 2026-12-10

### Added

- Headless agent test runner: named scenarios and a JSON
  repl drive the backend contract against the deterministic
  fake backend, with counts-only reports and no window
- Dev protocol test actions in debug builds: navigate,
  search, archive, send on demo or fake sessions, and
  assert state fields over a local file channel
- Live test harness safety: real-device pairing is opt-in,
  owner-present, and refuses numbers outside the owner-set
  allowlist, in an isolated account slot
- A fuller README screenshot gallery covering new chat,
  search, group info, the media gallery, the emoji
  picker, privacy, archived chats, and About

### Changed

- The country picker is a keyboard combobox: opening it
  focuses the search field, arrow keys move the
  highlighted match, and Enter picks it
- All-caps section labels carry overline tracking, and
  the search clear disc and password reveal eye answer
  on a wider hit target without moving their layout

- The Custom Theme radius scale slider wears the
  native track and thumb anatomy
- The frame failure surface retries from the shared
  primary button
- In-chat search shows its match count as plain text
  beside the step arrows, and the field width follows
  the count shown instead of a fixed reserve
- In-chat search marks the matched term inside visible
  bubbles and captions while the search strip is open
- Help and About links read as native accent actions
  at the row title size, without the toolkit underline
- The channel, list and about emoji popups answer the
  pointer like the composer emoji grid
- The business hours editor picks each day mode from
  the native menu and edits times in the shared field
- The event form steppers and calendar wear the native
  icon buttons, date row and selected-day disc
- The media gallery item menu wears the native context
  menu rows, with icons and a danger Delete row
- Update checks run in the background with toast results;
  the dialog is reserved for the update offer and restart
- Avatar glyphs are centered on their ink in the disc
- Album cards carry their caption and the last item's time
  and ticks, and media captions paint at the measured
  leading in display order
- Bubble labels (forwarded, edited, not sent, view-once
  receipts, pinned and kept strips) and the scroll to
  bottom button follow the interface language
- Rendering does less repeated work per frame: the chat
  list, message stream, selection, theme and label paths
  reuse shared tables instead of copying them each frame
- Attachment, call, link, error, and media notices now follow
  the app language in English and Indonesian
- Dialogs, menus and the toast share one scrim, hairline
  and pill anatomy that reads in both color schemes
- The location picker stacks its footer hint above the
  actions on narrow windows instead of squeezing them
- The search field keeps one exact height with or without a
  query, and the in-chat search uses the same field as the
  list panels
- Muted text and the light accent step up in contrast,
  reaching WCAG AA (4.5:1) for primary and secondary text
  on every surface, for faint text on the panel and
  incoming bubble, and for the accent on the panel, app
  ground and incoming bubble; faint text
  on the remaining tinted surfaces (3:1 floor) and the
  accent on the chat ground, search, chip and outgoing
  bubble (4:1 floor) remain below AA for small text

### Fixed

- In-chat search: Enter steps to older matches from the
  newest match typing lands on, and the current match
  keeps its message when the conversation changes under
  the same query

- Indonesian copy addresses the user as Anda throughout, with
  Pengaturan for Settings and a distinct log-out label
- English copy uses one spelling for Favorites and the
  ellipsis character in progress messages

## [0.1.0] - 2026-12-09

The first public release of whatNext, an unofficial WhatsApp
client for desktop, written in Rust. whatNext is not
affiliated with WhatsApp or Meta.

### Added

- Chats, groups, communities, and the channels you follow
  and own, with archive, favorites, lists, labels, starred
  and locked chats
- Status: post text, photo and video with a full-screen
  composer, view, reply, and react, with privacy and
  exclusion pickers
- Voice and video calls, voice notes, media, documents,
  stickers, polls, reactions, replies, and forwards
- Location sharing with an OpenStreetMap map pin and place
  search; tiles and search happen only while the picker is
  open, with attribution on the map
- Multiple accounts: add an account without touching the
  one already linked, and switch from the profile menu
- A demo session behind a quiet entry on the link screen:
  sample chats with no pairing, marked as demo
- Complete English and Indonesian interface languages
  (1,314 strings each), using WhatsApp's own Indonesian
  wording, with an App language choice in Advanced
  settings that applies live
- Dark and light themes, chat wallpaper, and an opt-in
  Custom Theme that is off by default, so the default
  appearance matches WhatsApp native
- Profile, privacy, notification, and business
  information settings in their native places, with
  whatNext's own settings (renderer, resolution quality,
  animations, debug, app lock) in Advanced settings
- App lock: a local code gates the window at launch and
  from the account menu. It is a casual-access gate on
  this device, not encryption, and the settings copy
  says so
- Bug center with diagnostic bundles and exact-origin
  error notices
- Packages for Windows, macOS, Debian, Fedora, and
  AppImage, plus an Arch Linux PKGBUILD that builds from
  source

### Fixed

- Update check: one loading indicator per surface, the
  update dialog content stays visible while it opens, and
  a failed update worker reports the failure instead of
  closing the app
- Menus, popups, and dialogs carry a readable edge border
  in light and dark themes
- Modal dialogs receive clicks again; the dim backdrop no
  longer sits over the card
- Channel profile photos load in the channel list, chat
  list, and conversation header
- Statuses that already exist when the session links
  appear in the Status feed
- The Status, Channels, and Communities destination panes
  and the Share status pane carry WhatsApp's own plain
  gray filled glyphs, replacing generated green
  illustrations where WhatsApp has the original; the
  Channels panel gains an empty state in the same anatomy
- Default avatar glyphs fill their disc at native scale,
  and photo avatars center-crop instead of squeezing
- The Communities empty-state glyph paints at its measured
  width instead of overflowing its slot, and the Lists
  intro illustration keeps its native aspect
- The outgoing sticker timestamp pill wears the outgoing
  bubble color
- Reset to native sits in a card row like the other
  settings actions
- Loading waits use the shared timed-wake spinner, so a
  slow fetch no longer repaints the whole window at
  display rate
