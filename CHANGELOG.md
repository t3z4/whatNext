# Changelog

All notable changes to whatNext are recorded here. The format
follows Keep a Changelog, and the project uses semantic
versioning.

## [Unreleased]

### Changed

+ README gets a directed redesign: the Christmas icon
  hero in PNG for both schemes, flat shields, the app
  screenshot, an Install table for every platform, and
  What it brings cards with square WhatsApp-style badge
  illustrations beside each feature. Technical details
  stay in docs/TECHNICAL.md

+ Status composer is the WA Web full-screen stage: a
  coloured text stage with emoji, Aa font and palette
  tools, a centred type-a-status field, the audience
  pill and the green send FAB; photo and video post
  from the same stage with a caption pill. The emoji
  picker sheet, the Status privacy sheet with the
  Instagram story toggle, and the exclusion picker
  with selected chips and a confirm FAB open over the
  stage, and the share empty state carries the
  segmented ring with circular creation actions.
  Palette and font choices ride the post itself

+ Channel posts lay out as native lays them out: a wide
  card in a centered column up to 760 pt, filling the
  column for text, media, link, album, reaction and
  forwarded posts alike, instead of a narrow chat bubble
  hugging one side. Group and direct bubbles keep their
  two-sided share
+ Message bubbles get the native thin bottom edge: a
  one-point shadow line under every bubble, album card
  and system pill, in both schemes, instead of a flat
  silhouette melting into the chat ground. Stickers stay
  bare artwork with no shadow
+ Images wear rounded corners everywhere WhatsApp
  rounds them: chat photo, video and GIF tiles, album
  cells, view-once and quoted thumbnails, link-preview,
  document and location banners, gallery cells, catalog
  product tiles, staged-media tiles and strip, the media
  viewer and call stage frames, status photos and the
  profile avatar disc, each cut to its surface's radius
  token per corner. Stickers, transparent illustrations,
  the photo editor canvas and map tiles keep their
  square paint, as native does
+ Call stage, media viewer, document stage and the
  generic settings dialogs get a directed polish pass:
  the call stage rises in on the modal spring with a
  halo seat for the avatar, the status in its own pill,
  shadowed action discs that dip under a press, a soft
  ringing ring on Accept and spring reaction discs; the
  media viewer top bar and caption ride a translucent
  stage band so they stay readable over bright photos,
  with spring icon washes, a shadowed overflow menu and
  a seek knob; the document stage card floats on the
  modal shadow with an accent extension pill, and its
  chrome, strip, caption pill and send disc answer the
  pointer on springs with focus rings; the theme chooser
  and keyboard shortcuts dialogs move onto the one
  centered-dialog shell (tinted backdrop, dialog radius,
  modal shadow, shared action row) and rise with it
+ Date chips and system notices match WhatsApp: 8pt
  rounded-rectangle chips with hairline stroke and soft
  shadow, the encryption notice in WhatsApp's full
  wording with its learn-more link in English and
  Indonesian. The communities empty illustration is a
  full uncropped composition, and default avatar marks
  (channel, group, person, Meta AI) are centred on
  their ink, pixel-symmetric in the disc
+ Empty states carry illustrations, not glyph discs or
  bare labels: surfaces WhatsApp has no empty state for
  (bug center, labels, starred, chat filters, calls
  history, pickers) use generated raster illustrations
  in the WhatsApp language, one anatomy of illustration,
  title, caption and action. Loading has no skeleton
  screens at all, like WhatsApp: a loading surface
  shows the native spinner, media and avatar surfaces
  rest on their plain tile tone, and content appears
  when it is ready
+ Bug center popup is a composed modal: it rises in on
  the modal spring with its dim, the header carries the
  bug glyph and the issue counts, state filters are
  pill chips, Report all is the one primary pill beside
  quiet Copy and Export pills, and each issue is a card
  with a severity chip, one strong message line, and
  Report as its only accent action. The account popup
  groups its session actions under a separator and its
  rows ease their hover wash in
