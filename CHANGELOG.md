# Changelog

All notable changes to whatNext are recorded here. The format
follows Keep a Changelog, and the project uses semantic
versioning.

## [Unreleased]

### Added

- The photo stage and editor are complete: HD toggle on the stage and in the editor (standard quality caps the long side at 1600 px at send, HD sends the original), pen, text and sticker tools with undo and redo over every edit
- Channel admins see each post's view count as the eye counter in the bubble, when the server reports it
- Gallery media and document items have a context menu with Forward, Star, Download, Show in chat and Delete
- Screenshot scenarios for the group settings and invite link dock pages, through a --group-page QA hook
- The event form has a calendar date picker with month navigation
- The event form carries an end date beside the end time, so an event can run past midnight, and its video-call row wears the videocam glyph; a new event opens on the next whole hour instead of a fixed evening time
- Emoji category rail and skin-tone selector in the picker
- Sticker search in the picker, filtering local packs by pack and sticker name
- The video viewer's transport bar gains mute (when the video has sound) and fullscreen, like native
- Chat list search highlights the matching text in chat names and previews

- Hovering a chat row shows the down-arrow menu button at its right end, opening the same row menu as right-click

- The account's reserved username is read back live, so the self row and profile wear the native @username form
- Each chat remembers its scroll position for the session: a chat left mid-history reopens where it was left

### Removed

- The invented chat media settings surface from PR #433 (local upload quality, auto-download toggles and default chat theme tints with unverified anatomy); Settings > Chats is back to the honest record, with those native rows omitted until their verified anatomy and backing land
- Internal process documents (worker-box workflow, merge queue, CI parity audit) from the public repo, and stale claims in the remaining docs are corrected
- The retired merge queue driver, its gate wrapper, and their tests; nothing referenced them after the queue was abolished

### Fixed

- The QR gate tests run against a fresh data home of their own under the data-dir lock, so the logged-out relink test no longer opens a parallel test's archive and flakes when that archive is locked or keyed differently
- Database key tests use their own keyring service instead of the production one
- Windows clippy leg: the Linux and macOS autostart file helpers are now gated to those platforms (plus tests), so they no longer read as dead code on Windows
- macOS test leg: frame tests no longer create a real tray menu off the main thread
- OS keyring reads and writes and voice-note Opus encode and decode run on dedicated large-stack threads instead of the caller's stack, fixing the parallel app-test stack-smashing abort inside the first keyring read and the same exposure on small main-thread stacks
- macOS clippy leg: the tray title update no longer binds its unit value
- A new event opens on the next whole local hour in half-hour and quarter-hour time zones too, instead of at :30 or :45 from rounding on the UTC grid
- Main CI platform legs: date, call-disc, and stranded-file tests no longer assume UTC, a Windows video disc, or forward-slash paths; Linux-only desktop-install and passkey code no longer reddens Windows and macOS clippy; a stored language choice no longer flips the active locale mid-session
- The emoji picker grid flows top-down beside the category rail instead of laying the categories out as columns past the panel edge
- The new-group next button wears the native forward arrow instead of a chevron
- The dialpad keypad stays fixed in place: its backspace key wears the native glyph, lookup states no longer shift the keys, and the step no longer scrolls
- The create-channel description box no longer carries an emoji button; only the name field does, as native
- A list message opens its own bottom selection sheet instead of the generic centered choice dialog
- Label colors now use WhatsApp's own label palette, the label
  editor refuses duplicate names and caps names at 100
  characters, and its color grid follows the native geometry

- Panel empty states for search, Starred and Archived use
  the composed native anatomy
- The join-group preview card shows the group's own photo
  instead of the default group disc
- Calls Recent and Bug Center no longer copy chat history
  or crash reports on every frame, and Recent rows are
  virtualized, fixing the hang on open
- A refused channel directory backs off instead of
  re-asking and re-banner-ing on every Channels show;
  the cached recommendations stand
- Empty states across panels, pickers, profile and
  settings use the composed native anatomy instead of
  bare top-left text
- The Meta AI placeholder avatar uses WhatsApp's own
  glyph on the neutral disc, placeholder initials are
  optically centred, button-like controls carry the
  pointer cursor, and loading buttons and the channel
  Follow pill show the shared spinner
- The Lists intro popup carries the native contact-filters
  illustration, title and row icons, and the create page
  section reads Included like native

### Changed

- Global message search runs on a trigram full-text index over the archive instead of scanning every message, so its cost tracks the number of matches rather than the size of the archive
- The window uses the native platform frame and titlebar, replacing the custom frameless titlebar and hand-drawn window controls
- In-chat search is now the native top strip with a match count and up/down steppers, replacing the dock panel with its results list and calendar
- One poll builder for chat and channel polls instead of
  two duplicate forms
- One shared dialpad body for the new-chat and call-a-number
  surfaces instead of two copies
- New community creation is a full in-panel page like native,
  not a centered dialog
- The photo editor is a full-window stage with a top toolbar,
  not a centered modal card

