# Changelog

All notable changes to whatNext are recorded here. The format
follows Keep a Changelog, and the project uses semantic
versioning.

## [Unreleased]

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