+ README is minimal: icon, title, tagline, one visual,
  WhatsApp Features only, literal Install steps, a short
  credit line, and one link to the technical reference,
  which moved to docs/TECHNICAL.md. whatNext-specific
  capabilities (bug center, Advanced settings, Custom
  Theme, app lock, demo session, multiple accounts,
  loading states, interface languages) are described
  there instead of in Features
+ Menus and pickers share one density and one motion
  language: the attach menu stands on the context menu's
  measured 41 pt pitch with larger coloured discs, the
  chat-row menu morphs in like the message menu, menu
  rows show keyboard focus, the emoji and sticker picker
  tabs wear a spring seat, glyph cells and reaction
  strip answer hover and press, sticker pack headers
  show their count and chevron, empty picker searches
  say so, label rows and the label picker carry tinted
  dot seats with a springing check, the mention chooser
  springs its selection and scrolls past six rows, and
  every search pill gains a clear disc while the in-chat
  search strip fades in with its count on a seat pill
  and clamped arrows disabled
+ Kebab and context menus hug their longest label instead
  of a fixed wide slab, with one shared divider; the
  chat-row menu carries the full native set (Archive,
  Mute submenu, Pin, Mark unread/read, Favorite, Add to
  list submenu, Block, Clear, Delete), each wired to its
  real path
+ Stickers stand bare and transparent with no bubble
  fill, the timestamp in its own pill below the artwork,
  the reaction pill floating over its bottom edge, and
  loading as a rounded soft gray tile with a spinner

+ Location picker is a wide landscape dialog: the
  OpenStreetMap map fills it (tiles darkened on the
  client in the dark scheme, attribution unchanged),
  place search floats over the map with results,
  searching and empty states, a zoom capsule floats at
  the edge, and the footer carries the place name field,
  muted pin coordinates, and Cancel / Send location
  with the primary action rightmost at every width
+ App lock is a rotary PIN dial: digits ring a ticked
  circle around the brand mark, PIN progress is an arc
  that grows past the four-digit minimum, keyboard
  entry, wrong-code shake and attempt count, plus a
  password fallback for alphanumeric codes. Creating
  the code uses the same dial in choose and confirm
  stages, and the locked-chats prompt shares it
+ Dialogs separate properly in the light scheme: the
  modal scrim actually dims and the modal shadow is
  deeper than the float tier
+ Settings back returns to the parent page: Custom
  Theme back lands on Advanced, and every drill page
  pops its own parent before the settings home
+ App language is a dropdown field with a checked
  menu, ready for more languages, switching live
+ Demo banner exit button stays fully inside the
  right edge at every width; the banner body
  ellipsizes instead of pushing it out
+ Advanced choices are segmented tracks with a spring
  seat, detent dots and the current value read out
  beside each group title, replacing the radio stacks;
  the connect demo entry is a quiet pill under the
  footer; settings selected and hover rows, the
  thought bubble and the doodle card use the raised
  rung so they read in the light scheme; theme cards
  lift on hover
+ Custom Theme page now follows the native chat-theme
  layout: theme cards previewing wallpaper and bubbles
  per accent and gradient with a See all disclosure, a
  WhatsApp doodle toggle card wired to the chat doodle,
  and Customize rows for chat bubble and wallpaper.
  Picking a card applies it; Reset returns to native

### Fixed

+ Pressing the rail update button no longer hangs the
  app: the checking dialog's spinner repainted the whole
  window at display rate for the check's whole span (up
  to the 30 s network timeout). Waiting surfaces now
  wake on a timer, and the dialog resolves its install
  kind once instead of stat-ing paths every frame

## [0.9.0] - 2026-12-09

### Added

- App lock in Advanced settings (whatNext's own
  settings, separate from the WhatsApp settings): the
  local lock code gates the whole window at launch and
  from the Lock whatNext action in the account menu,
  with a full-window lock screen, inline failure with
  attempt count, and code-verified disabling. It is a
  casual-access gate on this device, not encryption,
  and the settings copy says so
- Location picker map: the attach menu's Location row now
  opens an OpenStreetMap map with a draggable pin and place
  search instead of latitude/longitude text fields. Map tiles
  and search requests happen only while the picker is open,
  with OpenStreetMap attribution on the map; no Google
  dependency