### Removed

- The switch-account icon and the BETA label from the rail,
  matching native; the profile avatar at the bottom left
  remains the account door
- The carousel card from the demo conversation, replaced by an
  everyday photo a group member sent
- The Labels panel kebab menu, whose only row duplicated the
  New label plus button beside it
- Sticker pack management in the picker (Manage packs, Delete pack, New pack and Add text sticker): the picker is browse-and-send only, like WhatsApp's

- The Starred panel's own search pill; the native Starred
  list is a plain chronological list with no search
- The orphaned app-state resync engine: its Settings surface was
  removed earlier, so the command, the result events, the replay
  tagging and the backend run go with it
- Consumer-less facade re-exports in the live and state modules
- The debug inspector, demo portrait fixtures and profiling
  harness from release builds; they compile into debug and test
  builds only
- Demo-mode disclaimers from the community and status
  creation flows
- The Locked and Labels entry rows above the chat list, matching
  native; only the Archived entry remains, and the favourites
  wording and search hint follow the native strings

- The scroll-activity scrollbar boost; scroll bars keep their
  resting width while scrolling, like native

- Voice recording ends from the composer send button, with no
  separate stop disc in the recording bar

### Removed

- The invented Messages section under chat-list search results;
  search matches chat titles only, like native

- The view-once viewer stands alone, with no navigation into
  the surrounding media

### Added

- Search and contact photos in the contact picker, with the
  number under each name

- The video transport is one control bar inside the frame
  (play/pause, seek, time) instead of a centre disc with
  the seek bar and clock under the frame

### Fixed

- The emoji and sticker picker tabs sit on top of the pane
  as native icon tabs instead of text chips along the bottom

### Fixed

- Gallery documents download on click, and every gallery
  item carries a Download / Show in chat context menu

### Fixed

- The event form steps date and time with picker buttons
  and uses native switches instead of stock checkboxes

### Fixed

- The Channels empty state carries the native Create and
  Explore action circles, and the Calls empty state drops
  its invented disc

## [0.7.0] - 2026-12-08

### Added

- Select messages in the conversation header menu: multi-select mode with bubble checkboxes and bulk copy, star and delete for me
- Privacy exception lists (last seen, profile photo, About, groups) are edited on a dedicated contact picker page instead of an inline checklist under the audience radios
- Group management drills inside the info dock: a group settings page with Everyone / Only admins permission choices, a dedicated invite link page with QR code, and reported messages and member requests on their own pages
- Status privacy gains the Facebook and Instagram cross-post switches, writing the account record's share flags
- The Settings home shows the native sync-paused warning row while a catch-up sync stands interrupted
- Dev-agent tooling: `--surface` opens any screen or dialog by name, `--state-dump` writes a JSON state summary (counts and mode only), `--diagnostic-bundle` exports the one-click debug bundle with that summary inside, and `--dev-protocol` drives the running app over a local file channel (state, navigate, select chat, surfaces, bundle, screenshot); contract in FOR_YOUR_AGENT.md
- Attach menu in native order with coloured disc icons, a camera capture dialog, and an audio file pick; the emoji and sticker picker now uses icon tabs
- Bug center in the sidebar: error notices and the pending crash
  report are collected in one list, with copy and GitHub report
  actions, instead of vanishing with their banner. The center is
  the sole crash surface; dismissing or reporting the crash
  entry records the dismissal so it does not return

### Changed

- The rail carries a BETA label and a swap icon, drops the Channels dot, and always shows Meta AI

### Removed

- The invented two-tier Settings search index under the panel rows; Settings search now filters the panel rows only, matching native
- The local-code app lock (lock screen, Privacy form, Lock now actions, and its shortcut); the lock code still gates the locked-chats folder. Lock the desktop session to gate the window, and check the desktop notification policy for lock-screen visibility: turning previews off hides message text, not ordinary chat or sender names, while locked chats stay generic. Downgrading after this build saves settings requires re-enabling the old app lock in the older build
- The invented error-report rig on the notice banner (Copy error details / Report) and the crash banner with its details modal, matching native; no banner or modal announces a previous crash on the next start, the bug center lists the report instead

### Fixed

- A channel's header menu names its first row Channel info instead of Contact info, and carries no chat-generic rows
- The chat-list kebab menu width is the named shared panel-menu token instead of an unexplained fixed value, and its row list record no longer names the removed App lock row
- The Starred panel drops its one-item kebab (it only repeated the back chevron), rows take the chat list title size, and media rows read as plain text instead of a custom chip pill
- A location card always shows its map banner: the payload snapshot when the sender carried one, a centered pin otherwise, with no tile server contacted
- Settings > Chats drops the Default chat theme row, which only reopened the app theme chooser; it returns with a real per-chat theme picker
- The New chat picker lists saved contacts only, matching native; past chats with unsaved numbers no longer flood it
- A panic in one subsystem no longer takes the app down:
  media decode failures degrade to the failed-fetch state,
  a panicking frame shows a notice and redraws, and three
  panicking frames in a row stop on a fallback surface
  with a manual retry instead of looping