- Multiple accounts: Add account pairs a fresh session
  without touching the account already linked, and the
  profile menu lists every stored account to switch
  between
- A demo session behind a quiet entry on the link
  screen: sample December chats with no pairing, marked
  as demo, with an exit back to the connection screen

- Complete Indonesian interface language at parity with
  English (1,292 strings each), using WhatsApp's own
  Indonesian wording, plus an App language choice in
  Advanced settings (System default, English, Bahasa
  Indonesia) that applies live
- Arch Linux packaging: a `PKGBUILD` under
  `packaging/arch` builds and installs whatNext with
  makepkg and pacman; Arch is not a release asset yet
- Bug center issue management: every collected error is an
  issue with a stable fingerprint, state (new, seen,
  reported, fixed in a version) and severity, persisted
  across restarts; issues group by subsystem, search and
  filter by state, expand into developer detail (origin,
  cause chain, fingerprint, state controls), and report in
  one tap, singly or as a whole visible set, as
  GitHub-ready markdown or an exported diagnostic bundle
- Advanced settings for whatNext itself, separate from
  the WhatsApp settings: renderer choice (OpenGL or
  Wgpu on Linux and macOS, OpenGL only on Windows,
  applies on restart), render scale, frame rate
  cap, animations on or off, media quality, cache
  size, and debug logging
- Custom Theme inside Advanced settings (whatNext's own
  settings, separate from the WhatsApp settings rows): five accent
  colors, a two-stop hex gradient, a corner radius scale,
  and advanced surface overrides, with a live conversation
  preview and contrast warnings. It is opt-in and off by
  default, so the native colors and corners stay exact
  until the user turns it on, and Reset returns to native
- Design tokens are centralized: color and radius literals
  moved into the token homes, and the radius ladder is a
  runtime token the whole app reads

### Changed

- Motion is spring-based app-wide: menus, dialogs and popups
  morph from their anchor, panel drills and the profile dock
  glide, the rail disc and bottom-bar pill travel between
  icons, and the toast morphs out and resizes between
  notices, all interruptible mid-flight instead of restarting
  a fixed-duration tween. Runs repaint at the display rate
  instead of a 20 fps timer, and the Advanced Animations
  switch now governs every surface, not only panel slides.
  Chat switching and message arrival still cut instantly,
  like native. The design contract is docs/MOTION.md
- Share a thought opens the native About dialog (emoji
  picker, 50-character counter, visibility row, duration
  dropdown, preset thoughts) instead of an inline editor;
  the chosen emoji and duration are sent with the About
- Notifications settings follow the native anatomy:
  Messages, Groups, Status and Calls category rows with
  state sublines drilling into per-category pages, plus
  show-preview, outgoing-message sound and background-sync
  switches and a test-notification button, all wired to
  the real notification paths

- Loading content now shows a lazy-load skeleton everywhere
  (avatars, chat list and panels while syncing, media tiles
  and viewers, profile and business fields, catalog and
  order details, sticker tiles, the restore screen and the
  pairing wait) instead of placeholder glyphs, labels or
  spinners; the default avatar and genuine empty states stay
  for content that is really absent
- The Meta AI flower in the rail is colored like native
  WhatsApp, a pink-purple to blue-purple gradient in both
  the resting and selected states, instead of monochrome
  gray
- README gained a technical reference (architecture,
  workspace layout, platform packages, settings split,
  diagnostics) and credits ZapZap as its inspiration and
  whatsapp-rust as the protocol library; the
  whatsapp-rust integration choices are recorded in
  docs/WHATSAPP-RUST.md
- Error notices are a compact toast that names the failure
  and wraps to its full height instead of clipping
- The bug center is a popup over the current screen instead
  of a list panel replacing the chat list, with the complete
  bug surface inside it
- Error diagnostics name the exact origin (subsystem,
  operation, kind, cause chain) in the bug center and in
  copied or reported error details, and repeated identical
  errors dedupe into one entry with a count and first/last
  seen instead of flooding the list

### Removed

- Find Channels and the recommended channel directory are
  gone: the Channels tab lists only the channels the
  account follows and the channels it owns or admins, and
  the directory load (and its failure banner) no longer
  runs at all

### Fixed

- The attach menu closes on an outside click, a muted
  chat's row menu offers Unmute instead of mute durations,
  and the connect screen's Get started and Terms links
  open their destinations
- Adding an account while one is linked no longer shows
  the linked state on the QR screen; it starts a fresh
  pairing with its own QR code and phone-number flow
- The link screen follows the app theme (light and dark)
  and fits narrow windows

- Small screens stay usable: the unknown-business safety
  card stacks its text over the Block and Continue pills
  instead of wrapping word per line, the conversation
  header reserves its real action row so long names never
  paint through the call buttons, settings labels keep the
  width their control does not use, popups fit narrow
  windows, and the small layout modes scale type with the
  UI

- Business information editing now saves in place like
  WhatsApp: the second website box stays open, the
  opening-hours editor fits the panel column, categories
  edit as selectable chips, and no timezone, hours-note,
  or commit/cancel controls are painted
- Opening Calls no longer hangs on accounts with a long
  call log: caller photos resolve only for the painted
  row window instead of decoding every caller's picture
  up front, which thrashed the avatar texture cache into
  a per-frame decode storm
- Phantom history conversations no longer pollute the chat
  list
- Opening Recent in Calls no longer hangs on accounts with
  a long call log (see the call photo fix above)
- Meta AI sends no longer vanish silently when the bot
  directory fetch fails or is still in flight: the send
  refreshes the directory first and fails honestly if the
  server offers no assistant, instead of going out to the
  legacy address that is acked and never delivered

## [0.8.0] - 2026-12-09

### Added

- Message and chat multi-select with bulk actions: Select
  messages in the conversation header menu (bubble checkboxes,
  bulk copy, star and delete for me) and Select chats in the
  chat list (bulk archive, mute, mark as read and delete)
- Drag and drop files into the open chat to attach them
- The photo stage and editor are complete: HD toggle on the
  stage and in the editor (standard quality caps the long
  side at 1600 px at send, HD sends the original), pen, text
  and sticker tools with undo and redo over every edit, on a
  full-window stage with a top toolbar
- The native poll builder, one builder for chat and channel
  polls: auto-growing options, drag reorder, a real switch,
  the option counter and the round send disc
- App lock is a switch in Privacy with modal code prompts
- Status privacy gains the Facebook and Instagram cross-post
  switches, writing the account record's share flags
- Privacy exception lists (last seen, profile photo, About,
  groups) are edited on a dedicated contact picker page
  instead of an inline checklist under the audience radios
- Group management drills inside the info dock: a group
  settings page with Everyone / Only admins permission
  choices, a dedicated invite link page with QR code, and
  reported messages and member requests on their own pages
- The event form has a calendar date picker with month
  navigation, an end date beside the end time so an event
  can run past midnight, and a video-call row with the
  videocam glyph; a new event opens on the next whole local
  hour instead of a fixed evening time
- Channel admins see each post's view count as the eye
  counter in the bubble, when the server reports it, and it
  survives restarts through the archive
- Gallery media and document items have a context menu with
  Forward, Star, Download, Show in chat and Delete, and
  documents download on click
- Emoji category rail and skin-tone selector in the picker,
  and sticker search filtering local packs by pack and
  sticker name
- The video viewer's transport bar gains mute (when the
  video has sound) and fullscreen, like native; the video
  transport is one control bar inside the frame (play/pause,
  seek, time) instead of a centre disc
- Chat list search highlights the matching text in chat
  names and previews, and hovering a chat row shows the
  down-arrow menu button at its right end, opening the same
  row menu as right-click
- The account's reserved username is read back live, so the
  self row and profile wear the native @username form
- Each chat remembers its scroll position for the session: a
  chat left mid-history reopens where it was left
- Search and contact photos in the contact picker, with the
  number under each name