- Crash reports now name the panicking thread and the
  subsystem it belongs to, the panic hook installs once and
  cannot itself abort the process while capturing, and
  older crash reports still load
- Recoverable live-path failures no longer panic: poisoned
  locale, tray, and credential locks recover, an unclaimed
  or misrouted backend command shows an error for that one
  action instead of dropping the session, a lock code that
  cannot get OS randomness fails inline with no code stored,
  and a backend worker that cannot spawn reports in the
  connection status
- The Channels panel gains its search pill, drops the discovery
  block under the followed rows (the search still offers the
  invite lookup for a link or code the directory does not
  carry), and the create page photo disc is a real picker
  whose picture is sent once the channel lands, with one
  create in flight at a time so it cannot land on another
- Community join rows are whole-row entries with a member-count line and no Join pill; See all in the Communities panel opens the community home instead of expanding in place

## [0.6.0] - 2026-12-08

### Added

- Settings in native sliced form, with dead-end pages removed
- Chat bubble anatomy, mentions, message rendering, and quoted-message jump
- Status detection and privacy: status composer, privacy picker, age labels
- Sidebar update flow, failed-message error disc, forward picker, community info dock
- Calls panel, business verification, locked-folder gate

### Fixed

- Composer text icon alignment, favorites empty state, Roboto semibold at weight 600
- Dead code and orphan locale keys removed; evidence moved out of the public repo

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
- Calls open on a full-window stage instead of a draggable card, and the invite and new-call pickers gain search
- The dial is a centered dialog, and creating a call link gains a require-approval switch

### Fixed

- Continued parity slicing across the shell, chat list,
  conversation, menus, panels, dock, media, and settings
  surfaces, tracked in the slicing audit
- Settings: removed the pinned Log out row and the Remove
  photo button, matching native
- The ended-call summary card is gone
- Notices share one banner: info dismisses in 5 seconds, errors in 10, and a failed send offers Retry

## [0.4.6] - 2026-12-07

### Fixed

- The communities header no longer carries an invented group count
- A failed start shows an inline retry prompt, and a logged-out device lands on the plain login page
- The channel info dock gains a Block channel row
- The group header menu carries the native rows, and a group subtitle lists member names
- The composer pill is solid with a paper-plane send button
- Popup menus size to their content instead of the wide default
- The message menu follows the native order, and deleting a message is a stacked native alert
- The photo editor dialog uses the shared dialog shell

## [0.4.5] - 2026-12-07

### Fixed

- A fresh session after logout no longer shows the previous session's chats

## [0.4.4] - 2026-12-07

### Fixed

- Channel posts no longer show as your own outgoing messages

## [0.4.3] - 2026-12-07

### Fixed

- Clicking a sticker opens its pack in a centered dialog with the real grid
- Clear-chat confirmation uses the short native wording
- The new-chat panel's action rows scroll away with the contacts instead of pinning over them
- Menus, pickers and dialogs open on the shared native modal shell
- The filter chip row lines up with its chevron
- The invented chat export is gone
- The login QR screen follows the native linked-devices wording
- The demo chats read like a normal December week
- Settings pages share one section rhythm
- The chat-row menu is the native one: an icon on every row, in the native order
- The encryption notice is the short form
- Panels, type and motion follow the WDS foundation
- The invented cross-chat Media Hub is gone; galleries stay per chat
- A community home opens in the left panel, not the content area
- The status viewer is native: timed segments, native header and footer, viewers in a bottom sheet
- Channel info opens in the right dock
- The media viewer uses the native chrome

## [0.4.2] - 2026-12-07

### Fixed

- Help and About open as sub-pages inside Settings
- Setting an app lock opens the native popup with code entry, reveal, and mismatch checks

## [0.4.1] - 2026-12-07

### Fixed

- Community opens as a dedicated page with the native header row and the group hierarchy readable underneath
- Contact rows stop showing the bogus +0 identity, masked numbers, and raw LIDs
- Channels show names and follower counts again
- Info drawer is wider and the chat scrollbar reaches the panel edge
- Meta AI chat shows "Meta AI" instead of a raw number, replies render, and sends reach the assistant
- Last chat row is no longer cropped at max scroll, encryption footer removed
- List filter dropdown rows carry their WDS icons
- Chat background doodle is the genuine WhatsApp Web tile pattern
- Confirmation dialogs use the native chrome
- Joining a call or group from a link opens the native popup
- Reactions and message info open as native popups with the read receipts
- Switch profiles from the rail avatar instead of digging through Settings
- Toasts are consistent now: one host, one place, and fewer of them
- Add group flow rebuilt on the native anatomy with the 100-character subject cap
- Sending a document opens the preview screen instead of a composer strip tile
- The invented mark-all-read sweep is gone from the chat list menu
- Contact about is fetched per contact on demand instead of in bulk
- Dictionary licenses ship inside the packages, not as loose files on the release page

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