- Dev-agent tooling in debug and test builds: `--surface`
  opens any screen or dialog by name, `--state-dump` writes
  a JSON state summary (counts and mode only),
  `--diagnostic-bundle` exports the one-click debug bundle
  with that summary inside, and `--dev-protocol` drives the
  running app over a local file channel (state, navigate,
  select chat, surfaces, bundle, screenshot); contract in
  FOR_YOUR_AGENT.md. In release builds these flags are inert
  and `--debug` writes structured logs alone
- The Settings home shows the native sync-paused warning row
  while a catch-up sync stands interrupted
- A debug performance overlay and an in-app log viewer with
  level and text filters, behind debug mode in debug and
  test builds

### Changed

- Global message search runs on a trigram full-text index
  over the archive (schema v19) instead of scanning every
  message, so its cost tracks the number of matches rather
  than the size of the archive
- A panic in one subsystem no longer takes the app down:
  media decode failures degrade to the failed-fetch state, a
  panicking frame shows a notice and redraws, three
  panicking frames in a row stop on a fallback surface with
  a manual retry, and crashed subsystems restart under a
  bounded budget instead of looping
- The window uses the native platform frame and titlebar,
  replacing the custom frameless titlebar and hand-drawn
  window controls
- In-chat search is now the native top strip with a match
  count and up/down steppers, replacing the dock panel with
  its results list and calendar
- Empty states across panels, pickers, profile and settings
  use the composed native anatomy instead of bare top-left
  text, including search, Starred, Archived, Channels and
  Calls
- The label editor drills into the Labels panel as its own
  page over WhatsApp's own label palette, refuses duplicate
  names, caps names at 100 characters, and its color grid
  follows the native geometry; the label picker hangs from
  the Labels menu row through the shared menu shell
- One shared dialpad body for the new-chat and call-a-number
  surfaces instead of two copies
- New community creation is a full in-panel page like
  native, not a centered dialog

### Removed

- Sticker pack management in the picker (Manage packs,
  Delete pack, New pack and Add text sticker): the picker is
  browse-and-send only, like WhatsApp's
- The invented two-tier Settings search index under the
  panel rows; Settings search now filters the panel rows
  only, matching native
- Poll quiz mode from the poll builder
- The invented chat media settings surface from PR #433
  (local upload quality, auto-download toggles and default
  chat theme tints with unverified anatomy), reverted in
  PR #442; Settings > Chats is back to the honest record,
  with those native rows omitted until their verified
  anatomy and backing land
- Internal process documents (worker-box workflow, merge
  queue, CI parity audit) from the public repo, the retired
  merge queue driver with its gate wrapper and tests, and
  stale claims in the remaining docs are corrected
- The switch-account icon and the BETA label from the rail,
  matching native; the profile avatar at the bottom left
  remains the account door
- The carousel card from the demo conversation, replaced by
  an everyday photo a group member sent
- The Labels panel kebab menu, whose only row duplicated the
  New label plus button beside it
- The Starred panel's own search pill; the native Starred
  list is a plain chronological list with no search
- The orphaned app-state resync engine: its Settings surface
  was removed earlier, so the command, the result events,
  the replay tagging and the backend run go with it
- Consumer-less facade re-exports in the live and state
  modules
- The debug inspector, demo portrait fixtures and profiling
  harness from release builds; they compile into debug and
  test builds only
- Demo-mode disclaimers from the community and status
  creation flows
- The Locked and Labels entry rows above the chat list,
  matching native; only the Archived entry remains, and the
  favourites wording and search hint follow the native
  strings
- The scroll-activity scrollbar boost; scroll bars keep
  their resting width while scrolling, like native
- Voice recording ends from the composer send button, with
  no separate stop disc in the recording bar
- The invented Messages section under chat-list search
  results; search matches chat titles only, like native
- View-once navigation into the surrounding media; the
  view-once viewer stands alone

### Fixed

- A channel's header menu names its first row Channel info
  instead of Contact info, and carries no chat-generic rows
- The Starred panel drops its one-item kebab (it only
  repeated the back chevron), rows take the chat list title
  size, and media rows read as plain text instead of a custom
  chip pill
- A location card always shows its map banner: the payload
  snapshot when the sender carried one, a centered pin
  otherwise, with no tile server contacted
- Settings > Chats drops the Default chat theme row, which
  only reopened the app theme chooser; it returns with a real
  per-chat theme picker
- Crash reports now name the panicking thread and the
  subsystem it belongs to, the panic hook installs once and
  cannot itself abort the process while capturing, and older
  crash reports still load
- Recoverable live-path failures no longer panic: poisoned
  locale, tray, and credential locks recover, an unclaimed or
  misrouted backend command shows an error for that one
  action instead of dropping the session, a lock code that
  cannot get OS randomness fails inline with no code stored,
  and a backend worker that cannot spawn reports in the
  connection status

- The emoji and sticker picker tabs sit on top of the pane
  as native icon tabs instead of text chips along the
  bottom, and the emoji grid flows top-down beside the
  category rail instead of laying the categories out as
  columns past the panel edge
- The new-group next button wears the native forward arrow
  instead of a chevron
- The dialpad keypad stays fixed in place: its backspace
  key wears the native glyph, lookup states no longer shift
  the keys, and the step no longer scrolls
- The create-channel description box no longer carries an
  emoji button; only the name field does, as native
- A list message opens its own bottom selection sheet
  instead of the generic centered choice dialog
- The join-group preview card shows the group's own photo
  instead of the default group disc
- Calls Recent and Bug Center no longer copy chat history
  or crash reports on every frame, and Recent rows are
  virtualized, fixing the hang on open
- A refused channel directory backs off instead of
  re-asking and re-banner-ing on every Channels show; the
  cached recommendations stand
- The Meta AI placeholder avatar uses WhatsApp's own glyph
  on the neutral disc, placeholder initials are optically
  centred, button-like controls carry the pointer cursor,
  and loading buttons and the channel Follow pill show the
  shared spinner
- The Lists intro popup carries the native contact-filters
  illustration, title and row icons, and the create page
  section reads Included like native
- Main CI platform legs: date, call-disc, and stranded-file
  tests no longer assume UTC, a Windows video disc, or
  forward-slash paths; Linux-only desktop-install and
  passkey code and the Linux/macOS autostart file helpers no
  longer redden Windows and macOS clippy; frame tests no
  longer create a real tray menu off the main thread on
  macOS; a stored language choice no longer flips the active
  locale mid-session
- OS keyring reads and writes and voice-note Opus encode
  and decode run on dedicated large-stack threads instead of
  the caller's stack, fixing the parallel app-test
  stack-smashing abort inside the first keyring read and the
  same exposure on small main-thread stacks
- The QR gate tests run against a fresh data home of their
  own under the data-dir lock, so the logged-out relink test
  no longer opens a parallel test's archive and flakes when
  that archive is locked or keyed differently
- Database key tests use their own keyring service instead
  of the production one

## [0.7.0] - 2026-12-08

### Added

- Attach menu in native order with coloured disc icons, a camera capture dialog, and an audio file pick; the emoji and sticker picker now uses icon tabs
- Bug center in the sidebar: error notices and the pending crash
  report are collected in one list, with copy and GitHub report
  actions, instead of vanishing with their banner. The center is
  the sole crash surface; dismissing or reporting the crash
  entry records the dismissal so it does not return

### Changed

- The rail carries a BETA label and a swap icon, drops the Channels dot, and always shows Meta AI

### Removed

- The local-code app lock (lock screen, Privacy form, Lock now actions, and its shortcut); the lock code still gates the locked-chats folder. Lock the desktop session to gate the window, and check the desktop notification policy for lock-screen visibility: turning previews off hides message text, not ordinary chat or sender names, while locked chats stay generic. Downgrading after this build saves settings requires re-enabling the old app lock in the older build
- The invented error-report rig on the notice banner (Copy error details / Report) and the crash banner with its details modal, matching native; no banner or modal announces a previous crash on the next start, the bug center lists the report instead

### Fixed

- The New chat picker lists saved contacts only, matching native; past chats with unsaved numbers no longer flood it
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

- Continued parity work across the shell, chat list,
  conversation, menus, panels, dock, media, and settings
  surfaces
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
