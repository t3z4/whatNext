# GPUI parity ledger

Method: batches of 10 to 20 commits queue on branch `gpui`, pause,
merge the batch into `gpui`, then continue. No stop until every
surface below is rewritten, verified, and screenshot matched.
Main and staging are never touched. PR #624 stays draft.

## Verdict table

Verdicts at batch 29, refreshed by the batch 30 ratchet lane
and the batch 31 picker audit lane.
"Coded" means the deep module paints the surface and the
worker-box gate (fmt, clippy, unit tests, headless capture)
covers it; it is not a 1:1 verdict. No surface below stands
1:1 proven: that still needs the native screenshot pair at
the same framing and a real GPU window, and every live wire
path still needs a linked account. The batch log below is
the evidence; this table only summarises it honestly.

| Surface | Verdict |
| --- | --- |
| Shell rail 64, chat list 440, drawer push, mobile 9:16 | Coded, headless-proven; GPU paint UNVERIFIED |
| Chat list search, filters, archive, row menu, kebab, new chat | Coded, headless-proven; live rows UNVERIFIED |
| Conversation bubbles text media voice poll event system | Coded, headless-proven; album grouping and link preview cards coded, live rows UNVERIFIED |
| Composer multiline IME emoji mentions formatting recording | Coded; device IME and microphone UNVERIFIED |
| Attach menu, emoji sticker gif picker, doc preview, location | Coded, headless-proven; picker sheets localized EN and ID, live picker wire UNVERIFIED |
| Contact group channel community info dock and subpages | Coded, headless-proven; live data UNVERIFIED |
| Status list, viewer, text status, status composer sheets | Coded; live status wire UNVERIFIED |
| Channels followed owned, directory, channel admin | Coded; directory and channel report have no backend contract, both paint honest unavailable states |
| Communities list, create, join, community view | Coded; live community wire UNVERIFIED |
| Calls list, dialpad, favorites, link join send, call overlay | Coded; live call media UNVERIFIED |
| Settings profile privacy chats notifications appearance help | Coded, headless-proven; every persisted advanced row has a GPUI lever (batch 30), keep chats archived applies on incoming (batch 31) |
| Custom theme, app lock rotary PIN, advanced, shortcuts, about | Coded, headless-proven |
| Search in chat, global search, starred, labels, blocked | Coded; archive reads bind behind the archive feature, session-only scope labelled without it |
| Media gallery viewer, profile gallery, business catalog hours | Coded; business payments and order placement or update have no contract command and state so up front |
| Connect QR passkey account menu, crash, bug center, update | Coded end to end; live pairing UNVERIFIED, no QR scan yet |
| Tray, notifications, deep link, autostart, desktop install | Coded; Windows and macOS runtime UNVERIFIED |
| Menu, context menu, popover, dialog, combobox, slider | Coded, headless-proven; menu containers stamp their role, slider drags |
| Toast, tooltip, switch, checkbox, radio, text field | Coded, headless-proven |
| Virtual list variable height, scroll anchor, overscan | Conversation and chat list, secondary lists past forty rows; 10,000 row bench in the log, GPU scroll UNVERIFIED |

## Proof per surface

- Screenshot pair same framing, light and dark
- Keyboard focus order, accessibility role label state
- Frame time, memory, startup, idle CPU, scroll benchmark
- Unit tests for state transitions, no fake data as final

## Progress log

- Batch 1 (13 commits): theme, primitives, composer state, virtual
  list, demo model, secondary surfaces. Gate: 78 tests, clippy clean,
  release build 35 MB, virtual window query 57.8 ns.
- Batch 2 (9 commits): chat list, conversation, composer view,
  info drawer, platform state machines. Gate: 121 tests, clippy clean.
- Batch 3 (8 commits): shell entity, deep settings, media and
  pickers, connect and recovery, icon facade. Gate: 160 tests.
- Batch 4: backend port, i18n EN/ID, accessibility, parity harness,
  business surfaces, shell runs from main.
- Still open: screenshot parity pairs, frame time on a real GPU
  window, removing dead-code allowance.
- Batch 5 (11 commits): shell deep wiring, icons/a11y/i18n in lists,
  surfaces unified on theme, search, calls. Gate: 264 tests.
- Batch 6 (11 commits): status, channels, communities, new chat
  deep surfaces, shell routes them with text fields. Gate: 345
  tests, clippy clean after one question-mark fix.
- Screenshot attempt: release binary under Xvfb on the worker box
  paints black (no GPU paint headless). Root cause, read in the
  pinned registry sources (gpui-ce 0.2.2, gpui_ce_platform
  0.1.0, gpui_ce_linux 0.1.0, gpui_ce_wgpu 0.1.0):
  `gpui_platform::current_headless_renderer()` returns a Metal
  renderer on macOS and `None` elsewhere, gpui_ce_wgpu has no
  offscreen renderer or readback, and the Linux headless
  platform window draws nothing. No stock Linux headless
  renderer exists in the pinned stack.
- Batch 7: crate moved from experiments/gpui-spike to
  crates/gpui as workspace member `gpui-app` (not a default member,
  binary `whatNext-gpui`, workspace version and metadata). The crate
  restates the safety lints instead of inheriting the workspace
  table until its giant render functions ratchet under the clippy
  thresholds; that ratchet is tracked here as open work.
- Batch 7 shell parity audit (7 fix commits on
  `fix/gpui-shell-parity-gaps`): two-pane list panel capped at
  the fixed native 440 pt (the platform share rule still grows
  past it; the shell no longer paints that growth, and drawer
  placement measures the painted zone); rail trimmed to the
  native five destinations plus settings and profile (media,
  business and search stay reachable from the kebab and
  shortcuts), invented rail and kebab theme toggles removed
  (appearance lives in settings), portrait bottom tab says
  Updates; focus stops scoped to the painted layout (portrait
  bottom bar, connect whole-window, no conversation stops
  without an open chat, full-screen drawer replaces the
  pages) with focus rings on the bottom bar and profile;
  menu, dialog, combobox, slider and toast primitives stamp
  accessibility role, label and state, and the dialog card
  yields on narrow windows instead of overflowing; chat list
  avatar fallback paints from theme tokens, no raw palette;
  conversation stream margin follows the pane width clamp and
  the invented header presence dot is gone; mention popup
  caps at the chat list width and composer toggles carry
  toggle state only where they toggle. Still open after this
  audit: screenshot parity pairs, WDS SVG icons in place of
  glyphs, profile photos or the native default avatar
  silhouette in place of initials, the bubble tail painting,
  menu container role (the render helper return type keeps it
  unstamped) and the slider node (its render signature
  carries no id or label for the caller to stamp), toast fill and light search rung UNVERIFIED
  against native captures, and the platform share rule itself
  (another lane owns `platform.rs`).

- Batch 7 headless shots (branch feat/gpui-headless-shots):
  `src/shots.rs` implements the public
  `PlatformHeadlessRenderer` and `PlatformAtlas` seam on the
  CPU and captures through `HeadlessAppContext` (feature
  `headless-shots`, gpui `test-support`) with the real
  `CosmicTextSystem` the Linux platform uses. The scene and
  glyph tile bytes are the same ones the GPU renderer would
  consume; shadow blur is an SDF falloff, gradient
  backgrounds, backdrop filters and paint surfaces are
  counted and skipped (all zero in the run below), dashed
  borders paint solid and wavy underlines paint straight.
  This proves layout, token colors, text and icon placement
  on the worker box; GPU compositing still needs a real GPU
  window. The test window scale factor is fixed at 2.0, so
  PNG pixels are twice the logical size per axis. The shell
  exposes only its default dark scheme publicly, so shell
  shots are dark desktop and mobile and the light/dark pairs
  compose the chat list, conversation, settings and status
  module renders. Run:
  `WHATNEXT_SHOTS_DIR=evidence/gpui cargo test -p gpui-app
  --features headless-shots capture_core_surface_shots --
  --ignored --nocapture`. PNGs are not committed; the
  measurements below are the record. Measured on the
  aarch64 worker box (no GPU device), 10 Dec 2026, gate
  349 tests, clippy clean with and without the feature,
  fmt clean. Two consecutive runs produced byte-identical
  PNGs (sha256 prefixes below). Pixel statistics verified
  independently with PIL: every shot has zero pure-black
  pixels and zero translucent pixels.

  | shot | logical | png px | bytes | quads | glyphs | colors | mean rgb | sha256 |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | shell-dark-desktop | 1440x900 | 2880x1800 | 415439 | 71 | 708 | 2635 | 28.6,30.8,30.2 | 655caa8489c052d3 |
  | shell-dark-mobile | 405x720 | 810x1440 | 196525 | 33 | 385 | 1786 | 34.0,35.5,35.9 | 43428fd9e4179751 |
  | chat-list-light-desktop | 440x900 | 880x1800 | 193633 | 28 | 347 | 1976 | 245.0,245.4,245.7 | 79ece159ef33677f |
  | chat-list-dark-desktop | 440x900 | 880x1800 | 190637 | 28 | 347 | 1514 | 31.2,32.4,32.4 | 273f094559b29362 |
  | conversation-light-desktop | 1000x900 | 2000x1800 | 201229 | 29 | 332 | 1935 | 244.1,241.7,236.4 | 127c61c6130408f1 |
  | conversation-dark-desktop | 1000x900 | 2000x1800 | 195506 | 29 | 332 | 1465 | 26.2,28.2,27.7 | 24f6ec200fa2c9b4 |
  | settings-light-desktop | 440x900 | 880x1800 | 214503 | 5 | 434 | 459 | 249.4,249.5,249.7 | 1f9805eaf2059b2b |
  | settings-dark-desktop | 440x900 | 880x1800 | 214901 | 5 | 434 | 326 | 27.7,28.7,28.7 | 622fee7e65e70574 |
  | status-light-desktop | 440x900 | 880x1800 | 85725 | 6 | 102 | 359 | 253.4,253.4,253.5 | 1277b86f4d7463b4 |
  | status-dark-desktop | 440x900 | 880x1800 | 86417 | 6 | 102 | 363 | 23.6,24.6,24.6 | 366c7bcd1281f9fd |

  Still open after this lane: shell light shot (the public
  scheme setter landed in batch 8, so the shots lane can
  take it), per-surface shots for the remaining registry
  surfaces through the same driver, and GPU-window proof
  for compositing and frame time.
- Batch 7 live backend lane: `live::LiveBackend` implements the
  port over the real backend contract. It drains wire events
  into a snapshot cache (chats, messages, statuses, channels,
  communities, calls, profile, privacy), interns JIDs and
  protocol ids to the port's numeric ids, and translates port
  mutations into wire commands (chat actions, mark read/unread,
  send with a minted id, delete for me, status receipt, channel
  mute/read, subgroup mark read, profile and privacy updates).
  Dependencies: core and backend with default features off, so
  whatsapp-rust stays out of the default build. The store is
  behind the opt-in `archive` feature because the store crate
  depends on backend with default features, which would pull
  the whole protocol stack into every surface gate; with the
  feature on, archive search binds to a real `store::Store`,
  without it search covers only this session's cached messages.
  Proven against `FakeBackend` end to end (connect, roster,
  statuses, channel and community lists, send receipt) plus
  manual-channel unit tests for the exact command translation.
  Gate on the worker box: fmt clean, clippy clean, 356 tests
  (345 before this lane, 11 new), and the archive-feature store
  search test against an in-memory store.
  Still not live, by contract gap rather than omission: media
  references and thumbnails, poll/event/button payloads beyond
  a text label, channel and broadcast chat kinds (the model
  has only direct and group), the sending delivery rung, own
  status, live call phases (call history records and missed
  signals only), pairing QR/passkey surfaces, and shell wiring
  (landed in batch 8 below). Settings fields that are local
  app preference (theme, notifications, enter to send, keep
  archived, notification preview) have no wire command and stay
  in the adapter cache for the shell to persist.

- Batch 7 merged into `gpui` (10 Dec 2026): workspace crate move,
  shell parity audit fixes, headless CPU shots, and the live
  backend adapter landed as three lane branches merged in order.
  Combined gate on the coordinator box at the merge head: fmt
  clean, 367 tests passed, clippy clean with and without
  `headless-shots`, and the 10-shot capture re-ran painted with
  zero black and zero translucent pixels. Next batch: shell swap
  to the live adapter with a public scheme setter for light shell
  shots, shot coverage for every remaining surface with an
  independent 1:1 critic pass over the PNGs, WDS SVG icons in
  place of glyphs, and the giant-function ratchet.
- Batch 8 shell live swap (branch feat/gpui-shell-live-swap):
  the shell renders from a boxed `BackendPort` instead of the
  concrete demo backend. `Shell::new` stays the demo shell
  for tests, shots and the default launch; `Shell::live`
  takes the live adapter and `Shell::with_backend` any port.
  Rendering reads one owned snapshot (`BackendPort::snapshot`,
  exact demo model for the demo backend, cache assembly on
  the wall clock for live) rebuilt whenever drained events
  say the backend moved; a live shell also polls every
  200 ms so incoming rows land while the window idles.
  Opening a chat marks it read through the port, and an
  incoming message to the open chat does the same. A live
  shell starts on the connect screen with no chat open and
  leaves it when the backend reports linked, fetching the
  channel and community lists at that point; the connect
  screen carries no QR payload yet in either mode. The
  public `Shell::set_scheme` setter unblocks the light
  shell shot. The binary grows an explicit `--live` flag
  (or `WHATNEXT_GPUI_LIVE=1`): with the new `whatsapp`
  feature the real session spawns on a separate `gpui`
  account slot, without it `FakeBackend` runs through the
  same adapter and the log says it is a fake. Default stays
  demo until the pairing surface is ready. Gate on the
  worker box: fmt clean, 370 tests (367 before, 3 new),
  clippy clean with and without `headless-shots`, 370 tests
  with `headless-shots` (1 ignored capture), and
  `cargo check --features whatsapp` clean.
  Port vocabulary still missing, by gap rather than
  omission: pairing QR and passkey events, star and
  reaction writes, drafts, chat filter and search state,
  own statuses, media pixels, and the keyring database key
  for the real session (the live slot therefore stays
  separate from the shipping session store). Shell-local
  state (filter, search, drafts, star and reaction toggles)
  is stamped onto each snapshot and never written back as
  backend data.
- Batch 8 icon lane (branch `fix/gpui-wds-icons`): all 116
  icons now paint as vector paths on the shared 24 by 24
  grid through a GPUI canvas and `PathBuilder`, with no
  glyph fallback, no asset source and no font registration.
  The ten WDS glyphs read their path outlines, per-path fill
  rules and the one stroked outline from the verbatim SVG
  files in `packaging/wds/` embedded in the binary (five
  ship a distinct filled file, five ship one file for both
  states). The other 106 are Material Symbols Rounded
  outlines in `src/icons_data.rs`, extracted mechanically
  from the bundled official subset fonts (FILL 0 resting,
  FILL 1 selected; 73 of 106 outlines differ between the
  states, the rest are identical by upstream design). No
  icon is unmapped and none is hand drawn. This replaces
  the two broken routes: WDS through a repo-relative
  `external_path` a shipped binary cannot read, and Material
  glyph text that fell back to tofu because the subset
  fonts carry no family name and `register_fonts` was never
  called. Headless shots on the worker box, before to
  after: shell desktop paths 0 to 18 and glyphs 696 to 678,
  chat list paths 0 to 10 and glyphs 344 to 335,
  conversation paths 0 to 8 and glyphs 331 to 322, status
  paths 0 to 5 and glyphs 102 to 98, zero black and zero
  translucent pixels throughout; a rail and chat list crop
  was inspected and the search, archive, pin, new chat and
  overflow marks paint in the correct orientation. Still
  open: the Meta AI flower paints in a single tint instead
  of the native gradient (`META_AI_RAMP` carries the stops
  for that port), and surfaces that still draw Unicode text
  glyph placeholders instead of the `Icon` facade (the
  settings shot is byte-identical, paths 0) belong to their
  surface lanes to migrate.
- Batch 8 surface shots and critic pass (branch
  `feat/gpui-surface-shots`): the `src/shots.rs` driver now
  captures every surface, 46 shots: shell dark desktop and
  mobile plus 22 module surfaces in light and dark (chat
  list, conversation, settings root and the account,
  privacy, chats and notifications sub-pages, status,
  channels, communities, calls, new chat, search with a
  standing query, media gallery and viewer, business,
  connect, info drawer root and media sub-page, the
  drawer-push desktop composition at 1440 pt, and the
  composer with its emoji picker and attach menu over the
  conversation). Panels paint at the fixed native 440 pt,
  the drawer at 408 pt, wide surfaces at 1000 pt, all
  900 pt tall, composed from public module renders over
  the deterministic demo model with the same data mapping
  the shell applies. PNGs are not committed; the table
  below is the record. Measured on the aarch64 worker box
  (no GPU device), 10 Dec 2026. Gate: fmt clean, 367 tests,
  clippy clean with and without `headless-shots`. Every
  shot painted: glyphs above zero, skipped backgrounds and
  missing tiles zero, translucent fraction zero, pure
  black fraction at most 0.0001. Two runs of the full set
  differ only in a few hundred bytes on the shell, media
  viewer and composer shots (shadow raster noise); scene
  counts and pixel means match.
  One capture blocker found and recorded, not fixed here
  because the file belongs to another lane: the new chat
  panel panics in debug builds. Its section header element
  id folds the label bytes with `acc * 31 + b` in
  `new_chat.rs`, which overflows `usize` for any label
  longer than about 13 characters (the contacts section
  header is one), so rendering new chat with contacts
  aborts a debug build; release builds wrap silently. The
  capture run therefore uses
  `RUSTFLAGS="-C overflow-checks=off"` for the shot test
  only; the regular gate stays a plain debug build. Fix
  belongs to the new chat lane (wrapping arithmetic or a
  hashed id).
  Run: `RUSTFLAGS="-C overflow-checks=off"
  WHATNEXT_SHOTS_DIR=evidence/gpui cargo test -p gpui-app
  --features headless-shots capture_core_surface_shots --
  --ignored --nocapture`.

  | shot | logical | png px | bytes | quads | glyphs | colors | mean rgb | sha256 |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | shell-dark-desktop | 1440x900 | 2880x1800 | 402315 | 69 | 696 | 1870 | 28.1,30.5,29.8 | aebaa97b782afe6d |
  | shell-dark-mobile | 405x720 | 810x1440 | 193644 | 33 | 382 | 1130 | 31.1,33.8,33.4 | 39253331451832fc |
  | chat-list-light-desktop | 440x900 | 880x1800 | 184377 | 28 | 344 | 1396 | 247.4,248.4,248.4 | 3555c337126e657c |
  | chat-list-dark-desktop | 440x900 | 880x1800 | 183493 | 28 | 344 | 801 | 29.0,30.9,30.4 | a68378cd20bb97bb |
  | conversation-light-desktop | 1000x900 | 2000x1800 | 196959 | 27 | 331 | 1857 | 243.9,241.6,236.3 | 60bac1fe9915c766 |
  | conversation-dark-desktop | 1000x900 | 2000x1800 | 191734 | 27 | 331 | 1419 | 26.5,28.5,28.0 | 61a4b8732a906363 |
  | settings-light-desktop | 440x900 | 880x1800 | 211788 | 5 | 432 | 450 | 249.0,249.1,249.2 | 18ca5418c3b0bcc9 |
  | settings-dark-desktop | 440x900 | 880x1800 | 212446 | 5 | 432 | 328 | 28.1,29.1,29.1 | 425b4866b0e60024 |
  | settings-account-light-desktop | 440x900 | 880x1800 | 171467 | 6 | 336 | 655 | 250.4,250.1,250.2 | 252bccfa50c2ae60 |
  | settings-account-dark-desktop | 440x900 | 880x1800 | 172368 | 6 | 336 | 560 | 26.8,27.6,27.6 | 2cb7c89c5e074e75 |
  | settings-privacy-light-desktop | 440x900 | 880x1800 | 211084 | 3 | 423 | 283 | 249.6,249.6,249.6 | 1d884f5d066b889f |
  | settings-privacy-dark-desktop | 440x900 | 880x1800 | 211432 | 3 | 423 | 325 | 27.1,28.0,28.0 | 0c24d5cdda796c95 |
  | settings-chats-light-desktop | 440x900 | 880x1800 | 204923 | 12 | 408 | 308 | 248.4,249.0,248.7 | e4c401f0c447e63d |
  | settings-chats-dark-desktop | 440x900 | 880x1800 | 204183 | 12 | 408 | 350 | 27.0,28.8,28.3 | 3f75ae377228b0f2 |
  | settings-notifications-light-desktop | 440x900 | 880x1800 | 253439 | 18 | 515 | 328 | 247.1,247.8,247.4 | cebeeb9ad0c0a627 |
  | settings-notifications-dark-desktop | 440x900 | 880x1800 | 251945 | 18 | 515 | 351 | 28.1,30.1,29.5 | 6ba494c7cf2b78b5 |
  | status-light-desktop | 440x900 | 880x1800 | 121109 | 12 | 154 | 700 | 251.8,252.1,252.1 | 53c95c69027535ff |
  | status-dark-desktop | 440x900 | 880x1800 | 120064 | 12 | 154 | 558 | 24.7,26.0,25.8 | 42eb9713b1286f9d |
  | channels-light-desktop | 440x900 | 880x1800 | 115268 | 16 | 184 | 965 | 251.5,251.9,251.9 | ea62ab30e91524f5 |
  | channels-dark-desktop | 440x900 | 880x1800 | 113587 | 16 | 184 | 651 | 25.2,26.5,26.3 | 250b96520c44567b |
  | communities-light-desktop | 440x900 | 880x1800 | 100970 | 11 | 149 | 585 | 250.8,251.5,251.2 | cb8f6c627070df77 |
  | communities-dark-desktop | 440x900 | 880x1800 | 100427 | 11 | 149 | 513 | 24.7,26.6,26.1 | 8513a10d1e1f39db |
  | calls-light-desktop | 440x900 | 880x1800 | 130144 | 14 | 236 | 1136 | 250.3,250.9,250.8 | e92ac714cfdc61cf |
  | calls-dark-desktop | 440x900 | 880x1800 | 128632 | 14 | 236 | 774 | 25.9,27.6,27.1 | 385599a7380dc22c |
  | new-chat-light-desktop | 440x900 | 880x1800 | 125656 | 15 | 164 | 697 | 247.8,249.4,248.9 | 56a5494c1c17cfb6 |
  | new-chat-dark-desktop | 440x900 | 880x1800 | 125459 | 15 | 164 | 366 | 26.4,29.5,28.3 | edb01806179b8256 |
  | search-light-desktop | 440x900 | 880x1800 | 141699 | 32 | 236 | 1085 | 250.5,251.1,250.9 | 331d59668de25c9b |
  | search-dark-desktop | 440x900 | 880x1800 | 139340 | 32 | 236 | 810 | 25.9,27.5,27.2 | 7b5e02b48ae70adf |
  | media-gallery-light-desktop | 440x900 | 880x1800 | 75488 | 10 | 104 | 628 | 252.3,252.5,252.7 | d492bf824d18aa65 |
  | media-gallery-dark-desktop | 440x900 | 880x1800 | 74515 | 10 | 104 | 509 | 24.7,25.9,25.8 | 252220cb30812567 |
  | media-viewer-light-desktop | 1000x900 | 2000x1800 | 95629 | 8 | 54 | 577 | 225.9,227.7,229.5 | 47766963be4e4876 |
  | media-viewer-dark-desktop | 1000x900 | 2000x1800 | 87742 | 8 | 54 | 396 | 28.3,31.1,32.2 | 95b483e26b395120 |
  | business-light-desktop | 440x900 | 880x1800 | 181629 | 11 | 354 | 748 | 248.7,250.5,249.9 | ace3af92bc7eb219 |
  | business-dark-desktop | 440x900 | 880x1800 | 181259 | 11 | 354 | 597 | 26.2,27.6,27.5 | 13270f8e1490daaa |
  | connect-light-desktop | 1440x900 | 2880x1800 | 286302 | 18 | 424 | 1429 | 250.8,246.4,239.7 | c86260b4146c6075 |
  | connect-dark-desktop | 1440x900 | 2880x1800 | 282958 | 18 | 424 | 609 | 28.2,29.7,29.6 | 5bf2752e65f49bf2 |
  | info-dock-light-desktop | 408x900 | 816x1800 | 147670 | 10 | 240 | 935 | 249.4,250.2,249.6 | 942b2c362dbadc2f |
  | info-dock-dark-desktop | 408x900 | 816x1800 | 145748 | 10 | 240 | 673 | 26.2,28.1,27.7 | a147dbd2eb1e2c97 |
  | info-dock-media-light-desktop | 408x900 | 816x1800 | 60521 | 7 | 58 | 652 | 251.6,252.2,252.3 | ffa0f7489fbafe7e |
  | info-dock-media-dark-desktop | 408x900 | 816x1800 | 60100 | 7 | 58 | 502 | 25.1,26.5,26.4 | c1d2e447b05be2ce |
  | drawer-push-light-desktop | 1440x900 | 2880x1800 | 494254 | 64 | 887 | 2770 | 246.1,246.1,243.8 | b1c8fdb0ce32a23b |
  | drawer-push-dark-desktop | 1440x900 | 2880x1800 | 486055 | 64 | 887 | 1843 | 28.4,30.6,30.0 | 0c8f3a308514e7c7 |
  | composer-emoji-light-desktop | 1000x900 | 2000x1800 | 271606 | 42 | 443 | 2291 | 244.2,243.2,239.2 | 97aca8afb7f565b2 |
  | composer-emoji-dark-desktop | 1000x900 | 2000x1800 | 264875 | 42 | 443 | 1673 | 29.9,32.5,31.7 | 92f548049405829d |
  | composer-attach-light-desktop | 1000x900 | 2000x1800 | 230356 | 45 | 436 | 2007 | 244.5,242.7,237.8 | 07f393b6f8b02a74 |
  | composer-attach-dark-desktop | 1000x900 | 2000x1800 | 224877 | 45 | 436 | 1627 | 27.1,29.6,28.8 | 239ad5d8fe0ceb50 |

  Critic verdicts from the PNGs, light and dark, against
  native WhatsApp anatomy and the repo standards (rail
  64, list 440, drawer push, radius 16, WDS tokens). No
  surface passes 1:1 yet; the blocking class everywhere
  is icon and avatar fidelity, then the per-surface gaps
  listed. Gaps in other lanes are recorded here for the
  next batches, not fixed in this lane.
  - Shell dark desktop and mobile: BELUM. Anatomy holds
    (rail, 440 list, conversation; portrait bottom bar
    with five tabs and badges), but rail and header icons
    paint as tofu boxes, avatars are initials instead of
    photos or the native silhouette, and the mobile
    header new-chat disc is clipped by the right edge.
  - Chat list: BELUM, close. Rows, filter chips, archive
    row, badges and times align; search, archive, pin,
    mute and tick glyphs are tofu boxes and avatars are
    initials.
  - Conversation: BELUM. Bubble placement, date pill and
    outgoing green are right, but the photo message is a
    huge empty placeholder card with a tofu glyph, header
    actions are tofu, and incoming bubbles sit far from
    the stream edge the native margin sets.
  - Settings root, account, chats, notifications: BELUM,
    close. Row anatomy, switches and section order match;
    icons are mixed glyphs and tofu, and long subtitles
    on the chats and notifications pages run to the panel
    edge instead of wrapping inside the padding.
  - Settings privacy: BELUM. The read-receipts and link
    preview explanations are clipped at the right edge
    mid-sentence in both schemes; they neither wrap nor
    truncate with an ellipsis.
  - Status: BELUM, close. My status, recent and viewed
    sections, green rings and the hidden row match;
    header icons are tofu and avatars are initials.
  - Channels: BELUM. Followed rows, verified marks and
    unread badge align; trailing row icons and the search
    glyph are tofu, and the create channel pill is a
    full-width outline where native uses a plain row.
  - Communities: BELUM. The announcement row time and
    unread badge are clipped at the right edge, header
    icons are tofu, and the announcement card indent
    leaves the row narrower than the community rows.
  - Calls: BELUM. Favorites, recent list and the
    encryption footer match; call action icons are tofu
    boxes, and the missed call date prints the demo epoch
    (03/01/1970) because demo minutes map straight to unix
    seconds.
  - New chat: BELUM, plus the debug panic above. Section
    list and contact rows align; the three green action
    discs carry tofu glyphs and contacts show no About
    line.
  - Search: BELUM. Query highlights, chat and message
    sections are right; the second filter chip row is cut
    at the right edge mid-chip, and the group avatar is a
    tofu rectangle.
  - Media gallery: BELUM. Tabs with counts and the search
    field match; the single photo tile is a placeholder
    card with an unexplained dark disc in its corner.
  - Media viewer: BELUM. The stage, header and thumbnail
    strip occupy only the left three fifths of the
    1000 pt width and the right side is empty backdrop in
    both schemes; the stage is not centered and header
    icons are tofu.
  - Business: BELUM, close. Tools list and the no-profile
    notice match native order; row icons are small glyphs
    in discs instead of native icons.
  - Connect: BELUM. The two-column card, steps and demo
    slot paint, but there is no QR matrix to judge (demo
    mode), so pairing parity stays UNVERIFIED until a
    live payload stands behind it.
  - Info drawer root: BELUM. Header X, action circles,
    description and rows match the push drawer anatomy;
    the group avatar glyph is an abstract mark, members
    start below the fold with only the first visible at
    900 pt, and row icons are glyphs.
  - Info drawer media: BELUM. Counts and chips are right;
    the one photo paints as a full-width caption card
    instead of a grid thumbnail.
  - Drawer push composition: BELUM on icons and avatars
    only; the geometry passes. List stays 440, the drawer
    pushes as a 408 column and the conversation wraps
    narrower, never an overlay at desktop width.
  - Composer emoji picker: BELUM. Panel placement, tabs
    and search match; most emoji cells and the whole skin
    tone row paint as tofu rectangles on the worker box
    font set, so emoji fidelity is UNVERIFIED until a
    color emoji font stands behind the capture.
  - Composer attach menu: BELUM. Menu placement over the
    conversation is right; row icons are tofu glyphs.
  Still open after this lane: the new chat debug panic,
  WDS SVG icons in place of glyphs and tofu, profile
  photos or the native avatar silhouette, subtitle
  wrapping on settings pages, right-edge clipping in
  communities and search chips, media viewer stage
  centering, grid thumbnails in the drawer media page,
  a live QR payload for connect, a color emoji font for
  the picker capture, shell light shots, and GPU-window
  proof for compositing and frame time.

- Batch 8 merged into `gpui` (10 Dec 2026): shell renders from a
  boxed backend port with a live constructor and public scheme
  setter, all 116 icons paint as WDS and Material vector paths,
  and the headless shot driver covers 46 shots (22 surfaces in
  light and dark plus shell dark desktop and mobile). The critic
  verdicts recorded above predate the icon merge; the combined
  capture at the merge head re-ran all 46 shots painted (45 with
  zero black pixels, one at 0.0001), 24 shots carrying icon
  paths and 22 still at paths=0 (settings, media, business,
  connect, info dock surfaces still draw unicode glyphs outside
  the icon facade). Combined gate: fmt clean, 373 tests passed,
  clippy clean with and without `headless-shots`. Known defect
  carried into batch 9: new-chat section header ids overflow
  `usize` in debug builds, so the capture still runs with
  overflow checks off until that fold is fixed.

- Batch 9 glyph migration (branch `fix/gpui-glyph-migration`):
  settings root and the account, privacy, chats and
  notifications sub-pages, business tools and the connect
  surfaces now paint row and action marks through the vector
  `Icon` facade instead of unicode text glyphs, with two
  facade additions (contrast and database). Long settings
  and surface row text wraps inside the panel padding
  instead of running to the edge. No non-ASCII glyph
  placeholders remain in business, connect, settings_deep
  or surfaces beyond legitimate punctuation. Gate on the
  worker box: fmt clean, 373 tests passed, clippy clean
  with and without `headless-shots`, 373 tests with
  `headless-shots` (1 ignored capture). Headless capture
  re-ran all 46 shots painted, zero black and zero
  translucent pixels, zero missing tiles; the migrated
  surfaces now carry icon paths in light and dark
  (settings root paths 12 glyphs 421, account 13/323,
  privacy 20/392, chats 10/398, notifications 3/512,
  business 16/338, connect 6/419). Recorded subset gaps,
  by icon availability rather than omission: the font-size
  row keeps a letter mark, cart maps to storefront,
  incoming maps to download, the connect brand mark is the
  WDS chat icon, and warning maps to info. Still
  UNVERIFIED: GPU-window compositing and frame time, and
  a live QR payload on connect.
- Batch 9 media and shell critic lane (branch
  `fix/gpui-critic-media`): the batch 8 critic gaps on the
  conversation photo, the media viewer, the info drawer
  media grid and the mobile shell header, one commit each.
  - Conversation photo: the tile stands at the settled
    300 by 200 fallback proportion instead of the oversized
    320 by 220 card, labelled honestly with the vector
    image mark while no pixels reach the pane, caption
    under the tile at tile width, and the meta cluster
    overlays the tile corner on a dark pill when the photo
    carries no caption, the native placement.
  - Media viewer: the root owns the full surface (full
    width, flexing, shrinkable) and header, stage, caption
    and thumbnail strip all stand at full width with the
    strip and caption centered, so nothing huddles in the
    left three fifths. The no-pixels placeholder stands at
    the full 86 percent stage measure with a vector mark
    instead of a square at stage height, and the header,
    arrows and zoom controls paint WDS vector icons
    instead of glyphs.
  - Info drawer media: grid tiles stand at a fixed square
    measure, three across the 408 drawer between its
    insets, so one photo is one thumbnail cell at the left
    instead of a full-width caption card. The caption
    leaves the tile face and rides only in the accessible
    label; the cell paints the vector image mark on the
    tile rung while no pixels reach the dock.
  - Mobile shell: the panel paint width follows the
    surface (full page in portrait, page minus rail in
    single-pane, the yielded measure in narrow two-pane)
    and the chat list measure yields under 440 to match,
    with the flex chain allowed to shrink to zero minimum,
    so the header new-chat disc stands inside the right
    edge on a 405 pt phone instead of clipping.
  - Gate repair and glyph migration: the drawer tile now
    takes its element id before its button role (the lane
    head did not compile), the shell paint width is
    rustfmt clean, and the remaining unicode icon glyphs
    in `media.rs` and `info_dock.rs` paint WDS and
    Material vector paths through the icon facade: gallery
    header, search, empty states, grid and row marks,
    viewer play and pause, attach rows, staged and sticker
    marks, location discs and zoom, contact and poll
    controls, the drawer header, identity action circles,
    every dock row icon and the encryption disc. Still
    glyphs, recorded as gaps: the emoji category selector
    and skin tone row (the facade carries no paw, food,
    sport, travel or flag outline, and the tones are emoji
    content) and the viewer ten-second seek pair (no
    replay-10 or forward-10 outline in the facade yet).
  - The shot driver now captures the shell in light as
    well as dark, desktop and mobile framing (48 shots),
    so the mobile header disc stands proven in both
    schemes instead of dark alone.
  - Viewer proof repair: the captured viewer still
    shrink-wrapped to the 860 pt stage inside the 1000 pt
    surface and its chrome ink was the popup surface rung,
    near-black on the dark scrim. The root now stands at
    the caller width capped by the parent, and scrim ink
    is the white `ON_SCRIM` token in both schemes, in the
    viewer, the grid and staged marks, and the
    conversation photo meta overlay.
- Batch 9 merged into `gpui` (10 Dec 2026): the three batch 9
  lanes stand merged, critic clips, glyph migration and critic
  media. The batch 8 known defect is closed: the new chat
  section header id folds with wrapping arithmetic, so the
  headless capture runs as a plain debug build with no
  overflow-checks workaround. Settings, business, connect,
  media and info dock surfaces paint vector icons through the
  facade instead of unicode glyphs, the media viewer centers
  on the full surface, the info drawer media page stands as a
  fixed thumbnail grid, and the shot driver captures the shell
  in light and dark on desktop and mobile framing, 48 shots.
  Combined gate on the worker box at the merge head: fmt
  clean, 381 tests passed, clippy clean with and without
  `headless-shots`, 381 tests with `headless-shots` (1 ignored
  capture), and the full 48-shot capture painted with zero
  shots at paths=0 (minimum 2 paths per shot), zero missing
  tiles and zero skipped backgrounds. Still open: profile
  photos or the native avatar silhouette, a live QR payload
  on connect, a color emoji font and category glyphs for the
  picker, the viewer ten-second seek icons, recorded subset
  icon gaps, GPU-window proof for compositing and frame time,
  the chat list mobile row clip, and the info dock media
  count.
- Batch 10 chat list and info count lane (branch
  `fix/gpui-chatlist-batch10`): the batch 9 media lane
  finding on mobile chat rows, the info root media count,
  and the batch 8 critic items on the conversation stream
  margin and the new chat About line.
  - Chat rows stand at full panel width with a shrinkable
    text column (`min_w(0)` on the column, the name and
    the preview, the same rule the communities overview
    rows use), so on the 405 pt mobile panel and the
    440 pt desktop panel the preview truncates with an
    ellipsis inside the inset and the trailing time, pin
    and unread badge stay whole at the right edge instead
    of being pushed past it. Header title, search pill,
    archived entry and empty-state lines shrink or wrap
    the same way.
  - Info dock media counts come from one rule,
    `MediaCounts::from_messages`, shared by the shell
    drawer and the shot driver: photos are image
    messages, docs are document messages, links are text
    messages carrying a URL, matching the gallery items
    behind the tabs. The shot driver now stands the root
    and the media sub-page on the same chat counted from
    the same messages, so the root entry row prints 1
    over the one-item gallery instead of 0.
  - Conversation: the shot driver feeds the 1000 pt pane
    width, so the stream margin follows the settled
    5.5 percent clamp (55 pt in the capture, measured at
    the incoming bubble edge) instead of the 63 pt
    unknown-width fallback the batch 8 critic flagged.
    The encryption notice text wraps inside its card
    instead of running past the stream edge.
  - New chat About line: the row already paints it
    whenever the caller supplies one, but the demo and
    live roster models carry no per-contact About (their
    chat subtitle is presence, not About), so rows stand
    name-only and presence is never relabelled as About.
    Recorded in the module doc; a real About source is
    still UNVERIFIED and owed by the backend lane.
  - Gate on the worker box (folk-upstash-chatlist10):
    fmt clean, 382 tests passed, clippy clean with and
    without `headless-shots` (only the pre-existing
    manifest lints warnings in other crates), 382 tests
    with `headless-shots` (1 ignored capture), and the
    capture re-ran all 48 shots painted with zero
    missing tiles. Right-edge pixel scan: trailing ink
    ends 17.5 to 23.5 pt inside the mobile and desktop
    panel edges. Still UNVERIFIED: GPU-window
    compositing and frame time, and a per-contact About
    source.
- Batch 10 channels and composer lane (branch
  `fix/gpui-channels-composer-batch10`): the batch 8 critic
  channels gap and the batch 9 recorded glyph gaps on the
  emoji category selector and the viewer ten-second seek
  pair.
  - Channels: the create channel door is a plain row in
    the native construction (plus disc in the avatar seat,
    label aligned with the channel names, no outline pill,
    no chevron). The search glyph and the trailing row
    marks (verified, mute bell, more-vert) already paint
    as vector paths and stand confirmed in the capture;
    no non-ASCII glyph placeholders remain in
    `channels.rs`.
  - Composer: the emoji, attach and primary send or mic
    buttons paint vector icons through the facade instead
    of text glyphs (selected fills, resting outlines).
    The attach menu rows already paint vector icons from
    batch 9 and stand confirmed in the capture.
  - Emoji picker: the category selector paints vector
    icons (history, smile, pets, fastfood, sports soccer,
    directions car, lightbulb, emoji symbols, flag). The
    skin tone row stays emoji content by design; it
    renders where a color emoji font stands behind the
    capture and stays a font gap where none does.
  - Media viewer: the ten-second seek pair paints the
    Material replay-10 and forward-10 vector icons
    instead of arrow glyphs. The captured viewer item is
    a photo, so the transport row does not stand in the
    shot; the seek outlines stand proven by the facade
    path tests and a contact sheet of the new outlines,
    and their in-viewer placement stays UNVERIFIED until
    a video item stands in the capture.
  - Facade: ten Material Symbols Rounded outlines added
    (history, pets, fastfood, sports_soccer,
    directions_car, lightbulb, emoji_symbols, flag,
    replay_10, forward_10), extracted mechanically from
    the official variable font at the same pinned axes
    the subset fonts use, codepoints read from its
    shipped `.codepoints` file; nothing traced or drawn
    by hand. The facade now carries 128 icons (ten WDS,
    118 Material, 78 with a distinct filled outline).
    The ten new codepoints are not in the bundled subset
    fonts yet, so the egui shell cannot paint them as
    glyph text until the subset grows; the GPUI paths
    carry the same provenance either way.
  - Gate on the worker box: fmt clean, 381 tests passed,
    clippy clean with and without `headless-shots`, 381
    tests with `headless-shots` (1 ignored capture).
    Headless capture re-ran all 48 shots painted, zero
    black and zero translucent pixels, zero missing
    tiles; channels paths 12 glyphs 174, composer emoji
    21/401, composer attach 19/421, media viewer 10/44,
    in light and dark. Still UNVERIFIED: GPU-window
    compositing and frame time, the seek pair in a video
    transport row, and a live QR payload on connect.
- Batch 10 avatar lane (branch `fix/gpui-avatar-batch10`):
  one avatar facade (`src/avatar.rs`) behind every surface
  this lane owns, replacing the four duplicated initial-disc
  painters and the neutral stand-ins. The native rule is the
  settled egui construction (`crates/ui-kit/src/widgets/
  avatars.rs`, owner-sampled), verified before writing: a
  named person paints one initial letter in the identity
  tint pair, a bare number or letter-less name paints the
  person silhouette in the same pair, a group the group
  glyph in its pair, a channel the channel glyph in the
  neutral pair, a community the communities glyph on the
  rounded square, the own account the silhouette in the
  neutral gray pair, and Meta AI the WDS flower in its
  measured gradient on the neutral disc. A photo source
  paints cover-cropped into the shape, loading paints the
  plain tile disc, and a failed load falls back to the
  default form. Tint pairs moved into `theme.rs` from the
  ui-kit tables; the seed-to-slot assignment stays
  UNVERIFIED (stable name hash until the model carries the
  backend `avatar_seed`, which `avatar::seeded` accepts).
  Migrated: status (own account wears Own), calls (group
  contacts wear Group), communities (group rows, member
  rows, community tiles, invite preview), new chat (rows
  and picked chips), search, info drawer identity and
  members, shell rail profile disc, and the settings
  profile row in surfaces. Meta AI flower: `icons::
  element_meta_ai` samples `META_AI_RAMP` in one-point
  bands under `Window::with_content_mask`, the egui
  `draw_meta_ai` construction, because a gpui-ce 0.2.2
  `Background` gradient carries exactly two stops and the
  headless rasterizer skips gradient backgrounds; no
  surface paints the flower yet, so its pixels are
  UNVERIFIED until a Meta AI row or rail stop lands.
  Not migrated, by lane ownership, with the facade ready
  for their owners: chat list, channels and the
  conversation header still paint neutral initials, and
  connect still paints its initial disc. Adoption is one
  call, for example a chat row:
  `crate::avatar::element(theme, &row.name, kind, photo,
  theme.layout.avatar_list)` with `AvatarKind::Group` for
  groups, `AvatarKind::Channel` for channels and
  `AvatarKind::MetaAi` for the bot. Gate on the lane box
  (folk-upstash-avatar10): rustfmt clean on the touched
  files (the floating stable rustfmt also reformats
  untouched files, left alone), 385 tests passed, clippy
  clean with and without `headless-shots`, 385 tests with
  `headless-shots` (1 ignored capture). Capture re-ran all
  48 shots painted, zero missing tiles and zero skipped
  backgrounds; the touched surfaces in light and dark are
  in `~/workspace/gpui-evidence/batch10-avatar/` with the
  shot report. Still UNVERIFIED: GPU-window compositing
  and frame time, the Meta AI flower pixels, the tint
  slot assignment, and profile photos end to end (no demo
  surface carries a photo source into the facade yet).
- Batch 10 merged into `gpui` (chat list `de2b90a`,
  channels and composer `994db4b`, avatar `71453f6` on
  `612364a`): the three lanes above stand combined on the
  branch. Chat rows clip inside the panel with the
  trailing marks whole, the info dock media count reads
  from the same messages as the gallery behind it, and
  the conversation stream stands at the 55 pt pane
  margin in the capture. The create channel door is a
  plain row, and the composer buttons, the emoji
  category selector and the viewer seek pair paint
  vector icons through the facade, which now carries 128
  icons. Avatars paint through the native default facade
  on the migrated surfaces, with the Meta AI flower
  banded in one-point strips under a content mask. The
  only merge conflicts were this ledger, kept from both
  sides; the code auto-merged, and the overlap files
  (`icons.rs`, `shell.rs`, `info_dock.rs`, `new_chat.rs`)
  were checked line by line so both lanes' additions
  stand in the merged tree, not only that it compiles.
  Combined gate on the worker box (folk-upstash-glyph9,
  musical-urchin-18402) at `b46a451`: fmt clean, 386
  tests passed, clippy clean with and without
  `headless-shots` under `-D warnings` (only the
  pre-existing manifest lints warnings in other crates),
  386 tests with `headless-shots` (1 ignored capture).
  Headless capture with empty `RUSTFLAGS` re-ran all 48
  shots painted, paths 2 to 38 per shot and 594 in
  total with zero shots at `paths=0`, glyphs 35 to 910,
  zero skipped backgrounds, zero missing tiles and zero
  translucent pixels; channels paths 12 glyphs 174,
  composer emoji 21/428, composer attach 19/423, media
  viewer 10/44, info dock 20/247, in light and dark.
  Still open after batch 10: a per-contact About source
  from the backend, avatar facade adoption on the chat
  list, channels, the conversation header and connect,
  profile photos end to end, a live QR payload on
  connect, a color emoji font behind the capture,
  GPU-window compositing and frame time proof, the seek
  pair standing in a video transport row, and the ten
  new facade codepoints in the bundled egui subset
  fonts.
- Batch 11 avatar adoption lane (branch
  `fix/gpui-adopt-batch11`): the surfaces batch 10 left
  behind adopt the one avatar facade, so no surface draws
  its own initial disc any more.
  - Chat list rows snapshot the chat kind with the row and
    paint `AvatarKind::Group` for groups and
    `AvatarKind::Person` for direct chats in the same
    49 pt seat; the model carries no profile photo, so the
    native default form paints (one initial letter in the
    identity tint pair, the silhouette for a bare number,
    the group glyph in its pair).
  - Channels paints `AvatarKind::Channel` for followed,
    directory, header, info, report and create-preview
    avatars (the caller's photo when fetched, else the
    channel glyph in the neutral pair) and
    `AvatarKind::Person` for follower and admin rows.
    The batch 10 observation is fixed: the Find channels
    door centres its glyph in the avatar seat, so the
    glyph takes the avatar centre and its label lines up
    with the channel names and the create row (label ink
    starts at 78.5 pt in the capture against the 77 pt
    label column, icon ink centred at 39.5 pt against the
    40.5 pt avatar centre). Info-page nav rows keep their
    plain glyph seat; only the door under the followed
    rows takes the avatar seat.
  - Conversation header paints the facade at the header
    size, and group bubbles gain the native sender avatar
    column the egui stream carries: a 36 pt column
    reserved for every incoming group bubble, the 26 pt
    disc in the sender's tint pair painted only on the
    run's last bubble, bottom-aligned with it
    (`avatar_column` and `show_avatar` on the row snapshot,
    mirroring the egui layout facts). Direct rows reserve
    no column. The two-letter `initials` helper is gone;
    its last callers were these surfaces.
  - Connect account switcher paints the own-account
    silhouette in the neutral pair (the egui account
    menu's `paint_own_avatar`) for the current account
    header and the stored-account rows, replacing the
    accent initial discs. The snapshot's `initial` field
    stays for the caller; no initial paints until a
    profile photo source stands.
  - Meta AI flower: still no honest caller, recorded
    rather than faked. The GPUI chat model carries no
    Meta AI flag (the egui model drives its row and
    header from `chat.meta_ai`, and `ChatKind` here is
    only direct or group), the shell rail carries no
    Meta AI stop, and the facade kind is never guessed
    from a display name. A hardcoded chat-list row would
    be fake data with no chat behind it and a rail stop
    is the shell lane's surface with no destination
    behind it yet, so the gradient pixels stay
    UNVERIFIED until the model flag or the rail stop
    lands.
  - Gate on the lane box (folk-upstash-adopt11): fmt
    clean, 387 tests passed, clippy clean with and
    without `headless-shots` (only the pre-existing
    manifest lints warnings in other crates), 387 tests
    with `headless-shots` (1 ignored capture). Capture
    re-ran all 48 shots painted, zero missing tiles and
    zero skipped backgrounds; chat list paths 12 glyphs
    332, channels paths 14 glyphs 170, conversation
    paths 8 glyphs 328, in light and dark. The touched
    surfaces plus shell and connect in light and dark
    are in `~/workspace/gpui-evidence/batch11-adopt/`
    with the shot report. Tint consistency measured in
    the captures: the Alya disc paints (43, 33, 53) in
    dark and (232, 224, 255) in light on both the chat
    list row and the conversation header. Still
    UNVERIFIED: GPU-window compositing and frame time,
    the Meta AI flower pixels, the tint slot assignment,
    profile photos on chat list, conversation and
    connect (no photo field stands in those models), the
    group sender disc and the account switcher in pixels
    (the conversation capture stands on a direct chat and
    the connect capture on the link screen, so both are
    proven by unit tests and code, not by a shot).
- Batch 11 backend plumbing lane (branch
  `fix/gpui-backend-batch11`): the batch 9/10 debts on a
  per-contact About source, profile photos end to end, the
  backend `avatar_seed`, and a live QR payload, traced
  through `crates/backend`, `crates/core` and the GPUI
  adapter before wiring anything.
  - What the backend really carries: About exists twice,
    `FetchContactAbout` answering `ContactAbout` (empty
    means unset, privacy-refused or failed, one answer on
    the wire) and `FetchContactInfo` answering
    `ContactInfo` with `ContactUserInfo.about` plus the
    picture server id. Profile photos exist as bytes:
    `FetchAvatar` answering `AvatarBytes` (JPEG as served,
    with `picture_id`), `AvatarMissing` (session negative),
    `AvatarUnavailable` (retryable) and `AvatarChanged`
    (drop and refetch); the own photo rides
    `OwnProfile.photo`. The pairing QR exists as the wire
    `QrCode { payload, valid_for }` plus `QrExpired`, and
    the encoder already lives in the backend crate
    (`backend::qr_matrix`, the workspace `qrcode` crate),
    so no dependency was added. What the backend does not
    carry: `LiveChat` has no `avatar_seed` field and no
    About or photo field; the seed is an app derivation
    (core `Chat.avatar_seed`, filled by the egui app as
    `jid_id(jid) % 251`), and About and photo are
    fetch-per-identity answers, never roster fields. No
    field or endpoint is missing for this lane; the gaps
    below are shell wiring, not backend gaps.
  - Wired: model `Chat` carries `about`, `avatar_seed`
    and `photo` (shared encoded bytes), `Settings`
    carries `own_photo`. The port gains
    `request_contact_details` (fetch-once per shown row,
    the egui picker rule, never a bulk roster fetch) and
    `qr_payload`. The live adapter sends
    `FetchContactAbout` and `FetchAvatar` once per direct
    chat (photo funnel for groups and community parents
    too, flagged), lands `ContactAbout`, `ContactInfo`,
    `AvatarBytes`, `AvatarMissing`, `AvatarUnavailable`
    and `AvatarChanged` on the row, keeps About and photo
    across roster upserts, derives `avatar_seed` from the
    JID with the egui FNV-1a derivation, caches the QR
    payload with its expiry (expired, linked and logged
    out all retire it), and lands `OwnProfile.photo` in
    settings. New chat gains `Contact::from_chat`, the
    one mapping that carries the model About into the
    row's second line. The avatar facade gains
    `photo_source` (format sniffed from magic bytes into
    a GPUI `Image` source) and `seeded_bytes`, so a row
    with model bytes and seed paints the photo through
    the one facade. Connect encodes the standing payload
    itself through `backend::qr_matrix` when the caller
    hands no pre-encoded matrix, behind the existing
    `can_show_qr` gate. Demo data carries labelled demo
    About lines and one generated demo photo in the same
    model fields live answers fill; nothing demo is
    presented as backend data.
  - Owed by the shell and shot driver, outside this
    lane's conflict map, each a one-line change: build
    new-chat contacts with `Contact::from_chat` instead
    of the literal that blanks `about` (shell and shots),
    call `request_contact_details` for the picker and
    list rows about to paint, feed
    `platform.connect.qr_received` from
    `BackendPort::qr_payload` while pairing (the connect
    slot then encodes and paints the real matrix), and
    paint row avatars with `avatar::seeded_bytes` over
    `chat.photo` and `chat.avatar_seed` where a surface
    still passes `None` and the name hash. Until those
    land, the capture still shows name-only new-chat rows
    and the demo connect slot, and this entry does not
    claim otherwise.
  - Gate on the worker box (folk-upstash-backend11):
    fmt clean, 393 tests passed, clippy clean with and
    without `headless-shots` (only the pre-existing
    manifest lints warnings in other crates), 393 tests
    with `headless-shots` (1 ignored capture), and the
    capture re-ran all 48 shots painted with zero
    missing tiles and zero skipped backgrounds. New
    mapping tests cover fetch-once and answer landing,
    empty About honesty, avatar negative and retry
    marks, QR cache expiry and link retirement, own
    photo landing, payload encoding through the backend
    encoder, photo format sniffing, and the from-chat
    About mapping. New-chat, connect and shell shots in
    light and dark are in
    `~/workspace/gpui-evidence/batch11-backend/` with the
    shot report. Still UNVERIFIED: a live QR scan and
    pairing (needs the owner's phone; the payload path
    is proven against the fake-shaped payload and the
    backend encoder only), GPU-window compositing and
    frame time, the native tint slot assignment, and
    About, photo and QR pixels on screen until the shell
    wiring above lands.
- Batch 11 critic lane (branch `fix/gpui-critic-batch11`):
  independent critic pass over a fresh 48-shot capture at
  the batch 10 merge head (b46a451), light and dark, judged
  against native WhatsApp anatomy (rail 64, list 440,
  drawer push 408, radius 16, WDS tokens). Geometry
  measured from the PNGs passes: shell rail seam at 64 pt,
  list seam at 503 pt (64 + 440 less the border), drawer
  seam at 1032 pt on the 1440 pt composition, so the
  drawer stands as a 408 pt push column and never an
  overlay at desktop width. No surface passes 1:1 yet.
  Verdicts, BELUM everywhere, closest first: settings
  root and sub-pages, status, communities, calls, search,
  business, info drawer contact root and media, channels,
  chat list, new chat, composer attach, shell desktop and
  mobile, drawer push composition (geometry passes, ink
  does not), conversation, composer emoji, media gallery,
  media viewer, connect. Blocking classes in order:
  avatar adoption still missing on chat list, channels and
  the conversation header (neutral one and two letter
  initials where the facade paints tinted initials, group
  and channel glyphs); no photo pixels anywhere (photo
  message, gallery tile, viewer stage and drawer media
  cell all paint the placeholder mark); no live QR payload
  on connect, so pairing parity stays UNVERIFIED and the
  card stands top aligned over empty space; emoji cells
  and the skin tone row paint tofu on the worker box font
  set, so picker fidelity stays UNVERIFIED until a color
  emoji font stands behind the capture.
  Fixes in this lane, both shot proven: the settings
  profile block and account page painted an initial disc
  (the demo name "You" printed a Y at 56 and 96 pt) and
  blocked or locked person rows painted a neutral initial;
  all three now paint through the avatar facade, Own
  silhouette for the account and the tinted Person form
  for person rows, and the composer mention popup rows
  paint the same Person form instead of a neutral initial
  disc. Settings shot paths 12 to 13, glyphs 421 to 420,
  in both schemes.
  Batch 12 queue, recorded with shot evidence, not fixed
  here: group info shot coverage is lost. The batch 10
  chat list lane pointed the info dock shot at the direct
  chat carrying the demo photo so the root media count
  agrees with the gallery, and the drawer push composition
  follows it, so neither shot shows group info, members or
  the group avatar any more. Proposal for the shots lane
  owner: add an info-dock-group shot kind (and point the
  drawer push composition at the group chat), standing the
  group root on the group chat with its members while the
  media sub-page keeps the counted direct chat; this lane
  does not edit `shots.rs`. Also queued: chat list,
  channels and conversation header avatar adoption (adopt
  lane files); connect QR payload and card centering
  (adopt and backend lanes); search paints two selected
  "All" chips at once, one per chip dimension, over three
  chip rows at panel width; media gallery tile carries an
  unexplained kebab disc overlapping its top corner;
  primitives (menu, dialog, toast, slider, combobox)
  have no shot coverage at all; business row icons stand
  in discs where settings rows stand plain; calls
  favorites rows carry only the phone action where native
  carries video beside it. Still UNVERIFIED: GPU-window
  compositing and frame time, a live QR payload, color
  emoji, profile photos end to end, and the Meta AI
  flower pixels.
- Batch 11 platform and GPU proof lane (branch
  `fix/gpui-platform-batch11`, REWRITE order 6 and 7):
  audit of `platform.rs`, `main.rs`, `harness.rs`,
  `virtual.rs` and `shots.rs` against what actually runs.
  Real today: layout and drawer geometry, the shortcut
  registry bound through `App::bind_keys`, notification
  planning down to a `SystemNotification` value, deep-link
  parsing, autostart entry text, update and bug-log and
  connect state machines, the virtual geometry behind the
  GPUI `uniform_list` and `ListState` surfaces, and the
  headless CPU shot driver. State only, with no operating
  system backend and no shell caller yet: tray rendering,
  notification posting (`show_system_notification` is never
  called), autostart registration, deep-link scheme
  registration and `on_open_urls`, the update download,
  camera and video. `harness.rs` is a pure registry,
  metric and checklist model with no caller outside itself;
  the shot driver does not feed it. `main.rs` still opens
  the demo shell by default, `--live` is `FakeBackend`
  without the `whatsapp` feature, and the pairing QR and
  keyring key stay unwired.
  Attach picker and drop, the cheap real stub in this
  lane's files: the pinned gpui-ce 0.2.2 source carries
  `App::prompt_for_paths(PathPromptOptions)` and element
  `on_drop` delivery of `ExternalPaths`, and
  gpui_ce_linux 0.1.0 backs the prompt with the
  xdg-desktop-portal file chooser (ashpd) and drop on both
  Wayland and X11. `platform::prompt_attach_files` and
  `platform::dropped_files` now classify picks and drops
  into staged files plus named refusals, with the egui
  attach flow's extension sets, pick shapes (photo and
  video as a set, one document, audio as a set) and
  512 MiB cap; the prompt has no extension filter, so
  wrong kinds are refused by name after the pick. Shell
  adoption is one call from `on_attach_kind` plus an
  `on_drop` on the conversation element, both in
  `shell.rs` outside this lane, so the Photo, Document
  and Audio rows still toast unavailable until that lane
  wires it, and staged send stays unavailable there too.
  Measurements on the aarch64 worker box
  (folk-upstash-platform11), 10 Dec 2026. Gate: fmt clean,
  390 tests passed, clippy clean with and without
  `headless-shots`, 390 tests with `headless-shots`
  (1 ignored capture). Release binary 17,180,040 bytes.
  `--bench`, n=15, medians: process wall 31.4 ms, 10,000
  chat model build 0.492 ms, search 100 by 10,000
  24.417 ms, chat-list scroll window query over 10,000
  uniform rows 3.8 ns (checksum 190413 rendered rows over
  10,000 steps), conversation scroll over 10,000 variable
  bubbles 80.8 ns (checksum 151649), over 100,000 bubbles
  95.9 ns, bench RSS 7,999,488 bytes, peak child RSS
  11,358,208 bytes. Headless shots, debug build, 3 runs of
  48: CPU scene build (entity, layout, paint into the
  headless renderer, before raster) median 112.1 ms over
  all 144 captures, shell dark desktop about 187 ms,
  conversation dark about 75 ms; CPU raster plus PNG
  encode median about 1,593 ms, which is the software
  rasterizer, not a frame time. Xvfb launch, n=5: process
  to RSS-settled median 35.9 ms (a startup proxy, not a
  first frame), RSS median 63,930,368 bytes at settle and
  126,560 KiB in one sample after about 7 s, idle CPU
  3.67 percent of one core over 3 s with the black window
  up.
  GPU probe, as found: no `/dev/dri` and no `/dev/kvm` on
  the box; `vulkaninfo` lists one device, llvmpipe
  (PHYSICAL_DEVICE_TYPE_CPU); a wgpu 29 adapter probe
  returns 2 adapters, both llvmpipe Cpu (Vulkan and Gl);
  the release binary under Xvfb stays alive but the root
  window captures pure black, one color, mean 0, the same
  black paint recorded in batch 6. There is no GPU on this
  box, so GPU compositing, GPU frame time and
  time-to-first-painted-frame stay UNVERIFIED until a real
  GPU window runs them; the numbers above are CPU scene
  build, virtual scroll geometry, startup proxy and
  memory only, and claim nothing more.

- Batch 11 completion (coordinator merge of the last two
  lanes onto `gpui`): the parity critic lane
  (`fix/gpui-parity-critic-batch11`) and the live wire lane
  (`feat/gpui-live-wire-batch11`) merge over the adopt,
  backend, critic and platform lanes already recorded
  above. Batch 11 is complete as a merge; it is not a
  parity pass.
  - Parity critic lane: rail, panel and control anatomy
    aligned with native in `surfaces.rs`, `status.rs`,
    `settings_deep.rs` and `theme.rs`. Search and archived
    stop standing as rail stops (they are chat-list
    doors), the rail seat is the 48 pt rounded square in
    the 64 pt rail with settings pinned at the foot, the
    panel header, search pill and filter chip take the
    measured ui-kit anatomy, and the switch (46 by 26
    capsule, 20 pt thumb) and radio (20 pt ring, 10 pt
    accent centre) paint the native forms instead of
    generic controls.
  - Live wire lane: the default launch is the live shell
    over the live adapter and demo is opt-in behind
    `--demo` or `WHATNEXT_GPUI_DEMO=1` (`--live` stays the
    explicit spelling of the default), so a plain launch
    never paints demo data as the account. Without the
    `whatsapp` feature the live shell runs `FakeBackend`
    through the same adapter and says so in the log. The
    `whatsapp` feature turns `archive` on with it, the
    binary opens the `gpui` slot archive and attaches
    store-backed search, and the database key comes from
    the store key file instead of the zero placeholder.
    The shell asks the backend for contact details when
    the new-chat picker opens and when a chat opens, the
    picker row carries the model About, and the rail
    paints the own profile photo through the avatar
    facade. A photo-only settings edit sends exactly the
    photo field on the wire.
  - Merge resolution, recorded because both lanes built
    the same facts independently: the backend lane model
    stands canonical (`Chat.about`, `Chat.avatar_seed`,
    `Chat.photo`, `Settings.own_photo`, the batch
    `request_contact_details` over shown rows, and
    `qr_payload`), and the live wire lane keeps its shell
    wiring, its `PhotoBytes` alias for the same shared
    bytes, the own-photo save, the alternate address-form
    matching on `ContactInfo`, the own identity landing
    from `AvatarBytes`, and the immediate avatar refetch
    when the wire reports a change on an identity already
    asked about. No duplicate fetch marks, handlers or
    model fields survive the merge.
  - Surface map verdict (batch 11 mapper, judged at the
    batch 10 head with batch 11 noted separately):
    0 of 25 surfaces pass 1:1, 25 stand BELUM, and every
    surface carries an UNVERIFIED sub-aspect. Sub-geometry
    that passes (rail 64, panel 440, drawer 408 push,
    mobile only at true 9:16) does not raise any surface
    verdict. The batch 11 lanes close code-level gaps
    (avatar adoption, About, photo and QR plumbing, live
    default) and change no verdict until GPU and live
    proof stand.
  - Gate on the merge head (worker box
    folk-upstash-merge11, tree verified identical to the
    coordinator head before the run): fmt clean, clippy
    clean with and without `headless-shots` under
    `-D warnings`, 402 tests passed with and without
    `headless-shots` (1 ignored capture in the headless
    run), and the capture re-ran all 48 shots painted,
    618 paths and 15,532 glyphs in total, zero shots at
    `paths=0`, zero missing tiles and zero skipped
    backgrounds.
  - P0 gaps still open after batch 11, in order: real
    GPU-window proof (compositing, frame time, startup,
    idle CPU, scroll) since all 48 shots are CPU
    headless; the live connect payload in the shell (QR
    matrix painted from `qr_payload`, passkey events,
    pairing proven by a scan); media and profile-photo
    pixels end to end (media references and thumbnails
    through model, port and adapter into conversation,
    gallery, viewer, drawer, status and avatars); and
    the Meta AI model flag or rail stop so the gradient
    flower is proven in pixels instead of guessed.
- Batch 12 Meta AI gradient lane (branch
  `feat/gpui-meta-ai-gradient`, base `b32ceca`): the model
  flag the batch 11 ledger left open now stands.
  `Chat.meta_ai` is set from the chat address alone in the
  live adapter (`model::is_meta_ai_jid`: a `@bot` address
  or the classic assistant number, the egui `is_bot_chat`
  rule; a contact merely named "Meta AI" stays unflagged,
  unit-tested both ways), and the demo dataset carries
  one labelled Meta AI fixture with the flag set and no
  canned reply or invented preview. The chat-list row and
  the conversation header paint the WDS flower in its
  measured gradient through `AvatarKind::for_chat` (the
  egui dispatch order: flag, group, person; a delivered
  photo still wins), with the row and header now passing
  the model's photo bytes and avatar seed into the facade
  instead of an empty photo slot. The shell rail stop is
  not in this lane (shell ownership, avoided on purpose):
  `icons::element_meta_ai` stands ready for it and
  `RAIL_ICONS` already lists the stop, but no rail flower
  paints until the shell lane lands its destination, so
  rail pixels stay UNVERIFIED. Gate on the lane box
  (folk-upstash-metaaigrad12, known-husky-03733): fmt
  clean on the touched files, 405 tests passed with and
  without `headless-shots` (1 ignored capture), clippy
  clean with and without `headless-shots` under
  `-D warnings`, and the capture re-ran all 48 shots
  painted, zero missing tiles and zero skipped
  backgrounds. Flower pixels measured in the captures:
  the chat-list and shell dark shots carry 1,312
  ramp-coloured pixels in the Meta AI row avatar (device
  bbox 56x55 at x 200..255 in the shell shot), mean
  colour (199, 123, 243) in the top third against
  (142, 103, 244) in the bottom third, the measured
  pink-purple to blue-purple direction; the light shot
  carries the same cluster. The header flower measured
  the same way in a box-only probe capture (the shot
  composition pointed at the flagged chat, not committed):
  808 ramp pixels, device bbox 46x46 in the 40 pt header
  disc, top mean (195, 123, 238) against bottom
  (141, 104, 238), in both schemes. Still UNVERIFIED: the rail
  stop pixels (shell lane), GPU-window compositing, and
  a live bot chat end to end (no live pairing in this
  lane).

- Frame probe lane (`feat/gpui-frame-probe`, 10 Dec 2026):
  the real-window frame cadence is now measurable in-tree.
  `WHATNEXT_GPUI_FRAME_PROBE_SECS=<seconds>` arms
  `src/frame_probe.rs` from the shell render path: it keeps
  requesting animation frames, records render-start to
  render-start intervals after a 500 ms warmup, prints
  `frame_probe_*` lines (frames, fps, interval mean, median,
  p95, p99, max, samples, viewport) and exits. Without the
  env var it requests nothing. The interval covers element
  build, layout, paint, scene encoding, GPU submission and
  the wait for the next display tick; it is presented
  cadence, not pure GPU execution time.
  GPU hunt, as found: no accessible box has a GPU. The
  aarch64 worker boxes stay llvmpipe CPU (batch 11 probe
  above). The Simular desktop box (`main`, x86_64, 4 cores,
  7.7 GiB) has no `/dev/dri`, its Xorg runs the `dummy`
  driver with the DRISWRAST GL provider, and the binary logs
  `libEGL warning: DRI3 error: Could not get DRI3 device`.
  folk-instabox (x86_64) also has no `/dev/dri`. Kaggle GPU
  stays gated on phone verification and has no window.
  So GPU compositing and GPU frame time stay UNVERIFIED;
  nothing below claims them.
  What did run, on Simular `main` at this lane head:
  release build `-p gpui-app` in 4m 52s, binary 20,737,600
  bytes, `--demo` in the real Xorg desktop at 1280x800. The
  window paints the full shell (rail, 440 pt list, open
  conversation, composer), not the black root window the
  Xvfb runs captured; screenshot evidence sits outside the
  repo with the coordinator. Probe runs: 12 s span, 239
  frames, 19.87 fps, interval median 50.155 ms, p95
  50.274 ms, p99 82.065 ms, max 83.613 ms, viewport
  1280x670, process CPU about 242 percent of one core and
  RSS about 185 MB while repainting continuously; two 6 s
  repeats read 23.98 and 27.03 fps with median 33.455 and
  33.441 ms and p95 about 50.2 ms. The tight 33/50 ms
  clustering is the software stack's frame pacing on this
  box, not a GPU number. Idle without the probe: CPU
  9.6 percent of one core at 6 s settling to 5.5 percent
  at 11 s, RSS 165,852 KiB. The same probe on a host with
  a real adapter is the remaining GPU proof step.
  Gate on this lane head (Simular `main`): fmt clean after
  one formatting hunk in `frame_probe.rs`, 404 tests passed
  (402 before, plus the 2 probe unit tests), clippy clean
  under `-D warnings`.

- Batch 14 gate fix (branch `fix/gpui-gate-head-compile`,
  base `742045a`): the batch 13 merge head reached this
  batch red and ungated. Proven on the gate box
  (folk-upstash-gate14, right-cub-08414): one compile
  error, `crates/gpui/src/shell.rs:6038`, E0599, no method
  `get_or_insert_with` on `&mut gpui::TextStyleRefinement`,
  plus `cargo fmt --check` exit 1 with 20 diffs
  (conversation 1, emoji_font 2, info_dock 2, live 4,
  media 1, shell 10). The emoji lane had written the root
  fallback assignment as if `Styled::text_style` returned
  an `Option`. Read in the pinned gpui-ce 0.2.2 source on
  the gate box before fixing: `Styled::text_style` returns
  `&mut TextStyleRefinement` directly (`styled.rs:573`),
  and the refinement carries `font_fallbacks:
  Option<FontFallbacks>`, the same field `Styled::font`
  writes. The shell root now assigns
  `root.text_style().font_fallbacks =
  Some(crate::emoji_font::font_fallbacks())`, so the emoji
  fallback families still ride the root text style and
  every descendant inherits them; the stale emoji_font
  notes that called this wiring unattached now say so.
  Formatting from `cargo fmt` on the gate box is committed
  for shell, emoji_font, conversation and info_dock only.
  The live (4 hunks) and media (1 hunk) formatting diffs
  are deliberately not in this lane because other lanes
  hold those files; the coordinator applies them at merge.
  Gate on this lane tree on the same box (blob hashes
  verified identical to the local lane before the run):
  fmt `--check` exit 1 with exactly the 5 held live/media
  diffs and nothing else, clippy `-p gpui-app
  --all-targets -- -D warnings` clean with and
  without
  `headless-shots`, 436 tests passed with and without
  `headless-shots` (1 ignored capture in the headless
  run), and the capture re-ran all 48 shots painted in
  129.50 s, zero missing tiles, zero skipped backgrounds,
  zero shots at `paths=0`. Still UNVERIFIED: color emoji
  pixels in a real window (headless shots only), and the
  held live/media formatting until the coordinator lands
  it.
- Batch 14 live clock offset lane (branch
  `fix/gpui-live-clock-offset`): live clock and day labels
  read the device's local time instead of UTC. The egui
  app resolves the local zone once (`TZ` naming an IANA
  zone or a zoneinfo path, else the system zone, else a
  UTC fallback) through `tzdb` and `tz-rs`, then reads
  each timestamp's own offset, DST included, off the
  `timestamp + offset` grid. The live adapter now does
  the same with the same dependency pair and versions:
  the one conversion every wire timestamp crosses maps
  unix seconds to whole minutes on the local wall-clock
  grid, and the snapshot's `now` crosses it too, so
  `format_clock` and `format_day_label` need no offset
  vocabulary of their own and the demo dataset is
  unchanged. Two unit tests pin the reading: one fixed
  instant at 22:18 UTC labels 06:18 in Asia/Makassar,
  03:48 in Asia/Kolkata, 17:18 in America/New_York on
  standard time and 18:18 there under daylight time,
  with the no-zone fallback still reading 22:18; and
  the Today/Yesterday boundary follows the local
  midnight in Makassar, not the UTC one. The four
  pre-existing `rustfmt` hunks in `live.rs` are folded
  in. Gate on the worker box (`folk-upstash-gate14`):
  clippy clean with and without `headless-shots` under
  `-D warnings`, 438 tests passed (2 new), 438 passed
  with `headless-shots` (1 ignored capture), and the
  capture re-ran all 48 shots painted. `cargo fmt
  --check` still reports 16 pre-existing diffs in other
  files (none in `live.rs` or `model.rs`); they belong
  to their own lanes. The base head does not compile
  (`shell.rs` calls `get_or_insert_with` on a
  `&mut TextStyleRefinement`), so the gate ran with a
  one-line box-only correction to that call in the box
  tree; this lane does not touch `shell.rs` and the
  correction is not in its diff. UNVERIFIED: a live
  paired session reading real message times (no live
  pairing in this lane).
- Batch 14 anatomy critic gaps lane (branch
  `fix/gpui-anatomy-critic-gaps`, base `742045a`): the
  three small anatomy gaps the batch 11 critic recorded
  close in their own files. Calls favorite rows carried
  only the phone action in every painted shot because
  the video disc stood behind `camera_available`, which
  the shell and the shot driver both feed as false; the
  video action now stands beside voice on favorite,
  picker and detail rows as native paints it, through
  the existing `StartCall` action, and
  `camera_available` gates only the in-call stage camera
  disc. A video tap the caller cannot serve still stops
  honestly at the shell, no call backend is invented.
  Search painted two selected "All" chips at once, one
  per chip dimension; the kind row no longer paints an
  All chip, its resting state selects nothing, and
  tapping the standing kind chip clears the narrowing,
  so the filter row's All is the only selected All.
  Media gallery tiles carried a kebab disc overlapping
  the tile corner; the disc is gone, the tile matches
  the plain info drawer grid tile, and the item menu
  opens on right click as the native context menu does,
  while document and link rows keep their trailing menu
  control. The one pre-existing rustfmt diff in
  `media.rs` is folded into the media commit. Gate on
  the lane box (folk-upstash-133, vocal-mosquito-97487,
  tree hashes verified identical to the lane head): the
  base head itself is red outside this lane, one compile
  error at `shell.rs:6038` (`get_or_insert_with` on
  `&mut TextStyleRefinement`, batch 13 emoji lane) and
  20 rustfmt diffs in conversation, emoji_font,
  info_dock, live and shell; the box tree carried that
  one shell line shimmed for the gate only, never
  committed here, and the lane files are fmt clean.
  With the shim: clippy clean with and without
  `headless-shots` under `-D warnings`, 438 tests passed
  with and without `headless-shots` (1 ignored capture),
  and the capture re-ran all 48 shots painted with
    `missing_tiles=0` on every shot. Before proof for the
  search gap: a probe test tapping the standing kind
  chip failed on the base (`left: Media, right: All`)
  and the shipped test covers the toggle. Still
  UNVERIFIED: a live video call end to end (no camera
  or call backend), keyboard access to the gallery item
  menu now that the kebab disc is gone, and GPU-window
  compositing.
- Shot coverage lane (batch 14, `feat/gpui-shot-coverage`,
  10 Dec 2026): the headless capture grows from 48 to 68
  shots. Ten surfaces join in light and dark, all composed
  in `src/shots.rs` from public module renders over the
  demo model, no new fixture data: the settings storage,
  shortcuts, help, theme and app-lock sub-pages (storage
  paints its pending line, no measured usage stands in the
  demo), the group info drawer root on the first demo
  group with its member rows, a primitives sheet (context
  menu, open combobox, slider, tooltip, toast; the labels
  are the fixture wording the primitive tests already
  carry, so the sheet proves primitive anatomy, not a
  native surface), the account switcher over the demo
  session with no other stored accounts, the update dialog
  in its up-to-date state (an offer shot would have to
  fabricate a version and notes), and the generic location
  slicing the shell still routes to, named as such. The
  video transport seek pair stays unshot: the demo model
  carries no video item, and inventing a duration and
  sender would paint fixture data as if it were real.
  Gate on the lane box (folk-upstash-shots12,
  awake-maggot-50176): `shots.rs` fmt clean (the tree-wide
  fmt diffs at the lane base sit in other lanes' files),
  clippy clean with and without `headless-shots` under
  `-D warnings`, 436 tests passed in both configurations
  (1 ignored capture with the feature), and the capture
  painted all 68 shots with zero missing tiles and zero
  skipped backgrounds; the new pairs carry glyphs and
  quads throughout, icon paths where the surface paints
  icons (the primitives sheet and the update dialog paint
  none, by their own anatomy). The lane base itself
  (742045a) does not compile: `shell.rs:6038` calls
  `get_or_insert_with` on a `&mut TextStyleRefinement`.
  That fix stands in a separate lane; this gate ran with
  the same one-line correction applied only in the box
  tree, never committed here. Still UNVERIFIED: GPU-window
  compositing for every shot (all 68 are CPU rasterized),
  the update offer and ready states, a second stored
  account in the switcher, measured storage usage, and
  the video transport.
- Vocabulary port lane (batch 15, `feat/gpui-port-vocabulary`,
  10 Dec 2026): the port vocabulary the shell-local overrides
  stood in for now stands in the port itself, so the shell
  lane can retire them. Star and reaction writes
  (`set_message_starred`, `set_message_reaction`) send the
  wire `StarMessage` and `React` commands exactly as the
  egui app builds them (group author named, own and direct
  targets unnamed, empty emoji clears), apply optimistically,
  and roll back on `StarFailed` / `ReactionFailed`; the demo
  backend mutates the model and emits the same events.
  Per-chat drafts park in the port (`draft`, `drafts`,
  `set_draft`), ride the snapshot, preview natively in the
  chat row, and clear on send. Own statuses file apart from
  the feed (`own_statuses`, `OwnStatusChanged` /
  `OwnStatusDeleted`) and never count toward the unseen
  badge. `ChatKind` carries `Channel` and `Broadcast` whole
  from the wire `LiveChatKind` (a broadcast list is a roster
  row again; the status address never is), and
  `MessageStatus` carries the `Sending` rung from core
  `Delivery`, so a pending echo paints the native clock
  until the wire confirms it. Gate on the lane box
  (folk-upstash-vocab15, complete-hen-95221, created fresh
  after the inventory boxes proved disk-full): fmt clean,
  clippy clean under `-D warnings`, 450 tests passed
  (10 new). One compile seam is deliberately left to the
  shell lane: the new `BackendEvent` variants need an arm
  in the shell's exhaustive event match, and this lane does
  not touch `shell.rs`; the gate ran with that one arm
  shimmed in the box tree only, never committed here.
  Channel and broadcast info-dock anatomy likewise stands
  on the nearest existing sections until its surface slice.
  Still UNVERIFIED: every live wire path here against a
  real linked account (no QR scan in this lane), the shell
  retiring its star, reaction and draft overrides onto the
  new vocabulary, and GPU-window compositing.
- Batch 15 gallery keyboard lane (branch
  `fix/gpui-gallery-keyboard-menu`, base `7147331`): the
  keyboard access to the gallery item menu that the batch
  14 anatomy lane left UNVERIFIED now stands in
  `media.rs`. Gallery tiles and document or link rows are
  tab stops with a button role, a label and the announced
  Shift+F10 shortcut; the Menu key and Shift+F10 open the
  same item menu a right click or the row menu control
  opens, through the same `OpenItemMenu` action, and
  retarget it when another tile holds focus. Escape on a
  focused tile unwinds menu, viewer, then selection, the
  `GalleryState::escape` order, because the shell root
  key handler only runs while the shell itself holds
  focus. The key decision is the pure `gallery_tile_key`
  and `is_item_menu_key` pair, unit tested for the Menu
  and contextmenu spellings, plain F10, modified chords,
  the viewer covering the gallery, and each Escape layer.
  The disc audit found the tile overlays already
  consistent across the gallery, the sticker picker and
  the favorites grid, so no visual change: play center,
  duration bottom right, starred bottom left, progress on
  the bottom edge, the sticker favorite disc top right
  and the selection disc top left, with selection painted
  last. `TileDisc`, `DiscAnchor` and
  `TILE_DISC_PAINT_ORDER` name that vocabulary, the
  gallery cell builds its overlays by walking the order,
  and a unit test locks the anchors, their pairwise
  separation and the paint order. Gate on the lane box
  (folk-upstash-133, vocal-mosquito-97487, media.rs hash
  verified identical to the lane head): `cargo fmt
  --check` clean, clippy `-p gpui-app --all-targets -D
  warnings` clean, 443 tests passed (3 new), 2 ignored.
  Still UNVERIFIED: the Menu key, Shift+F10, tab order
  and any focus ring in a real GPU window, and the exact
  key name each platform backend reports for the Menu
  key.
- Deep surface routing lane (batch 15,
  `fix/gpui-deep-surface-routing`, 10 Dec 2026): the generic
  `surfaces.rs` slicing no longer pretends to be the page
  where a deep page stands. `Surface::deep_route` names the
  real home of every variant and a test pins the table:
  status, channels, communities, calls, media, search and
  archived are shell-deep modules; settings, theme and about
  route to deep settings pages (root, theme picker, help,
  since native has no standalone about page); location
  routes to the media location picker; lock alone stays
  generic-only, because it is the unlock screen and its
  rotary PIN dial is not sliced yet. App lock setup is a
  different page from the unlock screen and no surface
  routes to it; it stays reachable from inside settings.
  Deep settings gains door entry points
  (`render_page`, `render_theme_picker`,
  `render_custom_theme`, `render_app_lock_setup`, over
  `SettingsDeepState::at_page`) so a shell door paints a
  named page from the standing values without mutating the
  panel state. The location shot now paints the deep picker
  over its empty state instead of the generic slicing.
  Still generic and still routed by the shell until the
  shell lane lands: the theme, lock, location and about
  bodies in `surfaces::render`, which stay as compiling
  stand-ins (stateless, tapless) behind the doors the shell
  has not moved yet. Gate on the lane box
  (folk-upstash-deep15, possible-basilisk-94331, base
  7147331 cloned and patch-applied): `cargo fmt -p gpui-app
  -- --check` clean, clippy `--all-targets -D warnings`
  clean with and without `headless-shots`, 442 tests passed
  in both configurations (1 ignored capture with the
  feature), and the capture painted all 68 shots with the
  deep location pair at zero missing tiles and zero skipped
  backgrounds. Still UNVERIFIED: the shell doors themselves
  (theme, about and location still paint generic in the
  shell until that lane routes them), the unlock dial, and
  GPU-window compositing.

- Batch 15 shell integration lane (branch
  `fix/gpui-shell-batch15`, base `b9a92f5`, the merge of
  the vocabulary, gallery keyboard and deep routing
  lanes): the shell stands on the three lanes whole. The
  exhaustive event match takes the new variants
  (`MessageStarChanged`, `MessageReactionChanged`,
  `DraftChanged`, `OwnStatusChanged`,
  `OwnStatusDeleted`) and the shell-local star, reaction
  and draft overrides are retired onto the port writes,
  snapshot stamping down to filter, search and selection.
  The panel fallback routes by `Surface::deep_route`:
  theme and about paint their deep settings pages
  through `render_page` with the settings panel's props
  and handler, location paints the media picker over the
  shell's `LocationState`, lock alone stays the generic
  unlock slicing, and shell-deep surfaces are unreachable
  there. A door opened from outside the panel remembers
  its origin destination; Back on the door page (and
  Escape, and the location picker's close) returns
  there instead of drilling to a settings parent, and
  the settings panel never reopens standing on the door
  page. Fourteen unavailable toasts became real actions
  over new port vocabulary with demo, live and
  wire-exact tests, each following the egui settlement
  rule: clear chat and delete chat dispatch only and
  apply on `ChatCleared` / `ChatDeleted` (the clear
  honoring the starred and timestamp bounds; the shell
  dialog has no keep-starred checkbox, so the standing
  default clears starred too), exit group archives
  optimistically with `LeaveGroupFailed` rollback, the
  status heart sends `React` to the broadcast with
  rollback and paints from `StatusUpdate.my_reaction`,
  channel follow and unfollow ride `Channel.following`
  with rollback and the unfollowed row stands as a
  guest, the status, channel, community, contacts and
  search retries re-ask the backend (`request_lists`,
  `FetchChannelHistory` at the egui page size,
  `FetchChannelInfo`, contact details), Message
  yourself opens the self chat from the own profile
  identity (no row invented in demo, which has no
  number), poll and event sends run from the attach
  drafts with their text fields now editable in the
  shell (event wall minutes convert in the device zone;
  the demo model files the question or name as the
  message, carrying no poll or event kind yet), and
  media selection and item deletion delete through the
  port. Wire failures the shell must surface arrive as
  `ActionFailed` notices. Still honestly unavailable:
  channel poll voting (the port carries no channel post,
  server id or options to vote on), send location (no
  pin or place source sets coordinates), send contacts
  (the picker rows carry no phone numbers), forward
  media (no destination picker), directory paging, call
  history refresh and calls themselves, and the OS
  pickers. Gate on the lane box (folk-upstash-133,
  vocal-mosquito-97487, tree hashes verified identical
  to the lane head before and after formatting): fmt
  clean, clippy `--all-targets -D warnings` clean with
  and without `headless-shots`, 461 tests passed in both
  configurations (1 ignored capture with the feature).
  Still UNVERIFIED: every new live wire path against a
  real linked account (no QR scan in this lane), the
  deep door pages and Back return in a real GPU window,
  and GPU-window compositing.

- Batch 16 channels wire lane (branch
  `feat/gpui-chan16-wire`, base `44d771a`): the
  channels toasts that had a real backend behind them
  are wired whole. The port `Channel` now carries the
  wire facts it was dropping (role, description,
  follower mute, invite code, and the roster chat link
  by JID), so the admin surfaces stand on the true
  standing instead of follower-or-guest, and
  `channel_posts` reads the roster chat's cached
  updates with poll standing, reactions, views, and
  media bytes (the demo model's one standing post in
  demo). Demote admin, transfer ownership, remove
  channel photo, and delete post dispatch the egui
  wire commands (`DemoteChannelAdmin`,
  `TransferChannelOwnership`, `SetChannelPicture`
  with no image, `RevokeChannelUpdate`) and apply only
  on their confirming events, transfer leaving this
  account as admin; failures answer `ActionFailed`.
  Poll voting sends `VoteChannelPoll` keyed on the
  post's server id with the selected option names
  (the egui `apply_vote` ballot), applies
  optimistically, and rolls back on
  `ChannelPollVoteFailed`; a poll whose server id has
  not landed refuses with the still-loading line.
  Share channel copies the invite link built from the
  server invite code, the egui dock's desktop share,
  and invents no link without a code. Pick create
  emoji opens the shell emoji picker over the create
  page and a pick appends to the channel name, the
  egui rule. Open post media opens the gallery viewer
  scoped to the channel's roster chat on that post's
  item when a viewable item stands. Still honestly
  unavailable: LoadMoreDirectory (the backend
  contract carries no channel directory fetch at all
  and the egui panel paints no Find channels surface,
  so the directory stays the honest empty list),
  create and edit channel and report submit (outside
  this lane's named actions), the photo pickers, and
  open post media for a post with no viewable gallery
  item. Gate on the lane box (folk-upstash-135,
  hip-buck-66564, cloned at the lane base, patch
  applied, sha256 of every changed file verified
  identical local and box before and after
  formatting; the box needed pkg-config, fontconfig,
  xcb, and xkbcommon dev packages installed before
  linking): fmt clean, clippy `--all-targets -D
  warnings` clean with and without `headless-shots`,
  463 tests passed in both configurations (1 ignored
  capture with the feature), two of them new demo and
  live wire tests for the channel admin and post
  writes. Still UNVERIFIED: every new live wire path
  against a real linked account (no QR scan in this
  lane), the emoji picker and gallery viewer over the
  channels panel in a real GPU window, and GPU-window
  compositing.
- Batch 16 communities wiring lane (branch
  `feat/gpui-comm16-wire`, base `44d771a`): every
  Communities unavailable toast became a real action
  over new port vocabulary, grounded in the egui
  panels and the backend contract. The port model
  community now carries description, announcement chat,
  joined and joinable subgroups, members, own-admin,
  invite link and link candidates; the live adapter
  derives them from the participating set (replaced
  wholesale on its answer), subgroup and
  linked-participant queries (fetch-once per community,
  latch released on `CommunityQueryFailed`), parent
  member lists (own-admin and candidate roles) and
  parent tags. Wired with dispatch plus settlement
  (`CommunityActionSettled`, the egui rule): create
  community (pending description filed on
  `CommunityCreated`), create subgroup, join subgroup
  (approval-pending notice), link and unlink (refusal
  counts spoken), remove member, member promote and
  demote (parent `GroupParticipants` plus the member
  refresh that settles it), invite fetch and reset (a
  dispatched reset drops the standing link at once),
  deactivate (nothing local until `CommunityDeactivated`,
  subgroups survive unparented, parent chat drops),
  exit community (`LeaveGroup` on the parent,
  optimistic removal restored whole on
  `LeaveGroupFailed`), join by link two-step
  (`FetchGroupInviteInfo` preview, stale answers
  dropped, then `JoinGroupByLink` settled by the
  joined row or `JoinRequestPending`), the announcement
  row opening the parent chat when the roster carries
  it, and the examples link opening the native FAQ
  page. Generic wire `Error` settles the oldest pending
  community action as failed with rollback, since the
  contract reports those failures that way. Demo
  implements the same actions locally (labelled demo
  invite fixture, seeded admin community with members
  and a joinable subgroup); join by link stays live
  only in demo, the egui dialog rule, and the shell now
  passes real `live_mode` and own addresses. Still
  honestly unavailable: the create photo picker (no OS
  picker behind the GPUI shell on any surface) and the
  seeded demo announcement chat (no chat behind that
  row; a demo-created community's announcement opens).
  Gate on the lane box (folk-upstash-134,
  still-drake-30601, changed-file sha256 verified
  identical local versus box before and after
  formatting): fmt clean, clippy `--all-targets
    -D warnings` clean with and without `headless-shots`,
  467 tests passed in both configurations (1 ignored
  capture with the feature). Still UNVERIFIED: every
  live community wire path against a real linked
  account (no QR scan in this lane), member photos and
  detail lines (the port carries neither), and
  GPU-window compositing.
- Labels, broadcast and contact lookup lane (batch 16,
  branch `feat/gpui-labels16-wire`, base `44d771a`):
  labels are port vocabulary whole (`model::Label` with
  chat associations, in the snapshot). The new-chat and
  search label lists and label-chat pages paint from
  `BackendPort::labels`; Edit seeds the editor, Save
  validates the native name rule and writes through
  `save_label`, confirmed Delete and Remove-from-label
  write through `delete_label` / `set_chat_label`. Live
  follows the egui settlement rules: `LabelEdited` and
  `ChatLabelChanged` sync reports file the set, save and
  association toggles dispatch first and apply
  optimistically with snapshot rollback on
  `LabelActionFailed`, delete applies only on
  `LabelDeleted`, failures surface as `ActionFailed`.
  Demo carries labelled label fixtures and applies at
  once. Contact lookup is wired: RunLookup sends the
  wire `LookupContact` / `LookupUsername` (username key
  always `None`, the egui picker rule), ResolveContact
  resolves the picked row's phone, handle or identity,
  and the answers settle the picker state by input
  (not-found, key-required and failed stay distinct)
  or open the resolved chat, deduplicated across the
  person's two address forms. Demo has no directory and
  refuses lookup instead of inventing a not-found
  answer; resolving a demo roster identity opens it.
  Broadcast stays honestly unavailable where the
  platform is: creating, editing, deleting and saving
  broadcast lists have no linked-device backend command
  (the wire refuses sends to a list and drops its
  history), so those actions name that reason and the
  lists page paints its empty state rather than
  invented recipient counts; opening a broadcast roster
  chat that does stand activates it. The search date
  filter also stays unavailable: no date picker surface
  stands in the GPUI modules yet and the egui search
  has no date jump to mirror. Message label
  associations, the business surface's own label
  actions and a store-backed initial label load are
  outside this lane; the live label set fills from
  app-state sync reports. Gate on the lane box
  (folk-upstash-136, fair-jackal-54158, patch sha256
  verified on transfer): fmt clean, clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 466 tests passed in both
  configurations (1 ignored capture with the feature). Still
  UNVERIFIED: every new live wire path against a real
  linked account (no QR scan in this lane), the initial
  label set a real pairing sync replays, and
  GPU-window compositing of the label and lookup
  surfaces.
- Batch 16 media lane (10 Dec 2026, branch
  `feat/gpui-media16-wire`): the media and composer
  unavailable toasts became real actions over new port
  vocabulary (`send_media`, `send_location`,
  `contacts`, `send_contact`, `forward_message`,
  `download_media`, `MediaSaved`) with demo, live and
  wire-exact tests, each following the egui settlement
  rule. Staged attachments stage from the platform
  file picker, conversation drop and composer paste
  into the tray above the composer (caption, remove,
  view-once on a single photo or video) and send
  through the wire `SendMedia`, a GIF as looping
  video; the sticker picker reads the packs on this
  device from the egui layout (`plugin-state/stickers`)
  when it opens, converts a pick to the 512x512 WebP
  and sends it as a sticker, with session favorites
  and recents (the wire carries no favorite write, so
  they never pretend to sync; synced favorites and
  recents by reference stay unwired). Location search
  runs the egui Nominatim query off the UI thread
  (new `ureq` and `serde_json` dependencies, the same
  pair and bounds the egui app carries), a picked
  place drops the pin, and Send location rides
  `SendLocation`. Contacts resolve from direct chats
  whose address is a phone number, alphabetical, the
  number under the name, and send as `SendContact`
  cards; the demo roster carries no numbers, so its
  picker paints the empty state. Forwarding opens the
  native "Forward message to" picker (search, picked
  chips, recent chats, five-chat cap with the native
  limit notice) from the gallery selection and item
  menu, dispatching `ForwardMessage` per pair with no
  optimistic copy live and a filed copy in demo;
  view-once refuses in the egui wording. Download
  dispatches `DownloadMedia` and settles from
  `MediaSaved` ("Saved to <path>") or the failure
  notice; no archived document reference rides the
  port model yet, so a pre-session document answers
  through the backend failure event. Still honestly
  unavailable: the GIF tab (local only by ruling and
  no local GIF source feeds it yet, so it paints its
  empty state), camera capture, and the map tiles
  behind the location pin. Gate on the lane box
  (folk-upstash-137, ethical-lizard-79151, patch
  sha256 verified identical before and after
  formatting): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 465 tests passed in both
  configurations (1 ignored capture with the
  feature), and the headless capture re-ran painted
  (1 passed, 165 s CPU raster). Still UNVERIFIED:
  every new live wire path against a real linked
  account (no QR scan in this lane), the file picker,
  drop and place search in a real GPU window, and
  GPU-window compositing.

- Batch 16 integration (merge-in of the channels,
  communities, labels and media lanes onto `44d771a`):
  the four lanes landed one by one with union
  resolutions where their port vocabulary, event arms
  and parity entries met, the media send's optimistic
  message metadata completed with the channel post
  fields the channels lane added, and the merge
  imports formatted. Gate on the integration box
  (folk-upstash-138, alive-monkfish-57554, cloned at
  the lane base, patch sha256 verified identical
  before applying, system dev packages installed for
  fontconfig, xcb, xkbcommon and wayland): fmt clean,
  clippy `--all-targets -D warnings` clean with and
  without `headless-shots`, 478 tests passed in both
  configurations (1 ignored capture with the
  feature). Still UNVERIFIED: every batch 16 live
  wire path against a real linked account (no QR
  scan in this batch) and GPU-window compositing.

- Batch 17 calls wire lane (branch
  `feat/gpui-calls17-wire`, base `3dbd3a9`): the calls
  unavailable toasts became real actions over new port
  vocabulary (`start_call`, `start_group_call`,
  `accept_call`, `reject_call`, `end_call`, the mute,
  speaker, video and hand toggles,
  `send_call_reaction`, `invite_call_participant`,
  admit and deny waiting, `set_call_approval`,
  `create_call_link`, `preview_call_link`,
  `join_call_link`, `request_call_history`), each
  following the egui settlement rule. Dispatch alone
  paints no stage: an outgoing call adopts from its
  first Ringing phase and a link join from its first
  Connecting, the adoption flags arming only when the
  command actually left; a start the backend refuses
  on the generic error answers `ActionFailed` and
  retires the pending adoption. Conversation and info
  headers, favorites, history call-back, the picker
  and Enter share the one start path (group chats
  ring the group, the Meta AI bot and channel or
  broadcast rows take no call, a second start answers
  the already-in-progress wording). Incoming calls
  take the stage or wait behind it, first waiting
  only; accept, decline and end latch until a phase
  report lands, and a dispatch that never left
  releases the latch. Control flips settle by their
  typed answers (audio state, video state, a roster
  carrying the self hand state, a waiting-room
  snapshot reporting the sent approval, a roster
  carrying the invitee) and roll back only the named
  kind's oldest send on `CallControlFailed` or
  `CallAudioFailed`. The dialpad runs the same
  `LookupContact` check as the new-chat dialpad, its
  three outcomes distinct inline, and a resolution
  opens the chat and starts the voice call. Call
  links create, preview and join through the wire
  commands; the create dialog's approval choice rides
  to the join and applies once the call is Active,
  never at creation; a stale preview failure paints
  nothing and redispatches the newer link the busy
  guard blocked; Share opens the send-link picker and
  Send link via WhatsApp sends the URL as a message.
  Ended calls file their history record from the
  tracked direction, kind, declined flag and duration
  (a link call files none, a declined call is
  incoming never missed, an elsewhere outcome is
  incoming not missed, a waiting offer that ends
  unpresented is missed, and a call that never rang
  here still names itself in a notice). The local
  camera preview frames paint the stage tile. Calls
  stay live only: the demo backend refuses every call
  action and the shell speaks the live-mode wording,
  opening the chat instead on a call tap, never a
  fake call. Still honestly unavailable: remote video
  frames (the wire carries encoded H.264 access units
  and no decoder stands in this crate yet, so the
  participant keeps the avatar tile), participant
  mute and camera standings (the roster snapshot
  carries neither), call history deletion (no backend
  command; the clear stands locally for the session),
  a call history fetch (no wire command exists;
  Retry repaints from the standing history the
  records and archive load filed), and the camera
  disc on Windows, where no camera capture exists.
  Gate on the lane box (folk-upstash-139,
  resolved-emu-61135, cloned at the remote base
  `44d771a`, patch `git diff 44d771a..HEAD` applied
  with sha256 verified identical local and box, then
  formatted files synced back hash-identical): fmt
  clean, clippy `--all-targets -D warnings` clean
  with and without `headless-shots`, 480 tests passed
  in both configurations (1 ignored capture with the
  feature, 2 of them new live wire tests for the call
  dispatch and settlement), and the headless capture
  re-ran painted (1 passed, 69 shots including the
  calls pair). Still UNVERIFIED: every live call wire
  path against a real linked account (no QR scan in
  this lane), the in-call stage, roster, waiting room
  and preview tile in a real GPU window, remote video
  frames, and GPU-window compositing.

- Batch 17 business wire lane (branch
  `feat/gpui-biz17-wire`, base `3dbd3a9`): the business
  tools toasts became real actions over new port
  vocabulary, grounded in the egui business surfaces and
  the backend contract. The port carries the own and
  chat business profiles, the category directory, the
  catalog with collections and product image bytes,
  orders filed from order messages (the token stays in
  the adapter), quick replies, and the verified name.
  Wired with the egui settlement rules: profile and
  hours saves send only the changed delta (name through
  the push-name path, websites deduped and capped with
  extras kept, categories by id, an empty delta closes
  without sending) and settle on
  `OwnBusinessProfileSaved` with a re-read, failures
  speaking in the editor; catalog pages append deduped
  by product id with hidden products kept for the own
  catalog and dropped for a browsed one, collections
  and product images fetch once, retries and load-more
  dispatch their fetches; Add to cart reads the real
  catalog product; orders list from order messages and
  details fetch on open and retry, a tokenless order
  settling failed with its reason; quick replies sync,
  save optimistic with rollback, delete on ack behind
  the confirm dialog; business labels read, save and
  delete through the label port and filter opens the
  label chats page; profile links open through the OS,
  share copies the first website, and every business
  form field takes shell text entry. Demo carries
  labelled demo fixtures and applies at once. Still
  honestly unavailable, each naming its reason: placing
  or accepting an order, catalog item writes, and away
  and greeting saves (no linked-device command stands
  in the contract for any of them), and payments (no
  payments backend; the page keeps its notice card).
  Gate on the lane box (folk-upstash-140,
  fit-stallion-21890, refused to resume, so the gate ran
  on its replacement folk-upstash-140b,
  ready-guppy-53856, cloned at `44d771a`, patch applied,
  sha256 verified on transfer and formatted files
  verified identical local versus box; the box needed
  pkg-config, fontconfig, xcb, xkbcommon, wayland and
  ssl dev packages): fmt clean, clippy `--all-targets
    -D warnings` clean with and without `headless-shots`,
  480 tests passed in both configurations (1 ignored
  capture with the feature), two of them new demo and
  live wire tests for the business reads and writes.
  Still UNVERIFIED: every new live wire path against a
  real linked account (no QR scan in this lane), the
  business pages in a real GPU window, and GPU-window
  compositing.

- Batch 17 status wire lane (10 Dec 2026, branch
  `feat/gpui-status17-wire`, base `3dbd3a9`): the Status
  unavailable toasts became real actions over new port
  vocabulary (`status_contacts`, `status_audience`,
  `fetch_status_privacy`, `set_status_privacy`,
  `post_text_status`, `post_media_status`,
  `delete_status`, `set_status_author_muted`,
  `fetch_status_media`, with `StatusPosted`,
  `StatusPostFailed`, `StatusDeleteFailed`,
  `StatusAudienceChanged`, `StatusAuthorMuteChanged`
  and `StatusChanged` settlements), each following the
  egui settlement rule. The port status update now
  carries its kind whole (text background and font,
  photo, video and voice lengths, typed labels), the
  author address, media bytes, thumbnail, fetch state
  and reaction tallies, and My status paints from
  `own_statuses` instead of an empty list. Photos &
  videos opens the platform file picker as a single
  pick (the egui status picker's shape, a GIF posting
  as a photo), stages the file in the composer with
  its JPEG thumbnail made at preview fidelity, and
  refuses a wrong kind or unreadable file inside the
  composer in the catalog wording. Text and media
  posts dispatch `PostTextStatus` / `PostMediaStatus`
  with the audience the privacy record computes from
  the saved contacts (contacts, except, share-with and
  close friends, the list resolved across address
  forms; an empty audience refuses in the composer's
  no-recipients wording) and settle only on their
  answer events, a failure keeping draft and staged
  file for a retry; the posted media update carries
  its local bytes. Status privacy fetches once per
  session (`FetchStatusPrivacy`, also asked when a
  privacy state lands without the audience keys) and
  writes dispatch first (`SetStatusPrivacy`, cross-post
  flags preserved unless named), the mirror following
  only once the command left. Muting an author sends
  `SetStatusMute` before the session mirror flips, and
  a mute from another device lands through
  `StatusMuteChanged`. Deleting an own status sends
  `DeleteStatus` fanned out to the audience its post
  used and removes nothing until `StatusDeleted`
  confirms it. A shown media status starts its byte
  fetch (`FetchPhoto` / `FetchVideo` addressed to the
  broadcast), a failed fetch re-asks only on the retry
  gesture, and the feed retry also re-asks the privacy
  record beside the list refresh. Demo implements the
  same actions locally with the same events. Still
  honestly unavailable: a status reply's quoted send
  (the port carries no quoted-send vocabulary yet, so
  the viewer keeps its failure note), a staged video's
  poster and probed duration (no demuxer stands behind
  this shell yet, so the post states neither), status
  viewers (no receipt vocabulary feeds the sheet yet),
  and video playback on the viewer stage (the poster
  paints). Gate on the lane box (folk-upstash-144,
  discrete-escargot-08112, cloned at `44d771a`, patch
  gzip sha256 verified on transfer, changed-file
  sha256 verified identical local versus box after
  formatting; folk-upstash-141 would not resume): fmt
  clean, clippy `--all-targets -D warnings` clean with
  and without `headless-shots`, 480 tests passed in
  both configurations (1 ignored capture with the
  feature), two of them new demo and live wire tests
  for the status writes. Still UNVERIFIED: every new
  live wire path against a real linked account (no QR
  scan in this lane), the file picker and composer in
  a real GPU window, and GPU-window compositing.

- Batch 17 channels lane (branch
  `feat/gpui-chan17-wire`, base `3dbd3a9`): the
  remaining channels writes and the picture pickers
  are wired whole over new port vocabulary
  (`create_channel`, `update_channel_info`,
  `set_channel_picture`, `create_channel_poll`,
  `edit_channel_post`, `set_group_picture`,
  `report_chat`) with a `ChannelActionSettled`
  settlement event beside the community one, grounded
  in the egui panels and the backend contract. Create
  channel dispatches `CreateChannel` and files nothing
  until `ChannelCreated` lands the owned channel and
  opens it; a failed create keeps the draft and its
  picture preview for a retry. Edit channel sends the
  form delta as `UpdateChannelInfo` (an untouched
  field keeps its server value) and applies only from
  the refreshed metadata. The picture pickers run the
  platform file dialog (one image, the egui filter
  shape) and the own-profile preparation (limited
  decode, centre square crop, capped at 640, JPEG
  quality 85): the create page disc previews the pick
  and the bytes ride the pending create as
  `SetChannelPicture` once the created channel
  stands, leaving the page mid-flight abandons the
  send, and Change photo sets the open channel's
  picture at once. A confirming picture change drops
  the cached picture so the avatar funnel refetches
  the server's state, never painting the picked bytes
  as server state. Create channel poll dispatches
  `CreateChannelPoll` with no local echo (the poll
  lands through the history page the confirming event
  pulls), and the composer poll builder on a channel
  roster chat routes to the same contract, the egui
  two-contract rule. Edit channel update sends
  `EditChannelUpdate` keyed on the post's protocol
  id, applies optimistically, and rolls back on
  failure; no edit surface stands in the GPUI modules
  yet, so the port write waits for that surface. The
  community create photo previews on its page and
  rides the created settlement as `SetGroupPicture`
  on the parent group; the new group photo circle
  picks and holds the prepared bytes, and their send
  waits for the group create write, which is outside
  this lane. Report chat sends `ReportSpam` over the
  chat's latest incoming message, the egui dock rule,
  and the accepted report names the chat in its
  notice; a chat with nothing reportable refuses in
  the archive's words. Demo implements the same
  writes locally (owned created channel at the head,
  delta edit, standing-post poll and edit, group
  picture filed on the row). Still honestly
  unavailable: LoadMoreDirectory (the contract
  carries no directory fetch), the channel report
  submit (the contract carries no channel report;
  `ReportSpam` names one message and takes no reason
  or details, so the report page keeps its honest
  notice and no submit), and open post media for a
  post with no viewable gallery item. Gate on the
  lane box (folk-upstash-chan17, on-buffalo-50941,
  created after folk-upstash-142 refused to resume,
  cloned at `44d771a`, patch applied, sha256 of the
  patch and of every changed file verified identical
  local and box after formatting): fmt clean, clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 481 tests passed in both
  configurations (1 ignored capture with the
  feature), three of them new demo, live wire-exact
  and picture-preparation tests. Still UNVERIFIED: every
  new live wire path against a real linked account
  (no QR scan in this lane), the picture picker in a
  real GPU window, and GPU-window compositing.

- Batch 17 integration (merge-in of the calls,
  business, status and channels lanes onto the batch
  16 integration head): union resolutions where the
  lanes' port vocabulary, imports, event arms,
  destination hooks and parity entries met, the
  business settlement variants filed inside the port
  event enum, both attach picks (status media and
  picture) standing side by side, and the merge
  imports formatted. Gate on the integration box
  (folk-upstash-138, alive-monkfish-57554, reset to
  the lane base, patch sha256 verified identical
  before applying): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 487 tests passed in both
  configurations (1 ignored capture with the
  feature). Still UNVERIFIED: every batch 17 live
  wire path against a real linked account (no QR
  scan in this batch) and GPU-window compositing.

- Batch 18 search wire lane (branch
  `feat/gpui-search18-wire`, base `f166361`): the date
  filter, broadcast lists and contact list picker
  toasts became real surfaces over new port vocabulary
  (`search_messages_on`, `broadcast_lists`,
  `create_broadcast_list`, `update_broadcast_list`,
  `delete_broadcast_list`, `send_broadcast_message`,
  `privacy_records`, `set_privacy_value`,
  `set_privacy_exceptions`, with `PrivacyChanged` and
  `BroadcastChanged` settlements), grounded in the
  egui search, new-chat and privacy surfaces and the
  backend contract. Search by date opens the native
  calendar sheet over the global panel: Monday-first
  grid, month navigation never past today, future
  days disabled, today ringed, the picked day filled
  and standing as the filter chip with its clear
  disc. Picking narrows the message results to that
  day by the hit's epoch day, and with a blank query
  it reads the day's messages whole, the jump-to-date
  list whose rows jump to the message. The store
  search carries no date parameter, so live narrows
  its bounded hit page by day and a blank-query day
  browse reads this session's cached messages; the
  demo model reads its day whole. Broadcast lists
  paint from the port: live lists are the roster's
  broadcast chats with the recipient count unknown
  and unpainted, never an invented zero, and a list
  opens its chat. The contract carries no broadcast
  create, edit, delete or send, and the backend
  refuses sends addressed to a broadcast list, so
  live writes refuse in the linked-device wording
  with nothing dispatched and no fake sync; the demo
  backend applies create, recipient edit, send and
  delete locally under the same vocabulary, the list
  named after its recipients. The contact list picker
  is the privacy exception editor drilled inside each
  audience page, contacts from the port's picker set
  checked against the standing list: opening it
  writes nothing, a toggle sends the whole new list
  through `SetPrivacyExceptions` (status lists through
  `SetStatusPrivacy`), dispatch first with the mirror
  following once the command left, and a rejected
  edit's `PrivacyState` read-back restores the
  confirmed list from its `{category}_exceptions`
  keys. Plain audiences and the online audience write
  through `SetPrivacy` the same way, and the Privacy
  rows fold from the port records instead of module
  defaults. Gate on the lane box (folk-upstash-144,
  discrete-escargot-08112, resumed; the base is not on
  the remote, so the box reset to its standing
  `44d771a` clone and took the patch `44d771a..HEAD`
  gzip in 48 KB base64 chunks, sha256 verified
  identical local and box before applying, formatted
  files synced back hash-identical): fmt clean
  (`cargo fmt --all -- --check`), clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 490 tests passed in both
  configurations (1 ignored capture with the
  feature), three of them new calendar, demo and live
  wire tests. Still UNVERIFIED: every new live wire
  path against a real linked account (no QR scan in
  this lane), the calendar sheet and picker in a real
  GPU window, a blank-query day browse past the
  session cache, and GPU-window compositing.

- Batch 18 media lane (10 Dec 2026, branch
  `feat/gpui-media18-wire`, base `f166361`): the last
  media unavailable toasts became real actions. The
  GIF tab now reads GIFs already on this device from
  `plugin-state/gifs` (the sticker packs' layout
  family: the folder itself plus one folder deep,
  newest first, rescanned when the picker opens or
  the tab is picked; still local only by ruling, no
  remote provider), a `.gif` file paints as its own
  thumbnail with its loop duration summed from the
  frame delays, clip containers (mp4, webm, mov)
  paint the labelled tile, and a pick sends through
  the port media send as the looping form (wire video
  with gif playback), with session recents. The
  attach Camera row opens the egui capture dialog's
  GPUI twin over the `camera` crate (new gpui-app
  dependency): a worker thread opens the first camera
  at 640x480, posts YUYV frames converted to RGBA at
  most 10 per second through a one-slot channel, the
  shell drains them on a 100 ms timer, Take photo
  writes the latest frame as a PNG into the pasted
  temp directory and stages it above the composer,
  and a camera that cannot open or stops mid-preview
  says so in the dialog with Take photo disabled, so
  a frozen frame never stages as fresh. Sticker sends
  resolve from every entry: sticker ids are now the
  stable path hash (favorites and recents keep naming
  the same file across rescans), and a pick whose
  file left the standing scan rescans once before an
  honest refusal. Opening a gallery item routes by
  kind (`media::open_route`): viewable kinds enter
  the viewer, a document downloads through the port,
  a link opens through the system opener, and
  view-once locates its message in its chat instead
  of painting it. Gate on the lane box
  (folk-upstash-145, free-lobster-30442, patch sha256
  verified identical before applying and after
  formatting; the box disk filled mid-gate and two
  stale clone target directories were removed before
  the rerun): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 493 tests passed in both
  configurations (1 ignored capture with the
  feature), six of them new (open routing, stable
  local ids, GIF mime gating, the local GIF scan,
  GIF duration, YUYV conversion). Still UNVERIFIED:
  the camera dialog against a real device (no camera
  on the gate box; the open, preview and take paths
  compile and follow the egui session, but no frame
  has landed in this shell yet), every new live wire
  path against a real linked account (no QR scan in
  this lane), and GPU-window compositing.

- Batch 18 shell wire lane (branch
  `feat/gpui-shell18-wire`, base `f166361`): the shell,
  settings and Meta AI gaps closed over the standing
  port. The generic unavailable fallbacks (Business,
  Status, Channel, Community, New chat and Search
  action) were audited variant by variant: every
  variant is either settled by its module `apply` or
  named in the shell match, so those arms are
  defensive only and no real action hides behind
  them; the named unavailable toasts that remain name
  their reason (no contract command, no surface, or
  no OS backend). Local settings now persist through
  the port: the port settings carry the granular
  notification switches beside the master and preview
  ones, the shell seeds and syncs them whole, and the
  live adapter loads and writes the slot-local
  settings document (`accounts/gpui/settings.json`,
  never the egui app's document) under the egui key
  names (`theme`, `enter_sends`, `keep_archived`,
  `notify_messages` and family, `notify_preview`),
  merging over unknown keys; account state still
  lands from the wire only. Defaults follow the egui
  loader: keep archived on, notification preview and
  status notifications off. Enter to send is real in
  the composer (Enter breaks the line while it is
  off, mention completion still wins, the send button
  always sends). Theme and about already routed to
  their deep settings pages through
  `Surface::deep_route` and location to the media
  picker; only the lock unlock screen stays generic,
  its rotary PIN dial unsliced, and the shell header
  doc now says so. The Meta AI rail stop already
  opened the roster bot through `is_meta_ai_jid`; the
  conversation header now offers no call actions to
  the bot, channels or broadcasts, the egui header
  rule, instead of buttons that silently refused.
  The update check is real, the egui worker shape:
  the rail entry and Settings > Help > Check for
  updates run a background HTTPS check of the latest
  GitHub release through the shared `core::update`
  parser, a newer release opens the offer dialog
  with its notes and the rail dot, up to date and
  failure answer through the update toast (the
  failure keeps its retry), Later closes the dialog
  while the offer stands, and the Help rows open
  their real pages (WhatsApp Help Center, Privacy
  Policy and legal index, this project's releases
  and issue form; the connect help and terms rows
  likewise). Still honestly unavailable: the update
  download behind a standing offer (no download,
  verify and swap stands in this shell yet; the
  release page opens instead), the silent daily
  auto-check (its last-check stamp has no persisted
  home in this shell yet), a test notification (no
  OS notification posting wired), the audience
  contact list picker, archive, clear and delete
  all chats (no confirm surface stands for the bulk
  writes), and the own-profile, backup, storage and
  account rows the contract has no command for.
  Gate on the lane box (folk-upstash-146,
  settled-sailfish-55387, refused to resume twice
  with a 500, so the gate ran on its replacement
  folk-upstash-146b, good-adder-57448, cloned at
  `f166361`, patch `git diff f166361..HEAD` gzip
  applied with sha256 verified identical local and
  box, formatted files synced back hash-identical;
  the box needed pkg-config, fontconfig, xcb,
  xkbcommon, wayland and ssl dev packages): fmt
  clean, clippy `--all-targets -D warnings` clean
  with and without `headless-shots`, 491 tests
    passed in both configurations (1 ignored capture
  with the feature), four of them new (composer
  Enter rule, header call actions, slot settings
  persistence, update offer comparison). Still
  UNVERIFIED: the update check against the real
  GitHub endpoint from a running window, settings
  persistence across a real relaunch, the Meta AI
  header and the offer dialog in a real GPU window,
  and GPU-window compositing.

- Batch 18 voice lane (voice messages and message
  editing wired): the mic press starts a real cpal
  capture through the new `voice` module (the egui
  recorder ported: 48 kHz mono conversion, pause
  clock, five-minute cap, Ogg/Opus encode at 48 kbps,
  28-bar waveform), hold to record and release to
  send, slide up to lock hands-free, slide left to
  cancel, a plain click locks, and the locked bar
  carries the red dot, timer, level waveform, pause
  and resume, trash cancel and the send disc, the
  egui bar anatomy. `SetRecording` states the take
  and follows pause, ending before the note sends as
  `SendMedia` voice kind with the opus MIME, empty
  caption, no file name, seconds and waveform. The
  voice bubble plays through the ported player
  (decode honors pre-skip and final granule, the
  playhead is output consumption, never a timed
  estimate), fetching bytes over `FetchVoice` when
  they are not held, dispatching `MarkAsPlayed` only
  once playback actually starts, own notes earning no
  receipt, the unplayed dot standing until played,
  and the per-message speed pill cycling 1x, 1.5x
  and 2x while a session stands, with the speed
  shortcuts stepping the wanted note clamped at both
  ends. Message editing arms from the menu or the
  edit-last shortcut for own settled text inside the
  fifteen-minute native window, the composer taking
  the body under an "Editing message" bar, dispatch
  first and optimistic apply with the edited marker
  in the meta line, `EditMessageFailed` restoring the
  previous body and mark, channel updates editing
  through `EditChannelUpdate`. Copy error details
  copies the named entry or the whole bug log bundle
  instead of refusing. Demo records and plays its own
  takes locally and refuses fixture playback in the
  egui test-mode words. Still honestly unavailable:
  view-once voice fetch (refused, never fetched),
  bug bundle export to a file, and waveform seek.
  Gate on the lane box (folk-upstash-voice18,
  golden-ghost-60065, created after folk-upstash-143
  refused to resume twice, cloned at `f166361`, patch
  sha256 verified before applying, formatted files and
  Cargo.lock synced back hash-identical): fmt clean,
  clippy `--all-targets -D warnings` clean with and
  without `headless-shots`, 496 tests passed in both
  configurations (1 ignored capture with the
  feature). Still UNVERIFIED: real microphone and
  speaker devices, the hold and slide gestures and
  nested play-disc clicks in a real GPU window, and
  every new live wire path against a real linked
  account (no QR scan in this lane).

- Batch 18 integration (merge-in of the search,
  media, shell and voice lanes onto the batch 17
  integration head): union resolutions where the
  lanes met, the composer submit taking an edit
  before a broadcast-aware send, the privacy
  audience arms standing beside the update and help
  arms, and the GIF send completed with the voice
  waveform field. Gate on the integration box
  (folk-upstash-138, alive-monkfish-57554, patch
  sha256 verified identical before applying, alsa,
  opus and cmake dev packages installed for the
  voice recorder): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 509 tests passed in both
  configurations (1 ignored capture with the
  feature), every changed file sha256 identical
  local and box after formatting. Still UNVERIFIED:
  every batch 18 live wire path against a real
  linked account (no QR scan in this batch), the
  microphone, speaker and camera devices, and
  GPU-window compositing.

- Batch 19 group lane (branch `feat/gpui-group19-wire`,
  base `48375ff`): group creation and group management
  wired through the port. The new-group flow dispatches
  `CreateGroup` over the picked roster chats, settles on
  the answering group upsert (a wire `Error` settles it
  failed with the draft intact), opens the created group
  and sets the picked picture on it; the demo files the
  group at once. The info dock paints members from the
  port record (wire `FetchGroupMembers` with its
  approval, mode and permission state answers; admin
  badges, member labels and the self row are backend
  facts, never the subtitle split the dock used before),
  and the management rows drill inside the dock: group
  settings (change and remove photo, name and
  description saved through `SetGroupInfo` and applied
  only on `GroupInfoSaved`, add participant from roster
  contacts, approve new members, who can send and who
  can edit radios, and the admin-only permission
  choices), invite link (fetch on open, copy, reset
  dropping the standing link at dispatch), and the
  add-participant picker; member rows carry make/remove
  admin and remove controls for own admins, removal
  behind the egui confirm, and a member with a roster
  chat opens it. Participant writes settle on the
  refreshed member list, per-participant refusals speak
  by name, and every permission standing stays unknown
  until its state answer lands. The demo backend applies
  each write locally over seeded member records. Still
  honestly unavailable: add with shared history and its
  retry, the own member label editor, reported messages
  and membership requests review, the invite QR (the
  link text, copy and reset stand), member search and
  the see-all tail past the 200-row cap, and a group
  description the wire never reported (the dock prints
  the native empty line until this client saves one).
  Gate on the lane box (folk-upstash-147,
  assuring-bull-45029, resumed, reset to the remote
  `gpui` base `48375ff`, patch gzip base64 transferred
  with sha256 verified identical local and box before
  applying, fontconfig, xcb, xkbcommon, wayland, ssl,
  alsa, opus and cmake dev packages installed;
  formatted files synced back hash-identical): fmt
  clean (`cargo fmt --all -- --check`), clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 511 tests passed in both
  configurations (1 ignored capture with the feature),
  two of them new live group create and management
  wire tests. Still UNVERIFIED: every new live wire
  path against a real linked account (no QR scan in
  this lane), the settings and invite pages and member
  controls in a real GPU window, and GPU-window
  compositing.
- Batch 19 status wire lane (10 Dec 2026, branch
  `feat/gpui-status19-wire`, base `48375ff`): the
  status reply, viewers sheet and reaction tallies
  became real over new port vocabulary
  (`reply_to_status`, and `StatusUpdate.viewers`
  carrying `StatusViewer` address and view time),
  grounded in the egui viewer and its receipt rule.
  A reply dispatches `SendText` to the author's
  direct chat quoting the status under the broadcast
  (`QuotedRef.remote_jid`, excerpt capped at 200
  chars), files the `Sending` echo in that chat under
  the minted id, and opens the direct chat when the
  author has no roster row yet; the demo backend
  lands the same echo locally, creating the chat the
  same way, and blank, own or unknown replies refuse
  with the draft kept behind the viewer's failure
  note. Broadcast receipts now file as status view
  signals instead of chat receipts: a read receipt
  names a viewer of an own status (repeat views
  refresh the time, an older replay never moves it
  back, delivered and played carry no signal), and a
  read-self receipt marks the feed status seen so
  opening it sends no second receipt. Other actors'
  reactions on the broadcast tally through a
  per-actor map in actor order (a change replaces, an
  empty emoji clears, my own heart never enters the
  tally), and viewers, actors and tally stand across
  a status redelivery. The viewers sheet resolves
  names from the roster chat or contact, else the
  masked identifier, never the raw address; the demo
  own status carries labelled demo viewers and a
  tally in the same fields. Still honestly
  unavailable: status forward, download or save,
  archive and mentions (the backend contract and the
  egui viewer carry no such command or surface, so
  nothing was invented), a staged video's poster and
  probed duration, and video playback on the viewer
  stage (the poster paints). Gate on the lane box
  (folk-upstash-status19, thorough-manatee-18731,
  created for this lane, cloned at `48375ff`, patch
  gzip sha256 verified on transfer, fontconfig, xkb,
  dbus, cmake and clang dev packages installed on the
  box): fmt clean, clippy `--all-targets -D warnings`
  clean with and without `headless-shots`, 510 tests
    passed in both configurations (1 ignored capture
  with the feature), one of them a new live wire test
  for the quoted reply, viewers and tallies beside
  the extended demo status test, every changed file
  sha256 identical local and box after formatting.
  Still UNVERIFIED: every new live wire path against
  a real linked account (no QR scan in this lane),
  the reply pill and viewers sheet in a real GPU
  window, and GPU-window compositing.
- Batch 19 settings wire lane (archive, clear and
  delete all chats, silent daily update check): the
  chat-history rows now open the shell confirm dialog
  worded with the standing count before touching any
  chat, archiving covering the unarchived list and
  the danger rows covering archived chats too, then
  dispatch one per-chat port verb per chat
  (`set_archived`, `clear_chat`, `delete_chat`) and
  toast the accepted count with any refusal named,
  never claiming a live erasure before its backend
  confirmation event. The update last-check stamp
  and the auto-check opt-out persist in the slot
  settings document under the egui
  `update_last_check` and `update_auto_check` keys,
  the stamp moving only on a completed check; a live
  launch whose stamp is at least a day old runs the
  silent check (no checking or up-to-date toast, no
  offer dialog, a failure resetting to idle
  unstamped), and the Help page carries the
  Automatic checks switch. Gate on the lane box
  (folk-upstash-settings19, curious-gull-26000,
  cloned at `48375ff`, patch sha256 verified before
  applying, formatted files and Cargo.lock synced
  back hash-identical): fmt clean, clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 510 tests passed in both
  configurations (1 ignored capture with the
  feature). Still honestly unavailable: update
  download behind a standing offer, test
  notification OS posting, own-profile and about
  editing surfaces, backup, export chat, manage
  storage, change number, two-step verification,
  account info report, delete account, wallpaper
  photo picker, gradient stop editing, and the app
  lock code change. Still UNVERIFIED: every new
  live wire path against a real linked account (no
  QR scan in this lane) and the silent check against
  the real release endpoint from a GPU window.
- Batch 19 business wire lane (branch
  `feat/gpui-biz19-wire`, base `48375ff`): the
  customer side of business, which the port already
  carried (`business_profile`, catalog and collections
  by chat) but no surface opened. A direct chat's info
  dock now asks for its business profile on open and
  paints the egui dock's business section in its order
  when one answers (category line, the business marker,
  the open/closed status row expanding to the week's
  hours, description, email and website link lines
  opening through the OS, address, and the View catalog
  row); loading paints its line, a failure its retry,
  and a fetched non-business paints no section. View
  catalog opens the business panel browsing that chat
  with `own` false: its profile, catalog with
  collections (hidden products dropped), product
  detail, and a cart scoped to that business, with
  catalog, collections and profile retries, load-more,
  share copying the browsed profile's first website,
  and Message business opening that chat with the
  product named in the draft. The catalog and profile
  backs return to the chat and its dock instead of the
  own tools list, and the tools entry always restands
  on the own business. Demo serves one labelled demo
  shop behind the first direct chat (profile, catalog
  with a hidden item for the browsing filter to drop)
  and an empty landed catalog for other chats. Still
  honestly unavailable, each naming its reason:
  placing or accepting an order, catalog item writes,
  away and greeting saves, saving the business as a
  contact, and payments (no linked-device command
  stands in the backend contract for any of them).
  Gate on the lane box (folk-upstash-biz19,
  trusty-raven-09924, created for this lane, cloned at
  `48375ff`, patch gzip sha256 verified before
  applying, formatted files synced back
  hash-identical; the box needed alsa, opus, cmake,
  fontconfig, xcb, xkbcommon with its x11 part,
  wayland and ssl dev packages): fmt clean, clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 509 tests passed in both
  configurations (1 ignored capture with the feature).
  Still UNVERIFIED: every chat business live wire path
  against a real linked account (no QR scan in this
  lane), the dock business section and browsed catalog
  in a real GPU window, and GPU-window compositing.
- Batch 19 integration (merge-in of the group, status,
  settings and business lanes onto the batch 18
  integration head `48375ff`): union resolutions where
  the lanes met, the group member and photo confirm
  arms standing beside the all-chats sweep arms, the
  group and business dock sections and actions sharing
  one info dock, the drawer open asking for group info
  on a group and the business profile on a direct chat,
  and the group dock actions cloned into their click
  closures now that the business link action dropped
  `Copy` from the info action. Gate on the integration
  box (folk-upstash-59, obliging-salmon-73968, cloned
  at `48375ff`, patch gzip sha256 verified identical
  before applying, the dev packages already standing
  on the box): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 513 tests passed in both
  configurations (1 ignored capture with the feature),
  every changed file sha256 identical local and box.
  Still UNVERIFIED: every batch 19 live wire path
  against a real linked account (no QR scan in this
  batch) and GPU-window compositing.
- Batch 20 group lane (branch `feat/gpui-group20-wire`,
  base `4c2027f`): the batch 19 group remainder, all
  of it backed by real backend commands, so nothing
  stayed invented. Membership requests review drills
  inside the dock under approval (Review fetch,
  approve and reject per request settled by the
  refreshed `JoinRequests` list, an approval then
  refreshing the member list; requester labels resolve
  from the roster or mask, never the raw address).
  The invite page paints the fetched link as a QR
  encoded locally through the connect encoder (the
  egui 208 pt measure, quiet zone and centre disc)
  over its text, copy and reset. Member search
  toggles from the member header and filters name,
  member label and the self row's "You", and the
  200-row cap gains its See all (N more) tail lifting
  the cap in place, rows keeping their full-list
  index for their actions. The own member label
  editor stands in group settings and under the
  member list from the self row's Add member tag
  action, saving only a changed draft through
  `SetOwnMemberLabel` and applying only on its
  answer, with `MemberLabelChanged` following other
  devices. Add participant gains the Share recent
  messages switch: on, the add rides
  `AddGroupParticipantsWithHistory` over the newest
  100 loaded text records, the outcome speaking its
  added, refused and shared parts apart, and a
  retryable failure standing on the record with the
  Retry sharing button resuming it through
  `RetryGroupHistoryShare`. Reported messages drill
  inside the dock for admins (fetch-once on open,
  archived snippet or the not-on-device line,
  reporters resolved to labels, failure line with
  retry), and a group message gains Report to admins
  in its menu only where the group allows admin
  reports, behind the egui confirm and settled by
  its answer pair. The demo backend seeds the first
  group with approval, two pending requests and one
  reported message in the same fields, and applies
  each write locally. Still honestly unavailable: a
  group description the wire never reported (the
  dock prints the native empty line until this
  client saves one), and history records past the
  loaded message cache (mentions ride empty, the
  cache carrying none). Gate on the lane box
  (folk-upstash-147, assuring-bull-45029, resumed,
  cloned at the remote `gpui` base `4c2027f`, patch
  gzip sha256 verified identical local and box
  before applying, the dev packages already standing
  on the box, formatted files synced back
  hash-identical): fmt clean (`cargo fmt --all --
  --check`), clippy `--all-targets -D warnings`
  clean with and without `headless-shots`, 514 tests
    passed in both configurations (1 ignored capture
  with the feature), one of them a new live wire
  test for requests, reported, label and history
  beside the extended demo group test. Still
  UNVERIFIED: every new live wire path against a
  real linked account (no QR scan in this lane), the
  review and reported pages, member search and the
  invite QR in a real GPU window, and GPU-window
  compositing.
- Batch 20 profile wire lane (branch
  `feat/gpui-profile20-wire`, base `4c2027f`): the
  own-profile editor the settings port already carried
  (`update_settings` sending `UpdateOwnProfile`) but no
  surface opened. Settings drills to a Profile page in
  the egui Edit profile anatomy (avatar disc with camera
  badge, About, Name, reserved username, Phone), opened
  from the root profile block, the Account name and
  About rows, the account menu and the profile shortcut,
  asking a fresh `FetchOwnProfile` read-back on open.
  Name and About edit inline per field with the native
  hint and the 50-character About counter; the photo
  picks through the platform dialog, prepares the square
  JPEG and saves at once; the phone row copies. A save
  dispatches through the port and stands saving until
  the backend settles it: the live adapter holds the
  confirmed values (no optimistic rename), settles
  success only on a read-back carrying the saved fields
  (a stale fetch answer settles nothing), settles
  failure on `OwnProfileSaveFailed` or a lost session
  with the draft kept whole for a retry, and refuses a
  second save in flight; the demo backend applies
  locally and settles at once. The business name save
  rides the same settlement instead of closing on
  dispatch. The reserved username now lands in settings
  from the read-back and displays read-only: no username
  edit command stands in the backend contract, and the
  row says editing is unavailable instead of offering a
  pencil. Gate on the lane box
  (folk-upstash-profile20, modest-sparrow-39169, created
  for this lane, cloned at `4c2027f`, patch gzip sha256
  verified on transfer, the dev packages installed on
  the box): fmt clean, clippy `--all-targets -D
  warnings` clean with and without `headless-shots`,
  515 tests passed in both configurations (1 ignored
  capture with the feature), two of them new (the live
  settle proof and the editor validation), formatted
  files synced back hash-identical. Still UNVERIFIED:
  every own-profile live wire path against a real linked
  account (no QR scan in this lane), the Profile page in
  a real GPU window, and GPU-window compositing.
- Batch 20 app lock lane (branch
  `feat/gpui-lock20-wire`, base `4c2027f`): app lock
  tuntas. The unlock screen is no longer the generic
  slicing: `app_lock` paints the egui rotary PIN dial
  (digits on a ticked ring in reading order from the
  top, lock mark at the centre, PIN progress as arc
  segments growing past the minimum, Clear and
  backspace under the dial), the password fallback
  with show and hide, the reserved wrong-code line
  with its attempt count, and the honest local-gate
  note. No fingerprint or OS row paints: no biometric
  backend stands in this build. The gate takes the
  whole window at launch when app lock is enabled
  with a verifier and on Lock now from settings and
  the account menu; behind it the backend poll halts
  and no overlay paints. There is no idle timer,
  matching egui. Setup runs on the same dial:
  create and confirm, change behind a verify-current
  stage, disable behind the standing code (the code
  itself stays for locked chats), mismatch and
  wrong-code errors inline, cancel wiping every
  entry. The verifier is core `LockCode` (random
  salt, iterated SHA-256, constant-time compare);
  only `lock_salt`, `lock_hash` and
  `app_lock_enabled` persist in the slot settings
  document, never the code, and enabled with no
  verifier loads as no gate. Entries wipe on submit,
  mode switch and cancel, and debug output is
  redacted. Chat lock closed its remaining gap:
  `Chat.locked` rides the model, locked chats leave
  every ordinary list, the port gained `set_locked`
  (demo applies locally, live sends the wire Lock
  and Unlock actions and adopts `LockChanged`), the
  info dock toggle goes through the port with a
  create-code prompt first when no code stands, and
  opening a locked chat from settings runs the
  folder gate (cancel paints there, never on the
  app gate). Gate on the lane box
  (folk-upstash-lock20, pet-shad-14073, created for
  this lane, cloned at `4c2027f`, patch gzip sha256
  verified before applying, formatted files and
  Cargo.lock synced back hash-identical; the box
  needed pkg-config, fontconfig, xcb, xkbcommon with
  its x11 part, wayland, ssl, alsa, opus and cmake
  dev packages): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 516 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both). Still
  UNVERIFIED: the gate and dial in a real GPU
  window (brand texture at the dial centre, shake
  on a wrong code, and focus order have no GPUI
  counterpart yet), the live chat-lock wire path
  against a real linked account (no QR scan in this
  lane), and lock behaviour across a real relaunch
  with a stored verifier.
- Batch 20 notify wire lane (branch
  `feat/gpui-notify20-wire`, base `4c2027f`): OS
  notification posting is real, through notify-rust, the
  egui shell's own poster (same crate and major line),
  because the GPUI system-notification value carries no
  sound or icon and the sound switch must stay real; the
  platform planner's unused system-notification
  conversion is gone. A live incoming message queues in
  the shell drain and posts through the planner, honoring
  the persisted master, messages, groups, sound and
  preview switches (preview off means no message text
  leaves the app, a view-once caption never rides, a
  locked chat stays generic), per-chat mute, block,
  archive with the mention exception, and the focused
  open chat (window activation now feeds the shell).
  History never queues: the live adapter stamps the
  connect second and marks catch-up on the message event,
  with the wire's mentioned JIDs against the account's
  own. An adopted incoming call in a background window
  posts through the Calls switch with the same mute,
  block, lock and preview discipline. The Settings test
  notification row posts for real, sound switch riding,
  category switches not gating the explicit test. Gate on
  the lane box (folk-upstash-notify20, blessed-koi-68537,
  created for this lane, cloned at `4c2027f`, patch gzip
  sha256 verified before applying, formatted diff synced
  back hash-identical, box paused after; the box needed
  pkg-config, fontconfig, xcb, xkbcommon with its x11
  part, wayland, ssl, alsa, opus and cmake dev
  packages): fmt clean, clippy `--all-targets
    -D warnings` clean with and without `headless-shots`,
  513 tests passed in both configurations (1 ignored
  capture with the feature). Still honestly unwired:
  status-post OS popups (the status event conflates new
  posts with media and seen updates, so no honest
  new-post signal stands yet), tray residence (the egui
  backends are ksni on Linux and tray-icon on Windows
  and macOS behind a close-hide shell the GPUI window
  does not have yet; the platform tray state machine
  stands, no backend renders it), and autostart
  registration (the entry text and reconcile state stand
  in the platform module, but no switch, persisted
  setting or OS registration writes yet). Still
  UNVERIFIED: a real popup on a desktop with a
  notification daemon, the sound and Linux themed icon
  on that desktop, and every live wire path against a
  real linked account (no QR scan in this lane).
- Batch 20 integration (merge-in of the group,
  profile, lock and notify lanes onto the batch 19
  integration head `4c2027f`): union resolutions where
  the lanes met, every lane entry standing in this
  file, the profile editor and app lock actions
  sharing one settings dispatch, and one semantic
  seam the textual merges could not see: the lock
  lane retired the shell `locked_chats` set for the
  model `chat.locked` flag while the notify lane
  still read the set, so the message and call
  notification gates now read the flag from the
  chat they already fetched, keeping the locked
  chat generic in every popup. Gate on the
  integration box (folk-upstash-59,
  obliging-salmon-73968, cloned at the remote
  `gpui` base `4c2027f`, patch gzip sha256 verified
  identical local and box before applying, the dev
  packages already standing on the box): fmt clean,
  clippy `--all-targets -D warnings` clean with and
  without `headless-shots`, 519 tests passed in
  both configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both), every
  changed file sha256 identical local and box.
  Still UNVERIFIED: every batch 20 live wire path
  against a real linked account (no QR scan in this
  batch), a real OS notification popup on a desktop
  with a notification daemon, the lock gate and
  profile editor in a real GPU window, and
  GPU-window compositing.
- Batch 21 storage wire lane (branch
  `feat/gpui-storage21-wire`, base `b2ba6e4`): the
  Storage and data page measures real files instead
  of standing unavailable. A new storage module
  accounts the slot archive (`archive.db` with its
  sidecars) as Chats, everything else in the slot as
  Other, and the two shared media folders the backend
  writes (`downloads`, `video-cache`) as Downloads
  and Cached videos, disclosing on the page that the
  shared folders include other accounts on the
  device. The port gained `storage_report`,
  `clear_storage`, `clear_chat_media` and
  `chat_name_for_user_part`; the demo backend answers
  `None` and refuses clears, so no figure is invented
  without files. The live backend measures through
  roots the host attaches beside the settings file.
  Manage storage drills inside the page: clear cached
  videos and clear downloads under their own confirms
  worded with the measured size, then per-chat media
  rows largest first, grouped by the download stem
  user part under the backend boundary rule (the id
  segment carries no dash, so a longer chat is never
  swept by a shorter prefix), names resolved from
  standing chats and the bare part painted when none
  resolves. Clearing removes regular files directly
  inside a media folder only; symlinks and
  subdirectories stay, the archive and session store
  are never touched here, and the report re-measures
  after every clear. The report is taken when a
  storage page opens, never per frame. Media
  auto-download now stands for photos only, the one
  kind this shell fetches on its own: the choice
  persists in the slot settings document
  (`auto_download_photos`), seeds and syncs through
  the shell, and Never stops the automatic photo
  fetch so bubbles keep their thumbnails; voice
  notes, videos and documents fetch on the tap that
  plays or saves them, and the page says desktop
  cannot tell Wi-Fi from mobile data, so both
  allowing choices download. The backup and chat
  history pages gained honesty prose (no backup
  create or restore yet, no chat export yet). Gate
  on the lane box (folk-upstash-storage21b,
  quiet-honeybee-25136, large, created for this lane
  after the first lane box filled its 10 GB disk
  mid-gate, cloned at `b2ba6e4`, patch gzip sha256
  verified identical local and box before applying;
  the box needed pkg-config, fontconfig, xcb,
  xkbcommon with its x11 part, wayland, ssl, alsa,
  opus and cmake dev packages): fmt clean, clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 524 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both). Still
  UNVERIFIED: measuring and clearing against a real
  linked account's folders on a desktop (no QR scan
  in this lane), the manage page and clear confirms
  in a real GPU window, and auto-download Never
  against live photo traffic.
- Batch 21 status wire lane (branch
  `feat/gpui-status21-wire`, base `b2ba6e4`): the
  status-post OS popup the notify lane left unwired
  is real. The live adapter separates a genuinely
  new post where the held set and the connect stamp
  stand: a wire `StatusReceived` for an id the feed
  does not hold raises the port `StatusReceived`
  with `live` false for catch-up stamped before
  this connection, while a redelivery, media bytes
  landing and a seen receipt ride their own events
  and own posts never raise it. The shell queues
  the live ones and posts through the master and
  Status switches, the author's status mute and
  block gating the popup, preview off keeping the
  caption inside the app, and a locked author chat
  or the standing app gate naming nobody; an
  unresolved author address never titles a popup.
  The About row now opens its dialog in the egui
  anatomy (emoji button and grid, the thought field
  with its 50-character counter, the visibility row
  drilling to Privacy on the About audience, the
  duration dropdown with its until line, the preset
  thoughts, the confirm check): the emoji and
  duration ride the About save on `UpdateOwnProfile`
  (an emoji or duration change alone carries the
  standing text), settle only with the read-back
  that confirms the text, persist in the slot
  settings document under the egui
  `my_about_emoji` / `my_about_expiry_secs` keys,
  and a refused save keeps the whole draft for its
  retry while rows paint the confirmed pair. A
  staged status video's duration probes from its
  ISO-BMFF movie header (`mvhd` in `moov`, version
  0 and 1, rounded like the egui demuxer probe);
  another container states no duration and the
  poster still needs the egui decoder this shell
  does not carry, so a video posts without a
  thumbnail, never a fabricated one. Gate on the
  lane box (folk-upstash-status21,
  humble-falcon-74442, cloned at `b2ba6e4`, patch
  gzip sha256 verified identical local and box
  before applying, every changed file sha256
  identical local and box after formatting): fmt
  clean, clippy `--all-targets -D warnings` clean
  with and without `headless-shots`, 522 tests
    passed in both configurations (1 ignored capture
  with the feature, 2 ignored doc tests in both),
  three of them new (the new-post signal
  separation, the About emoji and duration
  settlement, the movie-header probe). Still
  UNVERIFIED: every new live wire path against a
  real linked account (no QR scan in this lane), a
  real status popup on a desktop with a
  notification daemon, the About dialog in a real
  GPU window, a staged video in a container other
  than MP4 or MOV, and GPU-window compositing.
- Batch 21 update wire lane (branch
  `feat/gpui-update21-wire`, base `b2ba6e4`): the
  update download behind a standing offer is real,
  the egui updater ported into a new `update` module
  over the shared `core::update` logic. Update now
  selects this platform's asset plus `SHA256SUMS`
  and `SHA256SUMS.sig` before any byte moves, so a
  release with no asset, no checksums or no
  signature fails the offer typed instead of
  mid-download; the worker verifies the signature
  against the release key before trusting the
  checksums, streams the asset with its declared
  size enforced and byte progress folded into the
  toast percent, verifies the hash (a mismatch
  deletes the staged file and touches nothing),
  then swaps the binary in place, or stages the
  verified Windows installer without swapping it
  in. Ready stands only with the staged launch
  target in hand, its primary restarts into the
  swapped binary or launches the installer and
  exits, and a launch failure says which of the two
  states it is in instead of claiming an install.
  A system package copy never replaces itself: the
  offer primary opens the release page, the dialog
  says so, and the worker re-checks the install
  kind itself. The check worker moved into the same
  module and its failures now keep their kind
  (network, bad release data, untrusted asset,
  checksum, bad checksum file, signature, no asset,
  size, system package, io, worker stopped) end to
  end instead of collapsing into network. Startup
  retires a previous swap's `.old` backup, and an
  `APPIMAGE` path is only trusted when it proves it
  is this app's own image. Both workers run behind
  the egui panic guard, so a worker panic reports
  worker stopped instead of stranding its phase.
  Gate on the lane box
  (folk-upstash-update21, famous-elk-43070, cloned
  at `b2ba6e4`, every changed file sha256 identical
  local and box, box paused after): fmt clean,
  clippy `--all-targets -D warnings` exit 0 with
  and without `headless-shots`, 525 tests passed in
  both configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both), six of
  them new in the update module (plan selection and
  unverifiable-release refusals, verified swap,
  checksum mismatch deletion, installer staged
  never swapped, unparseable own version, worker
  panic guard). Still
  UNVERIFIED: a real download from a published
  GitHub release, the swap and restart of a real
  installed binary, the Windows installer launch,
  system package and AppImage classification on
  real installs, and the offer dialog and progress
  toast in a real GPU window.
- Batch 21 tray wire lane (branch
  `feat/gpui-tray21-wire`, base `b2ba6e4`): the Linux
  tray backend is real, ksni over D-Bus, the egui
  shell's own crate and major line, with genuine
  hosting read as the conjunction of watcher
  registration and a registered StatusNotifierHost
  (polled with a deadline, any failure reads as no
  host). The icon carries the unread title, a click
  and the Open menu pick raise the window through
  gpui-ce `activate_window`, Quit quits, and the
  menu labels follow the interface language. Start
  at login writes the OS entry for real: the Linux
  XDG autostart file and the macOS LaunchAgent
  plist, compare-first and atomic, reconciled
  silently at launch and written before the setting
  persists on a switch flip, with rollback when the
  save fails. Both switches stand on the Help page
  with the project rows, persisted in the slot
  settings document, tray on and autostart off by
  default like egui. A clicked OS notification now
  raises the window and opens its chat, never past
  the app gate. Close-to-tray residence is honestly
  off: gpui-ce 0.2.2, read in the pinned registry
  source, offers `activate_window`,
  `minimize_window` and `on_window_should_close`
  but no window hide, show or visibility method,
  and the Linux platform's `App::hide` is a logged
  no-op, so closing the window quits even while
  the tray icon stands and the settings caption
  says so instead of promising a hide this build
  cannot perform. Minimizing is never used as a
  substitute. The platform tray state machine
  stands as the model for the day gpui-ce grows a
  hide API. Windows and macOS tray rendering (the
  egui tray-icon backends) and the Windows Run-key
  autostart write are not ported: those platforms
  compile an honest stub, `hosted()` stays false,
  and the autostart switch reverts on an
  unsupported error instead of claiming a
  registration that never landed. Gate on the lane
  box (folk-upstash-tray21, hopeful-civet-32024,
  created for this lane, cloned at `b2ba6e4`, patch
  gzip sha256 verified identical local and box
  before applying, formatted files synced back
  hash-identical; the box needed pkg-config,
  fontconfig, xcb, xkbcommon with its x11 part,
  wayland, ssl, alsa, opus, cmake and dbus dev
  packages): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 522 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both), and the
  68-shot headless capture run painted every
  surface. Still UNVERIFIED: a real tray icon on a
  desktop with a StatusNotifier host, Open and Quit
  from that icon, autostart across a real relogin,
  a notification click on a real desktop, and
  every Windows and macOS path, which no Linux
  aarch64 gate can compile or prove.
- Batch 21 integration (merge-in of the storage,
  status, update and tray lanes onto the batch 20
  integration head `b2ba6e4`): union resolutions
  where the lanes met (the settings document read
  and write keeping both the auto-download Photos
  value and the About emoji and duration, the
  settings seed and sync keeping both the storage
  download choice and the tray and autostart
  switches, every lane entry standing in this
  file), and two semantic seams the textual merges
  could not see. The status lane posted its popup
  through the plain notification wrapper while the
  tray lane gave message popups a click target, so
  an unlocked status popup now opens the author's
  chat on click and a locked or app-gated one still
  names nobody and opens nothing; the click drain
  holds the app gate either way. The tray lane made
  the local settings persist return its failure so
  the autostart switch can roll the OS entry back,
  while the status lane's About settlement ignored
  that result, so the settlement persist now stands
  explicitly best effort like the egui persist, the
  save already settled on the wire. The four lanes'
  settings actions (storage report and clears, the
  About dialog set, update check, autostart and
  tray residence) all stand in the one settings
  dispatch, and `should_notify_status` takes its
  four arguments at every caller. The tray rows'
  catalog strings stand copied from the egui locale
  files while the settings page paints its English
  literals like every neighbouring row, and the
  painted tray caption keeps the honest
  closing-quits wording. Gate on the integration
  box (folk-upstash-59, obliging-salmon-73968,
  resumed, reset to the remote `gpui` base
  `b2ba6e4`, patch gzip sha256 verified identical
  local and box before applying, every changed
  file sha256 identical local and box, the dev
  packages including dbus already standing on the
  box): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 536 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both), and the
  69-shot headless capture run painted every
  surface. Still UNVERIFIED: every batch 21 live
  wire path against a real linked account (no QR
  scan in this batch), a real status popup, tray
  icon, notification click and autostart relogin
  on a real desktop, a real self-update download
  and restart from a published release, Windows
  and macOS tray rendering and the Windows Run-key
  autostart write (honest stubs, not ported),
  close-to-tray residence (gpui-ce 0.2.2 has no
  window hide API, closing quits), and GPU-window
  compositing.
- Batch 22 account wire lane (branch
  `feat/gpui-account22-wire`, base `2ddc8b4`): the
  account remainder audited against the backend
  contract first. No two-step verification, change
  number, request account info, delete account,
  backup or export chat command stands in
  `BackendCommand`, and the egui shell carries no
  such page either (export chat left with the other
  composite actions), so those rows stay honestly
  unavailable with the specific reason and the
  primary-phone guidance WhatsApp itself gives for
  them, never a fabricated success. The two-step row
  no longer paints a standing Off nothing read back;
  it carries the native extra-layer line. The app
  lock code change the batch 19 list still named was
  already wired in batch 20. What could wire
  honestly end to end did: the gradient stops edit
  inline in the profile field anatomy (live swatch,
  hex validation refusing anything but six digits,
  draft kept with its error), the whole custom theme
  choice persists in the slot settings document
  under the egui `custom_theme` key and seeds back
  on launch, and the shell overlays its accent (the
  gradient midpoint while the gradient stands, the
  core rule), badge, active chip and radius ladder
  on the native tokens while enabled, disabled
  painting native exactly. The chat wallpaper is
  real: the swatch choices and a picked photo (the
  platform picture picker, aspect kept, long side
  capped at 1920, JPEG) persist beside the session,
  the photo bytes in `wallpaper.jpg` beside the slot
  document and removed when the choice leaves it, a
  missing photo file resting back on the native
  ground; the conversation paints the choice as its
  chat ground and the photo cover-fit behind the
  message stream, and the wallpaper page preview
  paints the same layering. Gate on the lane box
  (folk-upstash-account22, calm-grubworm-94821,
  created for this lane, cloned at `2ddc8b4`, patch
  gzip sha256 verified identical local and box
  before applying, formatted files synced back
  hash-identical; the box needed pkg-config,
  fontconfig, xcb, xkbcommon with its x11 part,
  wayland, ssl, alsa, opus, cmake and dbus dev
  packages): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 538 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both), two of
  them new (gradient hex parsing, wallpaper key
  round trip; the slot document round trip now also
  covers the custom theme and wallpaper photo), and
  the 69-shot headless capture run painted every
  surface. Still UNVERIFIED: every account row
  against a real linked account (no QR scan in this
  lane, and no backend command exists to verify),
  the gradient editor and wallpaper photo in a real
  GPU window (the capture harness has no wallpaper
  or custom theme scene, so no before and after
  pair stands for them), a picked photo across a
  real relaunch, and GPU-window compositing.
- Batch 22 status wire lane (branch
  `feat/gpui-status22-wire`, base `2ddc8b4`): the
  status viewer menu carries forward and download
  beside mute or delete. Both ride the ordinary wire
  commands addressed to the broadcast
  (`ForwardMessage`, `DownloadMedia`), which the
  backend serves from the session protocol cache a
  received status enters before its feed branch, so
  a status received this session forwards and saves
  for real, dispatch only with no optimistic copy,
  the forward landing from its own upsert and the
  save answering `MediaSaved` or the backend's
  failure words. A history-synced status the cache
  never held answers that same honest refusal: the
  download contract carries no photo or video
  re-download reference the way the display fetches
  do, so nothing is fabricated for it. Forward
  opens the standing forward picker over the one
  status (the viewer run holds while the picker
  stands, the menu pause rule carried over);
  download stands on photo and video rows only and
  a text or voice status refuses before dispatch.
  The demo backend files the forwarded copy locally
  and refuses the save in the session wording, its
  message download's rule. Still honestly
  unavailable, each for a named contract gap: status
  archive (no archive command, field or store for a
  status anywhere in the backend), status mentions
  (`LiveStatus` carries no mention set and the post
  commands take none; the status-mention notify
  payload is a separate message kind with no send
  path in the backend), and video playback on the
  viewer stage (the poster paints; the egui decoder
  is its MP4 demuxer and OpenH264 session living
  crate-private in the app crate with the Symphonia
  AAC half, this crate carries neither dependency,
  and the live routing discards the fetched video
  path and bytes today, so playback waits on
  extracting that stack for both shells rather than
  a faked player). Gate on the lane box
  (folk-upstash-status22, noted-dassie-85286,
  created for this lane, cloned at `2ddc8b4`, patch
  gzip sha256 verified identical local and box
  before applying, every changed file sha256
  identical local and box after formatting, the
  fontconfig, xcb, xkbcommon, wayland, ssl, alsa,
  opus, cmake and dbus dev packages installed on
  the box): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 537 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both), one of
  them new for the demo forward and download
  refusals beside the extended live dispatch,
  picker and viewer-menu tests. Still UNVERIFIED:
  every new live wire path against a real linked
  account (no QR scan in this lane), a forward or
  save of a history-synced status settling through
  the backend refusal on a real session, the viewer
  menu rows and picker-over-viewer in a real GPU
  window (no headless harness scene paints the open
  viewer menu, so no before and after shot stands),
  and GPU-window compositing.
- Batch 22 voice lane (branch `feat/gpui-voice22-wire`,
  base `2ddc8b4`): the batch 18 voice leftovers wired.
  The waveform is the scrubber, the egui strip: a press
  seeks to the pointer fraction of the painted bars and
  a drag with the button held keeps seeking, a loaded
  note moving its real playhead in the engine with its
  playing or paused state kept, any other note beginning
  at the sought position with the seek parked while its
  bytes fetch and applied when its player is created.
  The play disc, speed pill and waveform click no longer
  fall through to the bubble message menu. Bug bundle
  export writes the real file: the same scrubbed
  markdown bundle the copy action now carries (header
  counts, fingerprint, kind, severity, state,
  occurrences and sighting window per issue, identifiers
  and secrets masked) lands owner-only at
  `bug-reports/whatnext-bug-bundle-{stamp}.md` under the
  data dir, the egui directory and name, with the
  exported file named in the toast or the failure stated.
  View-once voice stays sealed, honestly: a linked
  device is never served view-once content, so the
  bubble paints the egui special row instead of a player
  and no play, seek or fetch is offered; the shell
  refuses the gesture with the specific phone wording
  without dispatching or playing held bytes, and bytes
  that arrive anyway are dropped unread at the live
  adapter and again in the shell, never cached or
  persisted. Gate on the lane box (folk-upstash-voice22,
  literate-alien-37256, created for this lane, cloned at
  `2ddc8b4`, patch gzip sha256 verified identical local
  and box before applying, formatted files synced back
  sha256 identical, pkg-config, fontconfig, xcb,
  xkbcommon with x11, wayland, ssl, alsa, opus, cmake
  and dbus dev packages installed): fmt clean, clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 538 tests passed in both
  configurations (1 ignored capture with the feature,
  2 ignored doc tests in both), two of them new (seek
  fraction clamping, scrubbed bundle export to a real
  owner-only file). Still UNVERIFIED: the waveform
  press and drag, the nested disc and pill clicks and
  the view-once special row in a real GPU window (no
  voice scene stands in the headless shot harness, so
  no before and after pair exists for this lane), real
  microphone and speaker devices, a bug bundle export
  from the running window, and every live wire path
  against a real linked account (no QR scan in this
  lane).
- Batch 22 desktop lane (branch
  `feat/gpui-desktop22-wire`, base `2ddc8b4`): desktop
  install and deep links, the unported half of the tray
  checkbox. The scheme is the egui shell's own
  `whatNext://` with its two payloads, `chat/<jid>` and
  `join/<code>` (a bare `https://chat.whatsapp.com/`
  invite parses as the join payload; `wa.me` and
  `whatsapp://` are not handled, as in egui); the parser
  and held-link state already stood in `platform.rs`.
  Delivery per OS, read in the pinned gpui-ce 0.2.2
  sources on the lane box: the Linux and Windows
  platforms store the `Application::on_open_urls`
  callback and never invoke it and answer
  `register_url_scheme` unimplemented, so there the OS
  launches a second process with the URL as one argv
  element, `main` captures it before the single-instance
  lock, and a held lock forwards the validated link
  through the link inbox (atomic file, eight files and
  16 KiB per drain, oversize and non-UTF-8 dropped) to
  the running app, which re-validates, holds until
  linked and past the app gate, then opens the roster
  chat at that JID (never past the locked folder) or
  pre-fills the join dialog; nothing sends or joins by
  itself. The lock and inbox live in this binary's
  account slot (`accounts/gpui/`), apart from the egui
  app's, because the two own separate session stores.
  Linux registration and install are real: a live launch
  self-installs the user desktop entry (`Exec` at the
  running binary with `%u`, `MimeType=
  x-scheme-handler/whatNext`, `Icon` and
  `StartupWMClass` at `whatNext`) and the eight plate
  icons with their set marker, compare-first and
  atomic, the egui self-install; whichever binary
  launched last owns the shared entry, the autostart
  rule. Windows registration writes the per-user
  `Software\Classes\whatNext` protocol keys on launch,
  the egui write copied whole, with the open command
  text unit-tested on Linux. macOS delivery is
  gpui-ce's own: `Application::on_open_urls` queues into
  the same drain and `App::register_url_scheme` sets
  the default handler for a bundled app, beside the
  bundle's `CFBundleURLTypes` declaration; the egui
  `macos-url` Apple Event handler is not reused,
  because gpui-ce's delegate already owns that
  delivery. Gate on the lane box
  (folk-upstash-desktop22, gentle-elk-06451, created
  for this lane, cloned at `2ddc8b4`, patch gzip sha256
  verified identical local and box before applying,
  every changed file sha256 identical local and box
  after formatting, dev packages including dbus
  installed with sudo): fmt clean, clippy
  `--all-targets -D warnings` clean with and without
  `headless-shots`, 543 tests passed in both
  configurations (536 before, 7 new; 1 ignored capture
  with the feature, 2 ignored doc tests in both). The
  built binary proved the Linux halves end to end on
  the box: with the slot lock held, a second launch
  carrying a join link exited 0, printed the
  already-running line, and left exactly that link in
  the inbox, while an invalid link wrote nothing; a
  first launch into a scratch data home installed the
  desktop entry with the running binary's `Exec %u` and
  scheme `MimeType`, all eight icons, and the set
  marker. Still UNVERIFIED: a clicked link on a real
  desktop resolving through the installed entry to a
  running window (no desktop session on the box), the
  chat-open and join-prefill landings against a real
  linked account (no QR scan in this batch; an empty
  roster holds a chat link instead of reporting it
  missing, and an account with genuinely no chats
  holds it until one appears), every Windows path (the
  registry write and argv forwarding compile only
  behind `cfg(windows)`, which no Linux gate proves),
  every macOS path (`on_open_urls` delivery and
  `register_url_scheme` on a bundled app), and logout
  discarding the inbox and queue, which waits on the
  shell logout wiring (`desktop::discard_link_inbox`
  and the platform held-link discard stand ready).
  The tray checkbox stays open: Windows and macOS tray
  rendering and the Windows Run-key autostart write
  remain unported stubs from batch 21.
- Batch 22 integration (merge-in of the account,
  status, voice and desktop lanes onto the batch 21
  integration head `2ddc8b4`): union resolutions
  where the lanes met (the conversation import list
  keeping the wallpaper image source beside the
  waveform canvas and mouse types, every lane entry
  standing in this file), and the semantic seams
  the textual merges could not see, each read in
  the merged tree. The settings document keeps the
  account lane's `custom_theme` and `chat_wallpaper`
  keys beside every earlier key, the custom theme
  overlay narrows to accent, badge, active chip and
  the radius ladder so tray and status tokens stand
  untouched, and the wallpaper photo paints as a
  sibling under the message stream, so the voice
  waveform press and drag hit area stands above it.
  `ConversationAction::VoiceSeek` carries its `f32`
  fraction with `Eq` dropped at the one definition
  and the one shell match, and the view-once voice
  seal stands in both layers after the desktop and
  status live changes: the live routing drops the
  bytes and the voice reference, the shell paints
  the sealed row. The status forward picker keeps
  its status source in `ForwardState` and the
  status branch in `send_forward`, and the viewer
  run holds while the picker stands. The deep-link
  drain holds a validated link until the session
  links and the app gate lifts and never routes
  past the locked folder, with `chat_id_for_jid`
  standing in the backend trait beside the status
  lane's `forward_status` and
  `download_status_media`. The i18n tables stand at
  295 keys each with no duplicate and no EN/ID
  drift; four older `label` fallbacks
  (`business.tools`, `chat.you`,
  `connect.linked_devices`,
  `conversation.editing_message`) predate this
  batch and keep their English fallback words. One
  seam stays honestly open: the shell has no wired
  logout path yet (`ConnectAction::LogOut` answers
  unavailable), so logout discarding the link inbox
  and queue is not fabricated here;
  `desktop::discard_link_inbox(gpui_slot_dir())`,
  the shell queue and `platform.on_logout()` stand
  ready for the lane that wires logout. Gate on
  the integration box (folk-upstash-59,
  obliging-salmon-73968, resumed, reset to the
  remote `gpui` base `2ddc8b4`, patch gzip sha256
  verified identical local and box before
  applying, every changed file sha256 identical
  local and box after formatting, the dev packages
  including dbus already standing on the box, the
  bloated workspace-crate build cache cleared
  before the run): fmt clean, clippy
  `--all-targets -D warnings` clean with and
  without `headless-shots`, 548 tests passed in
  both configurations (536 before, 12 new across
  the four lanes; 1 ignored capture with the
  feature, 2 ignored doc tests in both), and the
  69-shot headless capture run painted every
  surface. Still UNVERIFIED: every batch 22 live
  wire path against a real linked account (no QR
  scan in this batch), a clicked deep link on a
  real desktop and the chat-open and join-prefill
  landings, every Windows and macOS desktop path
  (the registry write, argv forwarding,
  `on_open_urls` delivery and
  `register_url_scheme` compile only behind their
  `cfg`, which no Linux gate proves), Windows and
  macOS tray rendering and the Windows Run-key
  autostart write (honest stubs, not ported),
  status video playback (the poster paints; the
  decoder stack waits on extraction for both
  shells), the account rows whose backend commands
  do not stand yet, and GPU-window compositing.
- Batch 23 i18n settings lane (branch
  `feat/gpui-i18n23-settings`, base `5174e18`): the
  deep settings pages resolve every user-facing
  literal through `settings_deep::label(key,
  fallback, locale)`, the catalog first and the
  source-locale paint as the honest fallback, with
  the locale arriving on `SettingsDeepProps.locale`
  (default English; the shell fills its standing
  locale at both call sites, the headless shots
  fill the default). Page, audience, picker,
  shortcut and root-row vocabularies carry their
  catalog key beside the source label, the About
  dialog durations and presets and the profile and
  gradient refusals carry key and fallback pairs,
  and counted and placeholder lines fill the
  catalog template. The core tables grow from 295
  to 590 keys each, sorted, no duplicate, no EN/ID
  drift and matching placeholder sets; 461 keys
  stand verbatim from the egui locale files and
  the rest cover native settings pages the egui
  shell folded elsewhere, English from the deep
  paint and Indonesian authored in the catalogs'
  style, as the `i18n.rs` header records. Local
  call and status table copies of keys the core
  subset now carries stand deleted, so those
  surfaces read the core wording (the status
  show and hide rows gain their Indonesian). What
  stays unlocalized by design: element ids,
  shortcut chords, the whatNext brand, frame-rate
  numerals and the hex placeholder. Gate on the
  lane box (folk-upstash-i18n23,
  renewing-krill-36544, fresh clone of the remote
  `gpui` base `5174e18`, patch gzip sha256
  verified identical local and box, dev packages
  including dbus installed on the box): fmt clean,
  clippy `--all-targets -D warnings` clean with
  and without `headless-shots`, 548 tests passed
  in both configurations (1 ignored capture with
  the feature, 2 ignored doc tests in both).
  Still UNVERIFIED: the Indonesian deep settings
  paint on a real desktop window (no live GUI
  capture in this lane), and every batch 22 live
  wire path still standing open above.

- Batch 23 account backend lane (branch
  `feat/gpui-account23-backend`, base `5174e18`):
  the four account rows batch 22 left honestly
  unavailable were re-audited one level deeper,
  against the pinned whatsapp-rust source itself
  (rev `f326af669b36263a23ecbf682ab64580098b1faa`,
  read on the lane box), not only against the
  backend contract. The verdict is the same for
  all four, now with the library evidence behind
  it: no API stands to wire, so no
  `BackendCommand` was invented and the rows keep
  their specific batch 22 refusal with the
  primary-phone guidance, in demo exactly as
  live, since the shell answers before any backend
  dispatch. Two-step verification: the library
  carries no enable, disable, change PIN or
  recovery email surface; its only two-step code
  is the primary registration challenge, the
  `2fa_required`, `security_code` and
  `two_factor_required` response hints in
  `wacore/src/mobile/registration_wire/response.rs`
  and `submit_pin` answering an existing PIN to
  the `/security` registration endpoint, which
  proves a PIN during a fresh primary login and
  manages nothing on a linked device. Change
  number: the only `change_number` in the tree is
  the group stanza in `wacore/src/stanza/groups.rs`
  and its notification parse, subgroup suggestion
  ownership moving to a new owner; no own-number
  migration exists. Request account info: no
  account report or GDPR request stands anywhere;
  the mex account operations are account linking
  certs, a payment account resolve and an account
  nonce, and the report code is spam and channel
  reporting. Delete account: no delete, remove or
  close account call exists in the client,
  features or mex operations, whose delete
  mutations cover newsletters and business
  customer profiles only. The feature surface in
  `src/features/mod.rs` and the iq modules under
  `wacore/src/iq/` carry no account module at
  all, and `src/features/profile.rs` stops at
  status text, push name and profile picture.
  WhatsApp keeps all four on the primary phone,
  which is what the rows already say; wiring any
  of them waits on the library growing the call,
  and the destructive ones would still need the
  native confirmation before any dispatch.
  The account surface that could be wired honestly
  was: log out, the seam batch 22 left ready. The
  account menu now offers Log out exactly when the
  port says a linked session stands (connected, or
  lost with the link still held, the egui rule; the
  demo keeps Exit demo and never offers it), behind
  the native confirmation worded as the egui shell
  words it ("Log out?" / "Do you want to log out?",
  accent primary rather than danger, Indonesian
  beside it, i18n tables at 297 keys each). Confirm
  dispatches the wire `Disconnect` exactly once
  through the live adapter's latch, a dispatch that
  never left leaving the session linked and the log
  out re-issuable; the connect screen names the
  in-flight Logging out state, and the backend's
  `LoggedOut` answer, now its own port event apart
  from a transport drop, settles the teardown:
  forwarded links for the old account discarded
  unread from the slot inbox, the shell queue
  cleared, `platform.on_logout()` across the
  machines, and the connect gate standing again. A
  phone-side unlink lands through the same event
  and the same teardown. No live session was
  touched proving it; the latch, the refusal while
  pairing, the lost-but-linked offer and the event
  split stand on unit tests.
  One seam stays honestly open behind it: the shell
  holds the one backend spawn it launched with, so
  pairing again after a log out waits on a shell
  session respawn with the old account's mirrors
  reset whole, the egui end-of-session teardown;
  until that lane, the logged-out screen names the
  state instead of painting a QR slot no payload
  will fill, and relinking starts from a fresh
  launch.

- Batch 23 video lane (branch
  `refactor/gpui-video23-shared`, base `5174e18`): the
  received-video stack leaves the egui app for the
  shared `crates/video` (MP4 demuxer, OpenH264 decode,
  AAC decode, worker player, typed `VideoError` with
  shells owning the wording; the egui viewer maps each
  variant onto the same locale lines as before, and
  the player fixtures move with the crate). GPUI status
  video playback stands on it: the live adapter routes
  the broadcast `VideoReady` cache file and
  `VideoBytes` memory bytes onto the status update as
  its video source (an empty byte answer settles the
  fetch failed, a redelivery keeps a landed source),
  the shell starts the shared player when the shown
  item's source lands and drops it on step-away or
  close, and the stage presents decoded frames
  (RGBA swapped to the BGRA `RenderImage` carries,
  rebuilt only when the presented timestamp changes)
  over the poster with the egui transport bar rule for
  rule: 40pt black-alpha bar at the stage foot, play
  or pause, the 4pt seek track with accent fill and
  knob answering press and drag, the position and
  duration clock, and mute only while a sound track
  actually plays. The player starts paused on its
  first frame, the viewer's pause reasons (hold, menu,
  viewers sheet, reply focus, delete confirm, forward
  picker) freeze and release it, a typed failure
  states its line over the poster instead of a dead
  transport, and a sound track that cannot play
  states its note above the bar. The transport
  fullscreen control is not carried: the GPUI shell
  has no window fullscreen wiring yet, so none is
  faked. Conversation video does not ride this lane:
  the GPUI model carries no video message kind or
  per-message fetch source (a video message still
  files as an image poster), so that seam is not the
  status seam and stays open. Gate on the lane box
  (folk-upstash-video23, pretty-vulture-64942, created
  for this lane, cloned from the pushed branch, dev
  packages installed with sudo): fmt clean, clippy
  `--all-targets -D warnings` clean for gpui-app, app
  and video, and for gpui-app with `headless-shots`;
  video 20 tests passed, gpui-app 553 passed in both
  configurations (548 before, 5 new; 1 ignored capture
  with the feature, 2 ignored doc tests), app 1695
  passed with 5 ignored and one failure in
  `session_starts_empty_after_logout`, a session
  isolation test this lane does not touch, which
  passed on isolated rerun on the same box and head,
  so the failure stands as a flake, not a lane
  regression.
  Still UNVERIFIED: status video playback against a
  real linked account (no QR scan in this batch; the
  frame presentation, transport gestures and audio
  sync are proven only by the shared player's own
  tests and the stage's unit tests, never on a GPU
  window), atlas growth across a long video (gpui-ce
  0.2.2 exposes no image eviction call, so each
  presented frame mints a new `RenderImage`; whether
  the atlas reclaims old tiles under pressure is
  unmeasured), conversation and view-once video
  playback, the transport fullscreen control, and
  GPU-window compositing.

- Batch 23 windows lane (branch
  `ci/gpui-windows23-check`, base `5174e18`): the
  Windows halves of the tray checkbox, ported from the
  egui shell whole. Start at login now writes the
  per-user Run key (`Software\Microsoft\Windows\
  CurrentVersion\Run`, value name `whatNext`, the quoted
  running executable), compare-first on enable and
  delete-with-absence-is-success on disable, through the
  same `sync_autostart` contract the Linux XDG entry and
  macOS LaunchAgent already answer; the unsupported
  error now stands only off Linux, macOS and Windows.
  The tray renders on Windows through tray-icon 0.27
  over Shell_NotifyIcon with its re-exported muda menu:
  Open, separator, Quit in the standing labels, relabeled
  in place on a language switch, the bundled plate mark
  as the icon, the unread count in the tooltip through
  the one platform title formatter, left click and
  double click as Open with the menu on the context
  click, and `hosted()` reading the icon's creation, the
  egui backend's one liveness fact. The global event
  handlers only forward picks into the action channel,
  with no repaint wake: the egui shell wakes its frame
  step because a hidden window may not run it, but this
  window is never hidden (gpui-ce 0.2.2 still has no hide
  API) and the shell's 200 ms Live poll timer drains the
  channel regardless of input, so a pick lands within
  one tick. The first `x86_64-pc-windows-gnu` check this
  crate has had also fixed the two warnings it surfaced
  at base: the unused `TrayState` import off Linux and
  the notification click-waiter counter standing on
  platforms where the clickable popup form does not
  compile. Gate on the lane box (folk-upstash-win23,
  well-shrew-21724, created for this lane, cloned at
  `5174e18`, patch gzip sha256 verified identical local
  and box before applying; the box needed the mingw-w64
  cross toolchain and windres for gpui-ce's manifest
  resource, plus cmake and the usual dev packages): fmt
  clean, clippy `--all-targets -D warnings` clean with
  and without `headless-shots`, 548 tests passed in both
  configurations (no new tests: the ported code compiles
  only behind `cfg(windows)`, which the Linux test run
  cannot exercise; 1 ignored capture with the feature, 2
  ignored doc tests in both), and `cargo check -p
  gpui-app --target x86_64-pc-windows-gnu` clean with no
  unused or dead-code warnings, at base and with the
  port. Still UNVERIFIED: every Windows runtime path.
  No Windows machine ran this build, so the tray icon
  appearing in the notification area, Open and Quit
  from it, the tooltip and label updates, the Run value
  landing and launching the app at sign-in, and the
  protocol keys from batch 22 are compile-proven only,
  not behavior-proven. The tray checkbox stays open:
  macOS tray rendering remains an honest stub and
  close-to-tray residence still waits on a gpui-ce
  window hide API.

- Batch 23 integration (merges `0ff89b8` i18n,
  `c9e814e` account, `2b723f2` video, `7e408e2`
  windows, style `26da29a`, on base `5174e18`): the
  four lanes land whole. The only conflicts were
  this file, resolved as a union keeping every lane
  entry above; `i18n.rs`, `shell.rs`, `status.rs`,
  `live.rs`, `platform.rs`, the manifests and
  `Cargo.lock` auto-merged, and the seams were
  checked after: the core tables stand at 592 keys
  each (590 from the i18n lane plus the two log out
  keys), sorted, no duplicate, key-identical, and
  every deep settings fallback equals its English
  value; the log out wiring and the status video
  stage both stand in the shell; `crates/video`
  joins the workspace and the Windows tray-icon and
  muda entries join the lockfile beside it. One fmt
  drift from the merge, two long Indonesian status
  video lines, was wrapped in the style commit.
  Gate on the integration box (folk-upstash-59,
  obliging-salmon-73968, resumed; clone reset to
  `2ddc8b4`, binary patch gzip sha256
  `0701329ce6112b993eb576b74ca8bd87c3dd3b0248141d24bc49f650e3ff5cbd`
  verified identical local and box, key file hashes
  identical after applying): fmt clean after the
  style wrap (hash-identical on the box), clippy
  `--all-targets -D warnings` clean for gpui-app
  with and without `headless-shots` and for app
  plus video, gpui-app 554 tests passed in both
  configurations (548 before, 5 video, 1 account;
    1 ignored capture with the feature, 2 ignored doc
  tests), video 20 passed, app 1696 passed with 5
  ignored and no failure (the batch 23 video lane
  flake in `session_starts_empty_after_logout` did
  not recur), and the headless capture wrote 69
  shots, exit 0. The integrated
  `x86_64-pc-windows-gnu` check did not rerun here:
  the integration box carries no mingw or zig and
  its disk stood full after the gate, so the windows
  lane check above stands for the ported code and
  the integrated tree check is UNVERIFIED. Still
  UNVERIFIED, combined: relinking after log out
  (shell session respawn), conversation and
  view-once video playback, the transport
  fullscreen control, RenderImage atlas eviction
  across a long video, every Windows runtime path,
  and live playback and live log out against a real
  linked account, plus the Indonesian deep settings
  paint on a real desktop window.

- Batch 24 conversation video lane (branch
  `feat/gpui-convvideo24`, base `c07740b`): the port
  model carries a real video kind. `MessageKind::Video`
  with `video_secs`, `gif_playback`, the fetched
  `video_source` and its fetch state; the live adapter
  maps wire `MediaKind::Video` onto it (poster thumbnail
  as the tile bytes, hosted poster fetched once per
  shown row through `FetchVideoPoster` when the payload
  carried no thumbnail), keeps the archived `video_ref`
  and `poster_ref` beside the message, and answers the
  new port `fetch_video` with wire `FetchVideo`;
  `VideoReady` and `VideoBytes` land the source on the
  model and announce `BackendEvent::VideoReady`, a
  failure lands the failed state and its reason. The
  conversation tile is the egui anatomy: poster, centre
  play disc, duration chip, GIF badge, caption and meta
  overlay; a tap opens the media viewer scoped to the
  chat on that video, the fetch starts, and the shared
  video stage from batch 23 presents the frame with the
  real transport bar (play and pause, seek track and
  knob, clock, mute while sound plays), replacing the
  gallery viewer's former fake playing bool and seek
  position. The player starts paused on its first
  frame; closing or stepping the viewer drops the stage
  and stops the worker. Outgoing video and GIF sends
  file as the video kind with the sent bytes as the
  local source; the demo fixture video carries a poster
  and no source, so its fetch refuses in test mode
  instead of faking playback. View-once video follows
  the linked-device rule exactly: the backend contract
  refuses its fetch (WhatsApp does not serve view-once
  content to linked devices), so the bubble is the
  sealed special row in both locales, with no thumbnail,
  no open action, no reference kept, and a source
  arriving anyway dropped unread; it cannot be replayed
  or saved from this surface. The opened receipt after
  a phone-side view has no seam in the port model yet
  and is not painted. The critic round on this lane
  closed its gaps: a waiting pump stands while the
  shown video's fetch is in flight (and the live poll
  arms it after a drain), so a source landing async
  presents its first frame with no navigation; viewer
  arrow keys resync the player like the click path and
  Space or Enter toggles the real player inside the
  viewer; a fetched poster survives a re-upsert whose
  payload carries no thumbnail; opening a video from
  the info dock gallery or a channel post fetches and
  stages it like a tile tap; the dead seek-by action
  is gone (the transport seek track is the seek path)
  and `fetch_video` refuses a non-video before any
  dispatch in both backends. Still UNVERIFIED: conversation
  video playback against a real linked account and on a
  GPU window, GIF looping in the tile (the badge paints,
  the in-place loop does not), and the transport
  fullscreen control.
- Batch 24 fullscreen lane (branch
  `feat/gpui-fullscreen24`, base `c07740b`): window
  fullscreen wiring stands in the shell. The API is
  gpui-ce's own, read on docs.rs and proven against
  the pinned 0.2.2 by the gate compile:
  `Window::toggle_fullscreen` enters or leaves the
  native fullscreen (its own space on macOS, the
  window manager's fullscreen on Linux and Windows)
  and `Window::is_fullscreen` reads the platform
  truth; the platform restores the pre-fullscreen
  size and position itself on the way out, so the
  shell keeps no bounds record of its own. The
  macOS-only simple fullscreen variant
  is not used, so no platform gets a borderless
  substitute or a faked state. The status video
  transport carries the egui bar's fullscreen toggle
  at its right edge, mute to its left, the
  `Fullscreen` and `FullscreenExit` glyphs and the
  `viewer.fullscreen` and `viewer.exit_fullscreen`
  labels in English and Indonesian, fed by the
  window's real state: the toggle takes the
  platform read-back right after asking, never the
  requested mode, and the bounds observer plus
  every render pass re-read the truth, whoever
  asked for the mode, so a window manager that
  refuses or defers a toggle leaves the glyph on
  the mode the window is actually in. The media viewer's
  header toggle, which before only flipped a bool,
  now drives the same window call and paints its
  glyph and label from the synced state in the
  shell's locale. Leaving a viewer leaves fullscreen
  with it, the egui stage's rule, on every close
  path: the status and media close buttons, Escape
  in either viewer (Escape closes the viewer and
  fullscreen goes with it, as in egui; no F or F11
  binding is invented), a status run ending on its
  own in the viewer timer, deleting the last own
  status, and navigating away from Status or from
  Media (the gallery viewer closes with the
  navigation instead of stranding a fullscreen
  window over the chat list). The delete settle
  lands on the backend drain, which holds no
  `Context` to exit through, so that close latches
  the exit and the next render pass or poll tick
  applies it; the confirm path applies it at once.
  Every exit reads the platform truth first, so
  fullscreen entered from the window manager
  leaves too, and a windowed close is a no-op.
  Seam tests drive the real status and gallery
  state through each of those closes into the
  latch the exit reads, exactly one exit per close.
  Gate on the lane box (folk-upstash-fullscreen24,
  genuine-crawdad-71940, created for this lane,
  cloned from the pushed branch, dev packages
  installed with sudo), rerun after the independent
  critic found the run-ending, delete-settle, and
  media-navigation closes missing their exits: fmt
  clean after the style wraps, clippy
  `--all-targets -D warnings` clean for gpui-app
  with and without `headless-shots`, gpui-app 558
  tests passed in both configurations (555 before
  the critic fix, 3 new; 1 ignored capture with
  the feature, 2 ignored doc tests). Still
  UNVERIFIED: fullscreen
  on a real GPU window on every platform (the
  toggle, the restore of size and position, the
  macOS space move and the Wayland and X11 window
  manager answers are proven only by the gpui-ce
  API surface and the compile, never by a live
  window), and conversation video fullscreen,
  which waits on the conversation video seam.
- Batch 24 relink lane (branch
  `feat/gpui-relink24-respawn`, base `c07740b`): the
  seam batch 23 left open closes. The shell now holds
  the host's respawn factory beside the one backend
  spawn it launched with, and a `LoggedOut`, from the
  confirmed log out or a phone-side unlink alike,
  names itself ("The device was logged out.", the egui
  notice) and arms the respawn; the fresh session
  fires only once the old run has actually ended, its
  event channel closed and drained through the new
  port `session_ended`, so a failure reported behind
  the logout still lands before the teardown, the egui
  order. The old spawn drops before the factory runs,
  the shell's account mirrors reset whole (chats,
  contacts, settings drafts, statuses, channels,
  communities, calls, business, staged files, pickers,
  overlays, gates and every in-flight flag of the dead
  run), and the fresh adapter starts with an empty
  mirror by construction, so nothing of the ended
  account paints, notifies or submits under the next
  link. Pairing restarts on its own on the plain login
  page, QR or code, with no relaunch; a connect that
  fails parks on the failed phase instead of looping,
  the egui failed-start rule. The host's fresh spawn
  clears the persisted lock code, app-lock switch and
  About standing from the slot settings document and,
  for a real session, removes the slot archive and its
  sidecars before reopening, so the next account
  searches an empty archive and starts without a lock;
  device-local preferences stand, and a fake session
  leaves the archive file alone. Unit tests cover the
  session-ended ordering behind `LoggedOut`, the
  respawn decision (once, behind an ended logout,
  factory required), the fresh adapter's empty mirror,
  and the persisted-state and archive clearing. Gate
  on the lane box (folk-upstash-24, allowing-fowl-81325,
  cloned at `c07740b`, patch gzip sha256
  `c8043cffbc207e238f281db622486cf6006f1861ed672761b9c43e1e208b2328`
  verified identical local and box before applying):
  fmt clean, clippy `--all-targets -D warnings` clean
  with and without `headless-shots`, 559 tests passed
  in both configurations (554 before, 5 new; 1 ignored
  capture with the feature, 2 ignored doc tests).
  Still
  UNVERIFIED: live log out and relink against a real
  linked account, by design no live session was
  touched, and the connect screen's paint across the
  respawn on a real window.
- Batch 24 macOS tray lane (base `c07740b`): the last
  honest tray stub is gone. The egui macOS backend
  (`crates/app/src/tray/macos.rs`) ports whole onto the
  Windows tray-icon backend, which becomes one shared
  `cfg(any(windows, target_os = "macos"))` backend in
  `desktop.rs`: muda menu Open, separator, Quit with the
  egui ids, a left click up or double click is Open,
  the plate icon, the tooltip through the shared
  `tray_title` formatter, in-place relabels on a
  language switch, shutdown dropping the icon and
  clearing the sink, and `hosted()` reading the icon's
  existence, the one liveness fact on both platforms.
  The macOS-only pieces are the egui ones: the unread
  count alone as the status item title beside the icon
  through the shared badge formatter (no title at
  zero), and no `with_menu_on_left_click(false)`, which
  stays Windows-only because the egui macOS backend
  sets no such flag. The handlers only forward picks
  into the action channel with no repaint wake, the
  batch 23 verdict: the window is never hidden and the
  shell's 200 ms Live poll drains the channel within
  one tick. `Cargo.toml` carries tray-icon 0.27 with
  `default-features = false` under macOS, the egui
  declaration exact; the lockfile already held the
  package from the Windows section, so it does not
  change. The stale platform module doc that still
  called Windows and macOS a stub now says what stands.
  Compile evidence, honestly bounded: a full
  `cargo check -p gpui-app --target
  aarch64-apple-darwin` cannot complete on a Linux box,
  and the blocker is not this port: `gpui_ce_media`
  0.2.2's build script runs `xcrun --sdk macosx
  --show-sdk-path` and bindgen against the macOS SDK,
  neither of which exists off a Mac, so its
  `bindings.rs` is never generated and the check stops
  there (exit 101, that one error) after the rest of
  the graph, ring included, checks through zig cc.
  What does check clean for `aarch64-apple-darwin` is
  tray-icon 0.27 itself, and the macOS-only calls this
  port adds (`with_title`, `set_title`) are the egui
  backend's exact calls against that same crate line.
  The integrated-tree Windows check the batch 23
  integration could not rerun now stands: `cargo check
  -p gpui-app --target x86_64-pc-windows-gnu` on this
  tree (batch 23 integrated plus this port) exits 0
  with no unused or dead-code warnings, mingw wrappers
  over zig cc at `-j 2` (full parallelism starved the
  openh264 build script of resources). Gate on the lane
  box (folk-upstash-win23, well-shrew-21724, resumed;
  clone reset to `c07740b`, code patch gzip sha256
  `fa747fccaba3476ecb556e21052564800c18a9dcf92f1eb38dbf6be2531bedf3`
  verified identical local and box before applying,
  this entry added after the cross checks):
  fmt clean, clippy `--all-targets -D warnings` clean
  for gpui-app with and without `headless-shots`, and
  gpui-app 554 tests passed in both configurations
  (1 ignored capture with the feature, 2 ignored doc
  tests; no new tests, because the ported code compiles
  only behind `cfg(target_os = "macos")`, which the
  Linux test run
  cannot exercise). Still UNVERIFIED: the macOS tray
  compile of gpui-app as a whole and every macOS
  runtime path. No Mac ran this build, so the status
  item appearing in the menu bar, Open and Quit from
  it, the count title and tooltip updates, and label
  relabels are ported from the egui backend and
  API-checked only, not behavior-proven. The tray
  checkbox stays open on close-to-tray residence alone,
  which still waits on a gpui-ce window hide API.

- Batch 24 integration (merges `df34817` convvideo,
  `836d80a` fullscreen, `74aa480` relink, `4f95d27`
  macos, seam fix `5ee861c`, on base `c07740b`): the
  four lanes land whole. This file conflicted at
  every merge and resolved as a union keeping every
  lane entry above. The convvideo and fullscreen
  lanes both touched `media.rs`, `shell.rs` and
  `shots.rs`: one `locale` field stands on the
  gallery and viewer props beside convvideo's
  `playback`, the viewer close drops the conversation
  player and leaves fullscreen, and the conversation
  transport now carries the real fullscreen state
  with its toggle wired to the same window toggle
  the viewer header and the status transport take,
  so the fullscreen seat the convvideo lane left
  open is closed in code. The relink merge met the
  fullscreen latch in the render pass and both
  stand. The seam the batch 24 critic named is
  fixed after the relink merge: an account reset on
  respawn latches the fullscreen exit for the next
  pass holding the window instead of stranding the
  fresh connect screen fullscreen, drops the
  conversation player with its viewer, and closes
  the bug center and the update dialog (the update
  offer itself is device state and stands), with a
  seam test on the exit decision and the latch.
  Seams checked after: the core tables stand at 594
  keys each and the status tables at 68 each, sorted,
  no duplicate, key-identical, with
  `viewer.fullscreen` and `viewer.exit_fullscreen`
  in both locales; view-once video stays sealed end
  to end; no fake viewer transport stands and
  `ViewerSeekBy` is gone; `Cargo.lock` is unchanged
  (tray-icon was already locked) beside the macOS
  manifest section. Gate once on the macos lane box
  (folk-upstash-win23, well-shrew-21724, resumed;
  clone reset to `c07740b`, binary patch gzip sha256
  `d2ade96093871e8fd85a1be4e03509e51338fa5a85ef01dee66955ec8688d083`
  verified identical local and box, key file hashes
  identical after applying; `libudev-dev` installed
  on the box for the app build scripts): fmt clean,
  clippy `--all-targets -D warnings` clean for
  gpui-app with and without `headless-shots` and for
  app plus video, gpui-app 568 tests passed in both
  configurations (554 before, 4 convvideo, 4
  fullscreen, 5 relink, 1 seam; 1 ignored capture
  with the feature, 2 ignored doc tests), video 20
  passed, app 1696 passed with 5 ignored and no
  failure, the headless capture wrote 69 shots exit
  0, and the integrated
  `x86_64-pc-windows-gnu` check of gpui-app exits 0
  (mingw linker, zig cc wrapper at `-j 2`; only the
  pre-existing manifest lints warnings). Still
  UNVERIFIED, combined: live conversation video
  playback, live log out and relink against a real
  linked account, GPU window fullscreen and restore
  per platform, the macOS tray compile of gpui-app
  as a whole and every macOS runtime path, every
  Windows runtime path, GIF looping inside the
  conversation tile, the opened receipt after a
  phone-side view-once view, and the Indonesian
  paint on a real desktop window. The batch 25
  atlas, asset-cache and Indonesian shots lanes are
  not in this tree.
- Batch 25 atlas lane (branch `feat/gpui-atlas25`, base
  `c07740b`): RenderImage atlas eviction across a long
  video, the batch 23 UNVERIFIED item. The audit
  corrects that entry: gpui-ce 0.2.2 does expose an
  eviction call, `App::drop_image` over
  `Window::drop_image`, verified in the locked crate
  source; the stage simply never called it. Each
  presented frame mints a new image id and
  `ImageSource::Render` bypasses the asset and image
  caches, so every painted frame left its atlas tile
  behind and a long video grew the atlas one tile per
  frame. Now the stage's frame slot hands the frame
  it replaces to `drop_image` on present, and closing
  or stepping away retires the held frame for
  eviction on the next render, window in hand,
  because a viewer tap closes inside a window update
  where `drop_image` without the current window
  would miss that window's atlas. A unit test
  measures the bound: 120 presented frames keep one
  live image, every replaced frame is evicted, a
  same-timestamp repaint evicts nothing, and retire
  leaves none. The poster and avatar audit found no
  per-frame growth there: encoded-byte sources key
  the asset cache by content hash, so a source
  rebuilt per render still decodes once, and gallery
  `retain_all` caches evict every tile when their
  element state unmounts. What remains unbounded is
  the app-wide asset cache across distinct images
  seen in a session (`remove_asset` exists but drops
  no atlas tile, and nothing calls it), where the
  egui shell caps its texture caches by LRU entry and
  byte budgets; bounding that cache is its own lane,
  not faked here. Gate on the lane box
  (folk-upstash-atlas25, ample-mouse-81464, created
  for this lane, cloned at `c07740b`, patch gzip
  sha256
  `cd7174e0cc541fe3177788c388ea0eb8d5d09bf4714c406fb77bbd9c6c47c2e9`
  verified identical local and box, dev packages
  installed with sudo): fmt clean, clippy
  `--all-targets -D warnings` clean for gpui-app
  with and without `headless-shots`, and 555 tests
    passed in both configurations (554 before, 1 new;
    1 ignored capture with the feature, 2 ignored doc
  tests). Still UNVERIFIED: the
  real GPU atlas on a desktop window across a long
  video (the bound is proven at the slot seam and by
  the eviction call's source, never measured on a
  GPU window), the app-wide asset cache bound above,
  and live status video playback against a real
  linked account.

- Batch 25 asset-cache lane (branch
  `feat/gpui-assetcache25`, base `0b5edce`): the
  app-wide asset cache bound the atlas lane left open.
  The audit of the locked gpui-ce 0.2.2 source found
  the eviction pair neither half of which suffices
  alone: `ImageSource::remove_asset` drops only the
  cached decode task in `loading_assets` and leaves
  the sprite atlas tile, while `App::drop_image`
  removes the tile but needs the decoded
  `Arc<RenderImage>`, reachable in public API for
  both source shapes (`Arc<Image>::get_render_image`
  for encoded bytes, `Window::get_asset` over
  `ImgResourceLoader` for file paths). The new
  `asset_cache` registry ports the egui entry caps
  exactly (`crates/app/src/extras.rs`: 128 media,
  256 avatar, 256 sticker) as least-recently-used
  classes: sources register and stamp recency where
  they are built (`photo_source` avatar,
  `media_source` media, `resource_source` for the
  sticker and GIF picker and staged previews) and
  where stored sources paint under the class they
  registered with (the media `sized_image` helper
  takes the caller's class, so a painted sticker
  keeps the 256 sticker cap instead of falling under
  the 128 media cap, and contact and forward avatars
  keep the avatar cap; the remaining `img(..)` sites
  rebuild their source per render, so their build
  stamp is already fresh), and evictions drain at
  the top of the shell render, before the new tree
  builds, skipping anything the frame that just
  finished painted, so a painted image is never
  evicted mid-frame. Each eviction reads the decoded
  handle, removes the asset entry, then drops the
  image from every window's atlas; an evicted image
  that paints again re-decodes and re-registers, the
  egui behaviour with asynchronous decode. The egui
  decoded-byte budgets do not port, because GPUI
  exposes no decoded size before a decode finishes;
  the entry caps are the bound. Unit tests measure
  it: 400 distinct avatars and 200 distinct media
  settle at 256 and 128 live entries with 216
  evicted, a re-touched oldest entry survives over
  the second oldest, a frame painting past the cap
  keeps its images through one frame of grace, the
  same bytes under two classes keep the stricter
  cap, an evicted image repainting registers again,
  200 stickers painted through `sized_image` stay
  sticker class and count as no media, and 300
  registered and repainted stickers settle at 256. Gate on the lane box (folk-upstash-atlas25,
  ample-mouse-81464, resumed from paused, patch gzip
  sha256
  `174a0ce7a42f6aeebfad3a370f1abd2b1db41a81f03cba6b524eede2d3fde5b4`
  verified identical local and box before formatting,
  which was synced back file for file): fmt clean,
  clippy `--all-targets -D warnings` clean for
  gpui-app with and without `headless-shots`, and 561
  tests passed in both configurations (555 before, 6
  new; 1 ignored capture with the feature, 2 ignored
  doc tests), box paused after. The independent
  critic then caught the paint touch flipping painted
  stickers to the media class; the class-parameter
  fix above re-gated on the same box (patch gzip
  sha256
  `b75459b5f1db05ceabc096c58c6af61cbce44a0af11671e201e065aca551bbbb`
  verified identical local and box, fmt synced back):
  fmt clean, clippy clean in both configurations, and
  563 tests passed in both (561 before, 2 new),
  box paused after. Still UNVERIFIED:
  the real GPU atlas on a
  desktop window across a long session scrolling
  past the caps (the bound is proven at the registry
  seam and by the eviction calls' source, never
  measured on a GPU window), and live scrolling
  against a real linked account.
- Batch 25 Indonesian settings shots lane (branch
  `feat/gpui-idshots25`, base `c07740b`): the batch 23
  Indonesian deep settings paint now stands on headless
  evidence instead of catalog tests alone. The shots
  driver carries a locale seam (`ShotView::with_locale`)
  and repaints the ten deep settings pages (root,
  account, privacy, chats, notifications, storage,
  shortcuts, help, theme, app lock) in Indonesian in
  light and dark at the same 440 by 900 panel framing
  as their English pairs, 68 shots growing to 88. The
  capture test asserts every Indonesian shot differs
  from its English pair in file bytes and mean pixels
  at identical size, so an English fallback standing in
  for the locale would fail the run, and a settings
  test resolves the typed-seam keys (page titles, root
  rows, privacy audiences, the long prose each page
  wraps) directly against the Indonesian table, never
  through the English fallback, with named anchors
  (Pengaturan, Penyimpanan dan data, Pintasan
  keyboard, Kunci aplikasi, Tema). The catalog audit
  behind it: 232 unique label keys in the deep
  settings, none missing from the Indonesian table,
  and the one value identical in both locales is the
  native cognate Status. Overflow was checked on the
  painted shots, not assumed: OCR over all twenty
  Indonesian shots found no ellipsis truncation, the
  long prose wraps inside the fixed panel, and the
  widest segmented label (Wi-Fi + data seluler) paints
  whole, so no anatomy change was needed and none was
  made. Gate on the lane box (folk-upstash-idshots25,
  on-panther-04190, fresh clone of the base, patch
  sha256 `f22709dbfdea520dbcf9ffecf3139916cc2e8abbdfbc492d9ec4305b2d8f887b`
  verified identical local and box, dev packages
  including dbus, cmake and xcb installed on the box):
  fmt clean, clippy `--all-targets -D warnings` clean
  with and without `headless-shots`, 555 tests passed
  in both configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both), and the
  headless capture wrote 88 shots, exit 0. Still
  UNVERIFIED: the Indonesian deep settings paint on a
  real desktop GPU window; the headless CPU raster
  proves layout, tokens and text, not GPU compositing.
- Batch 25 windows check lane (branch
  `chore/gpui-wincheck25`, base `8f8747d`): the
  integrated tree check the batch 23 integration could
  not rerun, re-proven on the tree as it stands after
  the batch 24 macOS tray port rewrote the tray cfg
  gates. On its own lane box (folk-upstash-wincheck25,
  balanced-tetra-04659, created for this lane because
  the batch 23 box was busy with another lane; cloned
  at `8f8747d`, real mingw-w64 from apt with windres
  rather than the zig cc wrappers, rustc stable
  1.100.1 through the repo toolchain file, `-j 2`),
  `cargo check -p gpui-app --target
  x86_64-pc-windows-gnu` exits 0 in three
  configurations: default (2m 14s), `headless-shots`
  (17.42s), and `whatsapp`, the shipping feature with
  the archive and protocol stack (5m 34s). The only
  warnings in any of the three are the two manifest
  warnings for `camera` and `macos-url` missing
  `[lints]` to inherit `[workspace.lints]`, both
  deliberate and documented in their manifests: those
  crates hold the unsafe surface the workspace lints
  forbid. No unused, dead-code or cfg warnings stand,
  so no code fix was needed and this entry is the
  whole change. Still UNVERIFIED: every Windows
  runtime path. No Windows machine ran this build, so
  the tray icon, the Run-key autostart, the protocol
  keys and the camera capture remain compile-proven
  only, not behavior-proven.
- Batch 25 integration (assetcache `2306677` carrying
  atlas `0b5edce`, idshots `cbd2f98`, wincheck
  `13b00ac`, onto batch 24 `d05654a`): the atlas and
  asset-cache lanes landed on a tree whose conversation
  stage still pumped with the old signature and dropped
  bare, so the integration wires the conversation stage
  to the status stage's eviction rule whole: `pump(cx)`
  at both cadence sites, `drop_conv_video()` on every
  close, step, navigation, escape, timer and respawn
  path (the status stage's respawn and navigation drops
  retire the same way), retired conversation frames
  drained at the top of render with the window in hand
  beside the status queue and before the asset-cache
  drain, the conversation video poster under the media
  class, and the viewer frame paint classed media. No
  bare `status_video = None` or `conv_video = None`
  stands in the tree, the i18n core tables stay
  594/594 key-identical, and a seam test pins the
  retire queue the render drain empties. Gate once on
  the batch 24 box (folk-upstash-win23,
  well-shrew-21724, resumed warm with its mingw and zig
  wrappers; binary patch from `c07740b` gzip sha256
  `f74f3f44efd4367f89bd33734f7031d574acac028194f71d6195f8b62ff9e4ac`
  verified identical local and box): fmt clean, clippy
  `--all-targets -D warnings` clean for gpui-app in
  both configurations and for app and video, 579
  gpui-app tests passed in both configurations (568
  before, atlas 1, asset cache 8, Indonesian shots 1,
  retire seam 1; 1 ignored capture with the feature, 2
  ignored doc tests), video 20, app 1696 passed with 5
  ignored, the headless capture wrote 88 shots (68
  English, 20 Indonesian) exit 0, and the windows-gnu
  check of gpui-app exited 0, box paused after. Still
  UNVERIFIED, combined: the real GPU atlas on a desktop
  window across long status and conversation videos and
  a long scroll past the asset caps, macOS and Windows
  runtime paths whole, live playback and live log out
  against a real linked account, GIF looping inside the
  conversation tile (its lane runs separately and is
  not in this tree), the opened receipt after a
  phone-side view-once view, and the Indonesian deep
  settings paint on a real desktop window.

- Batch 26 GIF tile loop lane (branch
  `feat/gpui-gifloop26`, base `d05654a`, integrated
  over batch 25): a GIF loops inside its
  conversation tile, the egui stream tile rule. The
  first visible GIF in stream order owns the one
  tile player (`gif_tile_candidate` over the list's
  own `item_is_above_viewport` and
  `item_is_below_viewport` queries, so an unmeasured
  or offscreen GIF never owns it; egui's in-window
  segment includes overscan, this candidate is the
  exact viewport, so ownership can change a little
  later than egui on a slow scroll), the rest keep
  their posters, and the presented frame paints
  over the poster with the GIF badge standing and
  the play disc and duration covered. The backend
  gives a GIF as a video source, so the tile rides
  the existing `VideoStage` over the shared video
  player: it plays on sight and wraps at the end
  under animated autoplay (`pump_loop` over the
  batch 25 `pump`), holds its first or last frame
  with autoplay off, and asks for its moving
  picture silently when it stands on its poster,
  latched once per message in a bounded set, so a
  candidate oscillating between two GIFs re-asks
  neither. Only a tile somebody can see ticks: the
  sync drops the stage whole and fetches nothing
  behind the app gate, on the connect screen, on a
  single-pane panel or drawer page, on the status
  placeholder, or under a covering overlay, and
  the 33ms pump also stops when the tile leaves
  the viewport, a settled frame stands under
  autoplay off, or the stream fails; the live poll
  cadence arms it when a GIF scrolls into view.
  Eviction is the batch 25 mechanism alone: the
  stage frame slot evicts the frame it replaces on
  present, and closing the tile (scroll-off, viewer
  tap, account reset, lock) retires its held frame
  into a queue the next render drains with the
  window in hand, beside the conversation and
  status queues. The poster paints through
  `media_source`; the live frame is an
  `ImageSource::Render` and stays out of the asset
  cache, whose eviction domain it is not. A
  view-once GIF is never the candidate and never
  fetched: its row stands sealed as ever. Seam
  tests cover the candidate choice with view-once
  and offscreen exclusion, the loop restart rule,
  the pump standing rule, the fetch-once rule, the
  painted-surface gate, the per-message latch
  across oscillation, and the tile retire queue.
  Still UNVERIFIED: a live GIF looping in a real
  window against a linked account, the frame
  cadence and atlas eviction on a real GPU, the
  scroll-in arm timing, and a demo-session GIF tile
  (no poll cadence stands in demo, and the egui
  demo route does not animate the tile either).
  Lane gate numbers (572 tests, 68 shots on the
  lane tree) were superseded by the batch 26
  integration gate recorded below.

- Batch 26 GIF viewer loop lane (branch
  `feat/gpui-gifviewer26`, base `9521af6`): the
  opened viewer loops its GIF under the egui
  `paint_video_stage` branch order. A GIF under
  animated autoplay plays on sight when its stage
  is born, wraps at the end on the pump
  (`pump_loop` over the batch 25 `pump`), and wears
  no transport, only the GIF badge at the frame's
  lower-left once a frame presents; no tap,
  Activate key or transport gesture toggles it, a
  failure speaks its note alone, and the first
  frame decoding wears nothing. With autoplay off
  the GIF stands paused on its first frame under
  the full transport and holds its last frame at
  the end, and a plain video is unchanged. A
  setting flipped under an open viewer swaps badge
  and transport on the next paint, the egui
  per-frame read. Stepping away or closing stops
  the player whole and retires its held frame into
  the conversation queue the next render drains
  with the window in hand, the batch 25 rule. A
  view-once GIF stays sealed whole: it never
  stages, fetches or loops in the viewer, and the
  status stage never takes GIF standing, as in
  egui. Animated autoplay now persists: the port
  settings carry it, the settings page seeds and
  syncs it, and the live adapter loads, writes and
  change-detects the egui `animated_autoplay` key
  in the slot settings document, default on when
  absent, where before the toggle lived only in
  settings state and reset every launch. Seam
  tests cover the viewer loop rule with view-once
  exclusion, the chrome branch order, and the
  settings document round trip. Still UNVERIFIED:
  a live GIF looping in the opened viewer in a
  real window against a linked account, the badge
  paint and frame cadence on a real GPU, atlas
  eviction timing on nav and close in a real
  window, and the autoplay toggle surviving a real
  relaunch of the linked app. Lane gate numbers
  (574 tests on the lane tree) were superseded by
  the batch 26 integration gate recorded below.

- Batch 26 opened-receipt lane (branch
  `feat/gpui-opened26`, base `0baa3ee`): the opened
  receipt after a phone-side view-once view, the batch
  23 and 24 UNVERIFIED item, wired from the seam the
  wire already carries. The audit: no dedicated opened
  event or message update exists in the backend
  contract or in whatsapp-rust at the pinned revision
  (its receipt types are delivered, sent, sender,
  retry, enc-rekey-retry, read, read-self, played,
  played-self, server-error, inactive, peer-msg,
  hist-sync and other, and the backend translate drops
  every kind past the six it surfaces); the opened
  signal is the `played` receipt, which the protocol
  sends when a view-once media message is opened, to
  the sender as `played` and to the account's own
  linked devices as `played-self`, for photo, video
  and voice alike. A read or read-self receipt proves
  only that the chat was seen and never spends the
  view. The port model gains `view_once_opened`, set
  in the live adapter when a played or played-self
  receipt names a view-once message and preserved
  across re-upserts, which carry no opened state. The
  conversation paints the egui states: sealed, the
  looks-one glyph in the accent beside the phone
  sentence per kind in both locales (the photo
  sentence joins the core tables, now 595 of 595
  key-identical, and the view-once photo bubble is
  the sealed row instead of a placeholder tile, its
  meta on the line under the body); opened, a photo
  or video keeps the egui 52 pt row with the square
  standing empty, the glyph and the opened label
  faint, and a voice note collapses to the faint
  opened receipt, "Opened" and "Dibuka". No state
  fetches, saves, replays, thumbnails or opens
  anything: bytes and references stay dropped at the
  boundary exactly as before. Gate once on the lane
  box (folk-upstash-opened26, noted-scorpion-80494,
  created for this lane, cloned at `0baa3ee`, patch
  gzip sha256
  `d1feb7df703a03e4e6a96895a9774a5ecbba5ed68cc69032b163aafd4e3ff5af`
  verified identical local and box before applying,
  dev packages including dbus, cmake and xcb
  installed): fmt clean, clippy `--all-targets
    -D warnings` clean with and without
  `headless-shots`, 581 tests passed in both
  configurations (579 before, 2 new: the played
  receipt mapping with the read receipt refused as
  proof, and the sealed then opened row decision in
  both locales; 1 ignored capture with the feature,
  2 ignored doc tests in both), box paused after.
  Still UNVERIFIED: the opened receipt against a real
  linked account (no QR scan in this lane, so no
  phone-side view has reported through this build),
  the sealed and opened rows in a real GPU window,
  and whether a receipt that overtakes its message
  upsert on a live session is buffered by the backend
  before it reaches the adapter, which drops receipts
  for messages it does not hold yet, the same rule
  its delivery ticks already stand on.

- Batch 26 integration gate (the three lanes above
  merged over batch 25 `0baa3ee`, gif tile then gif
  viewer then opened receipt, with the independent
  gif tile critic gaps closed in the merge: the
  painted-surface gate, the per-message fetch latch
  and the tile retire queue over the batch 25 frame
  slot alone). Gate once on the worker box
  (well-shrew-21724, resumed warm, tree transferred
  as a binary patch from the box base with the gzip
  sha256 verified identical local and box before
  applying): fmt clean after one formatting commit
  on the merged seams, clippy `-p gpui-app
  --all-targets -- -D warnings` clean with and
  without
  `headless-shots`, 590 gpui-app tests passed in
  both configurations (579 at batch 25, 11 new: the
  gif tile 4, the critic-fix seams 3, the gif
  viewer 2, the opened receipt 2; 1 ignored capture
  with the feature, 2 ignored doc tests in both),
  20 video tests, 1696 app tests passed with 5
  ignored, the capture run writing 88 PNG (68
  English: 4 shell and 32 surfaces in both schemes,
  plus the 10 Indonesian settings pages in both
  schemes; the lane-tree 68 was the English count
  before the Indonesian pages, never 69), and
  `cargo check -p gpui-app --target
  x86_64-pc-windows-gnu` clean with the mingw
  linker. Still UNVERIFIED: everything the three
  lane entries above name, none of it re-proven by
  this gate, which proves the seams and the paint
  layout only.

- Batch 28 settings wire (lane `feat/gpui-settings-wire28`
  over batch 26 `e41748a`, surface map A10 plus the
  advanced rows of A11 that share the seam): the
  WhatsApp-family switches that painted without settling
  now fold into the port settings and persist in the slot
  document under the egui keys. Link previews ride
  `SetLinkPreviews` on edit and hand over once per
  session after app-state sync reports in, the egui
  linked-and-synced rule, and a remote sync report
  adopts into the page; the default message timer rides
  `SetDefaultDisappearingTimer` and adopts
  `DefaultDisappearingTimerChanged` the same way. Chat
  doodle paints the vendored WhatsApp tiles behind the
  conversation (dark white ink, light #EAE0D3 ink, the egui
  alphas) unless a wallpaper photo stands; font size
  scales the conversation type scale from the 16 point
  standing size; replace-text-with-emoji runs the egui
  emoticon table over the composer as you type, never
  inside a word or a link; spell check underlines
  misspelled words from the shared engine (below) with
  the persisted personal words seeded in; the outgoing
  sound plays the egui two-tone chirp when a send leaves.
  Media auto-download offers photos, voice messages and
  video posters on the storage page and the shell honors
  each kind before fetching; documents keep the honest
  note that they download on save, and the page says this
  device cannot tell Wi-Fi from mobile data so both
  allowing choices download. Security notifications and
  chat backup offer no switch or choice at all now: the
  rows carry the honest unavailable wording in both
  locales instead of a dead toggle, because no
  security-code watch and no backup create or restore
  stands behind them. Advanced: the renderer row states
  GPUI on the GPU with no choice to make, debug logging
  installs the tracing subscriber at launch under
  `WHATNEXT_LOG` or the persisted choice, cache size
  scales the asset-cache caps, and render scale, frame
  rate cap, animations and media quality carry one
  unavailable note with no choice offered. The spell
  engine and the bundled English and Indonesian Hunspell
  dictionaries extracted from the egui app into
  `crates/spell`, shared by both shells like
  `crates/video`; the egui composer keeps only its paint
  half in `spell_paint.rs`. `SettingsChanged` boxes its
  payload now that the settings document outgrew the
  enum. Three new i18n keys and three reworded, English
  and Indonesian paired.
  Gate once on the lane box (folk-upstash-settings28,
  busy-heron-62096; the named resume box answered 500 and
  this box already stood for the lane, cloned at
  `e41748a`, patch gzip sha256 verified identical local
  and box before applying): fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, clippy clean for the spell
  and app crates, 598 gpui-app tests passed in both
  configurations (590 at batch 26, 8 new, the last
  from the independent critic round:
  `batch28_settings_wire_persist_and_adopt`,
  `batch28_wire_choices_round_trip`,
  `batch28_unbacked_choices_settle_nothing`,
  `media_auto_download_keys_round_trip`,
  `voice_prefetch_skips_held_and_view_once`,
  `emoticons_convert_whole_tokens_only` and
  `font_step_scales_body_text_only` and
  `batch28_wire_failure_settles_nothing`; 1 ignored capture
  with the feature, 2
  ignored doc tests in both), 9 spell tests, and the
  capture run writing 88 PNG with `missing_tiles=0` and
  `skipped_bg=0` on every shot. Still UNVERIFIED: link
  previews and the default timer against a real linked
  account (no QR scan in this lane), the doodle and font
  scale in a real GPU window, spell underlines under a
  real IME composition, the outgoing chirp on a real
  audio device, and auto-download kind decisions against
  live media arrivals.
  Critic round over the lane head: a refused settings
  write now settles nothing on the page (the wire rows
  repaint the standing values and the failure toasts),
  a timer send that fails after the preview send rolls
  the preview choice back on the wire, and locale,
  cache caps and composer settings apply only once a
  sync lands.
  Second critic round (independent, verdict not yet):
  the rollback reseeds the whole paint state from the
  backend's standing settings instead of three wire
  rows, so doodle, font, auto-download, autoplay,
  language, cache, notifications, theme and wallpaper
  revert with the rest; the wire dispatch leads with
  the app-state patches (timer, then link previews)
  before the privacy writes and the profile save, and
  a partway failure settles exactly the fields that
  left, so paint never reverts a value the account
  already took and a persist failure after assignment
  keeps the assigned values standing. The link-preview
  handover waits for app-state sync evidence with
  the egui marker standing only once the dispatch
  leaves, and retries on later polls (the evidence
  is `SyncCompleted` alone, third round below). Voice auto-download
  prefetches through the adapter's per-message mark
  (idle once, failed waits for the tap, landed never
  again), capped at the byte-cache bound of most
  recent notes, and a failed prefetch never toasts.
  The personal dictionary editor paints under the
  spell switch with the egui parse, persistence and
  live checker update, seeded beside the live name
  directory (saved contacts and certified names).
  Doodle tiles derive columns and rows from the
  pane bounds (third round below) and the tile
  files live in
  `crates/ui-kit/assets` for both shells. Settings
  rows and segments carry switch, radio and button
  roles with toggled state, labels and descriptions,
  registry stops, Enter and Space activation, and
  arrow
  movement across segments.
  Gate on the lane box (busy-heron-62096, branch clone
  at `4a77a0d`, patch gzip sha256 verified identical
  local and box, formatted tree pulled back
  hash-identical): fmt clean, clippy `-p gpui-app
  --all-targets -- -D warnings` clean with and
  without
  `headless-shots`, clippy clean for spell, ui-kit
  and app, 607 gpui-app tests passed in both
  configurations (598 before, 9 new), spell and
  ui-kit 112 passed, app 1687 passed with 5 ignored,
  capture 88 PNG with `missing_tiles=0` and
  `skipped_bg=0` on every shot. Still UNVERIFIED:
  the handover and partial settle against a real
  linked account, the dictionary editor under a real
  IME, row and segment keyboard focus in a real GPU
  window with a screen reader, and the doodle grid
  on a real 4K pane.
  Third critic round (independent, verdict not yet;
  this entry corrects the second round where it
  overclaimed): voice prefetch reports whether a
  fetch actually dispatched, and the shell marks
  fetching only then, so a failed, landed, loading
  or demo no-op never strands the tap. The
  link-preview handover latches only on
  `SyncCompleted`, including before `Connected`; a
  privacy state, a timer adoption and a link-preview
  adoption are not sync evidence, and adoption sets
  the marker without sending back. The dictionary
  editor carries no element tab stop, activation
  hands keyboard focus to the shell root, and its
  keys reach the sync even if the field took focus;
  spell seeding reads the whole session name
  directory (sender push names, group and community
  members, saved contacts, certified names, own
  profile) beside chat titles, and a persist failure
  after assignment still pushes the words to the
  checker without normalizing the typed text or
  toasting per keystroke. Settings rows, person
  rows, the dictionary field and one stop per
  segmented group register in the shell focus
  registry in painted order with focus rings; Enter
  and Space dispatch the stop, segment arrows move
  selection from the group stop, and a row click
  returns focus to the shell root so Escape and
  shortcuts keep working. Doodle origins derive
  from the pane width and window height bounds and
  refuse non-finite sizes, replacing the 8K cover
  grid. Partial
  settle is proven through the real dispatch failing
  mid-sequence, and theme and wallpaper rollback
  assert whole. Gate on the lane box
  (busy-heron-62096, patch gzip sha256 verified
  identical local and box, formatted tree pulled
  back hash-identical): fmt clean, clippy
  `-p gpui-app --all-targets -- -D warnings` clean
  with and without `headless-shots`, 612 gpui-app
  tests passed in both configurations (607 before,
  5 new), capture 88 PNG with `missing_tiles=0` and
  `skipped_bg=0` on every shot. Still UNVERIFIED: the
  handover against a real linked account, editor
  and row focus in a real GPU window with a screen
  reader and IME, and the doodle grid on a real
  pane.
  Fourth critic round (independent, over
  `0fd1c2d`, verdict BELUM at that head, fixed in
  this round): an autostart save failure rolls the
  OS entry back whole, the egui rule, whether the
  dispatch was refused before assignment or only
  the document persist failed after it, and the
  resync reverts any assigned value with it, so
  entry, document and switch never strand apart
  until the launch reconcile; a rollback failure
  keeps the switch on the flipped value the entry
  actually holds. Voice fetches dispatched over a
  link that dies settle instead of stranding the
  note: connection loss and log-out mark them
  failed so the tap retries, a worker crash marks
  them idle so auto-download prefetches the
  restarted worker, the shell clears its fetching
  marks on disconnect, and fetching marks no
  longer exclude a prefetch candidate. The root
  menu rows, profile block, header back, search
  clear and profile value rows register registry
  stops with button roles, focus rings and Enter
  and Space dispatch like the row grammar, the
  header constructing before the body so its stop
  walks first; one new i18n key
  (`settings.clear_search`) EN/ID paired. Spell
  seeding is a superset of the egui session names,
  stated as such, and a dictionary edit returning
  to the standing words clears the persist-error
  latch so a later failure toasts again.
  Gate on the lane box (busy-heron-62096 resumed,
  patch gzip sha256 verified identical local and
  box, formatted tree pulled back hash-identical):
  fmt clean, clippy `-p gpui-app --all-targets --
  -D warnings` clean with and without
  `headless-shots`, 611 gpui-app tests passed in
  both configurations (612 before, the autostart
  seam test removed with its helper), capture 88
  PNG with `missing_tiles=0` and `skipped_bg=0` on
  every shot.
  Still UNVERIFIED: the handover and partial
  settle against a real linked account, editor
  and row focus in a real GPU window with a screen
  reader and IME, the doodle grid on a real pane,
  and voice tap recovery against live media.
  Fifth critic round (independent, over `313e49f`,
  verdict BELUM at that head, fixed in this round):
  the five fourth-round gaps stand closed, and the
  custom controls outside the row grammar were
  judged against the egui shell, which gives them
  keyboard focus, roles and rings (accent cards and
  the radius slider in `custom_theme.rs`, the PIN
  dial keys in `lock_pin.rs`, the About dialog
  controls in `about_dialog.rs`), so their missing
  registry stops were a parity gap, not a named
  deviation. Wallpaper tiles and accent swatches
  now register radio stops, the gradient rows and
  radius step buttons button stops, the PIN dial
  keys, clear and delete, Continue and the password
  reveal register in painted order with Tab walking
  the setup beside typed digits, and the About
  dialog controls register dialog stops that trap
  Tab inside the modal while the thought field
  keeps its text routing until a stop is focused.
  The profile photo disc, phone copy row, privacy
  contact checkboxes and the editor cancel and save
  buttons register the same way. A voice tap no
  longer trusts the shell fetching mark alone: the
  backend answers a running fetch as a no-op, so a
  mark stranded by a worker crash redispatches on
  the tap even with auto-download off. Five new
  i18n keys EN/ID paired and sorted (603 each).
  Gate on the lane box (busy-heron-62096 resumed,
  patch gzip sha256 verified identical local and
  box, formatted tree pulled back hash-identical):
  fmt clean, clippy `-p gpui-app --all-targets --
  -D warnings` clean with and without
  `headless-shots`, 611 gpui-app tests passed in
  both configurations, capture 88 PNG with
  `missing_tiles=0` and `skipped_bg=0` on every
  shot.
  Still UNVERIFIED: the custom-control stops, the
  About trap and the PIN setup walk in a real GPU
  window with a screen reader, and voice tap
  recovery against live media.
  Sixth critic round (independent, over
  `d8c450c`, verdict BELUM at that head, fixed in
  this round): a settings button stop reached by
  Tab while a field edit stood had its Enter and
  Space swallowed by the field, so Tab to the
  gradient Cancel stop and Enter saved instead
  of cancelling, and the painted text fields
  carried no registry stop to tab back to. Every
  painted settings text field now registers a
  stop with a text-input role, value and focus
  ring in painted order (root search, profile
  name and About, the About dialog thought
  field, the gradient hex field and the app
  lock password field, beside the dictionary
  field that already stood), and the walk
  routes typing by the stop it lands on:
  landing on a field edits it, landing on any
  other stop ends the standing field edit.
  Activating a non-field control, by tap, Enter
  or Space, ends the edit the same way, a
  button stop dispatches ahead of any standing
  edit, and the account disc and bug center
  blur the field when they open. Field stops
  keep the field rule whole: Enter submits and
  Space types, the password field included,
  whose setup keyboard keeps owning its typing
  beside the walk. The root search takes typing
  and the landing stop only while the root page
  paints it, clearing it returns focus to the
  field, landing back on the root refocuses it,
  and a field tap while its editor or dialog
  stands refocuses without discarding the
  draft. The radius step stops carry the
  standing value in their label, the egui
  slider widget-info value in button form.
  Gate on the lane box (busy-heron-62096
  resumed, the two changed files sha256
  verified identical local and box, the
  formatted tree pulled back hash-identical):
  fmt clean, clippy `-p gpui-app --all-targets
  -- -D warnings` clean with and without
  `headless-shots`, 613 gpui-app tests passed
  in both configurations (611 before, 2 new).
  Still UNVERIFIED: the field stops and the
  button dispatch in a real GPU window with a
  screen reader and IME, and voice tap recovery
  against live media.
- Batch 27 message-menu lane (branch
  `feat/gpui-msgmenu27`, base `d69cd59`): the native
  message menu ported from the egui reference in its
  draw order (quick-reaction strip over Reply, React,
  Copy text, Edit where the window allows, Forward,
  Star or Unstar, Pin or Unpin, Report, Report to
  admins where the group allows, Download for live
  media, Delete last), with the channel subset, the
  admin group delete, and the view-once exclusions
  (no forward, no download) decided in the pure
  `msgmenu` seam and pinned by seam tests per context.
  Reply parks per chat, paints the bar over the
  composer with the excerpt as the message stands
  now, and sends quoted on the wire (`QuotedRef`
  resolved at send time, exact-wire test); the bubble
  quote falls back to the wire excerpt when the
  original is not loaded; a view-once or revoked
  quoted payload carries no excerpt across the backend
  boundary, a loaded deleted or view-once original
  states none in the adapter, and the bar and banner
  paint the sealed-safe preview. A quote whose
  original was deleted elsewhere and never loaded here
  can still state its old wire excerpt, the egui
  fallback rule. Reactions carry the core tally model
  (`Vec<(String, u32)>` plus my standing emoji), the
  strip and full picker settle through the same
  toggle, actor updates move the tally without
  double-counting my optimistic write, and the bubble
  paints the native tally pill. Pin opens the egui
  duration sheet (24 hours, 7 days, 30 days), unpin
  dispatches directly, the banner reveals the newest
  pinned message, and delete opens the egui forms
  alert (for everyone where applicable, for me,
  cancel) with eligibility revalidated at pick time.
  Every write dispatches first and rolls back on wire
  failure: reaction, pin, star and edit restore their
  own field only, revoke restores the fields the
  tombstone cleared, and delete-for-me files the
  message and its meta back whole. Pending writes
  queue per message in dispatch order with their own
  snapshots, another actor's event never drops my
  snapshot, and a superseded write hands its confirmed
  value to the next queued write instead of clobbering
  the newer standing. Forward from a
  message sources the standing picker. The locale
  tables stand at 609 of 609 key-identical (13 keys
  with the lane, 4 more with the critic fix). Deviations from egui, named: Message info
  is not carried (no receipts surface stands behind
  it here, so the row would be a fake door); a
  tombstone keeps only its delete forms; a reply
  whose target left the chat refuses the send
  instead of egui's silent unquoted send; channel
  reactions take the one settlement route from the
  conversation menu and the channels surface alike:
  the shell sends every pick through
  `set_message_reaction`, the live adapter delegates a
  newsletter post to the channel settlement verb
  `set_channel_reaction` keyed by (channel JID, server
  ID), and the channels pills call that verb directly,
  so one pending queue owns the rollback, one backend
  tally feeds both surfaces, and no second mechanism
  or shell-local map stands beside it (the integration
  seam removed this lane's duplicate verb and the demo
  model's second reaction map);
  keep is not carried (egui's keep write is dead
  code with no menu row); menu rows carry no icon
  gutter glyphs. Gate once on the lane box
  (folk-upstash-msgmenu27, kind-vervet-54406, created
  for this lane after two stock boxes refused resume,
  cloned at `d69cd59`, patch gzip sha256
  `ff17579afa2368851e87e9fbb3dfec094c421fd3a95c444863b66b3c7bf95d06`
  verified identical local and box before applying):
  fmt clean, clippy `--all-targets -D warnings` clean
  with and without `headless-shots`, 605 tests passed
  in both configurations (15 new lane tests; 1
  ignored capture with the feature, 2 ignored doc
  tests in both), headless capture 92 shots including
  the message menu and reply bar in both schemes.
  The critic fix on this branch: a tombstone carries
  no reaction strip and refuses reaction, pin and a
  second revoke at the port, and a revoke closes the
  picker, choice dialog, reply bar and menu naming
  it; the menu paints and picks from its open-time
  row snapshot anchored to the bubble point with flip
  and clamp; keyboard highlight is one state across
  menu rows, strip, picker grid, choice dialog and
  the pinned banner, each carrying button or dialog
  roles and labels; the lane's toasts and report
  fallback resolve through i18n in both locales.
  Gate once on the same lane box (folk-upstash-msgmenu27,
  kind-vervet-54406, resumed, fix patch gzip sha256
  `fa7408dd1521c98ca836a47b6096603ca0ad232000f6839347734ecfb2d04587`
  verified identical local and box before applying):
  fmt clean, clippy `--all-targets -D warnings` clean
  with and without `headless-shots`, 614 tests passed
  in both configurations (605 before, 9 new; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both), the backend quote-filter test green, and the
  headless capture wrote its 92 shots plus report.
  Still UNVERIFIED: every wire write against a real
  linked account (no QR scan in this lane), the menu,
  strip, picker, choice dialog, reply bar and banner
  in a real GPU window, the channel reaction rollback
  against a real linked account (the settlement queue
  is integrated, its wire failure is not yet observed
  live), the pinned
  banner cycle against native (this banner reveals
  the newest pin only), and the actor tally at the
  snapshot boundary (an actor first seen after an
  upsert snapshot can over-count until the next upsert
  re-snapshots).

- Batch 27 local-settlement lane (branch
  `feat/gpui-localsettle27`, base `d69cd59`): the
  shell-local fake settlements of the batch 27 surface
  map (A6 and A7) replaced with wire settlement for
  the items named below, egui patterns throughout.
  Two A6 items remain open and are not claimed here:
  cleared call peers stay session-local in the shell
  because the contract carries no call-history
  delete yet, and synced sticker favorites have no
  picker tile yet (below). Block and unblock dispatch the
  JID-generic `BlockContact` first, flip `Chat.blocked`
  optimistically with no success toast, roll back on
  `BlockFailed`, and seed wholesale from the connect
  `Blocklist`; the backend reports the server list
  back after a successful toggle, the fake's rule, so
  the write settles. The set persists in the
  encrypted archive's `store_meta` where an archive
  stands (blocked JIDs are phone numbers and never
  rest in the plaintext settings document, the egui
  privacy rule; a plaintext copy from before the
  archive stood behind it migrates in and is
  scrubbed), so a relaunch paints the last confirmed
  state before the seed lands. A seed confirms only
  the queued writes it actually shows: a stale seed
  fetched before a toggle landed neither settles nor
  overwrites it. The blocked-contacts pages read the
  set itself through the port, so a contact blocked
  from the phone with no roster row lists and
  unblocks, and a blocked channel never lists
  there. The disappearing timer pick dispatches
  `SetDisappearingTimer`, applies optimistically, rolls
  back on `DisappearingTimerFailed`, and adopts remote
  `DisappearingChanged` into the same field the roster
  row seeds. Channel reaction dispatches
  `ReactToChannelUpdate` on the post server id with
  the egui tally accounting, refuses honestly while no
  server id stands, and rolls back on
  `ChannelReactionFailed`; follower mute dispatches
  `SetChannelFollowerMuted` with its answer pair;
  channel favorite rides the roster chat row favorite
  `ChatAction` seeded by `FavoritesSync` and rolled
  back on its `ChatActionFailed`; channel block rides
  the same `BlockContact` and `Blocklist` as contacts.
  Channel mute and the chat archive, mute, pin, lock
  and read flags carry the same pending snapshot and
  restore on their failure events instead of staying
  flipped beside the notice. Every pending snapshot
  is a per-key queue in dispatch order, so a toggle
  back before the first write settles rolls back to
  the right value in either failure order. No
  shell-local set remains for any of these: the
  shell reads the port snapshot and channel rows.
  Sticker favorites split the egui way: the synced
  filehash set is adopted from
  `StickerFavoriteChanged`, persisted in the
  encrypted archive beside the blocked set, and
  exposed read-only through the port (the contract
  carries no favorite write in either shell), while
  device-local pack favorites persist in the slot
  document, survive a relink, and never claim to
  sync. The synced set paints no picker tile yet:
  resolving a filehash to a sendable sticker needs
  the archive sticker seam queued with batch 29, so
  until then a favorite from the phone is adopted
  and persisted but not shown. Outgoing typing
  sends `SetTyping` only on an actual change
  (composing while the draft is non-empty, paused on
  send, clear and chat switch, the old chat paused
  first), own presence sends `SetOwnPresence` from
  the foreground state gated by the fetched `online`
  privacy value with the egui no-withdrawal rule, and
  the presence subscription holds exactly the open
  direct chat, armed only once the command left.
  Typing states only on a user edit: a programmatic
  composer refill (draft restore, edit start, theme
  change) and a bare selection move send nothing,
  and the shell and adapter typing markers both die
  with the link, crash included, so the first
  keystroke after a reconnect sends again. Follower
  mute flips optimistically where egui waits for the
  answer; the settled result is the same. Own
  presence is stricter than egui: an absent `online`
  record never announces availability. The three
  channel refusal strings this lane added carry
  English and Indonesian wording in the shell.
  Gate once on the lane box (folk-upstash-localsettle27,
  proud-boxer-80526, created for this lane, cloned at
  `d69cd59`, patch sha256
  `00cf692d27ca27bace900d452c267ec37456d0db25c6ed0745b18a33dcc4dd8a`
  verified identical local and box, dev packages
  including dbus, fontconfig, cmake and xcb
  installed): fmt clean, clippy `--all-targets
  -D warnings` clean with and without
  `headless-shots`, 596 tests passed in both
  configurations (6 new: block and timer dispatch,
  seed and rollback; channel reaction, follower mute,
  favorite and block settlement; typing, presence and
  subscription change-only sends; sticker favorite
  sync adoption; blocked and sticker sets surviving a
  relaunch through the slot document; the demo port
  settlements), box paused after. The independent
  critic round then closed its gaps on the same
  branch (programmatic typing, marker loss on
  disconnect and crash, double-toggle rollback in
  either order, archive and mute rollback, the
  non-roster blocked list, encrypted account-set
  persistence, the honest scope wording above) and
  the gate re-ran on the same box: fmt clean, clippy
  `-D warnings` clean in both configurations and
  with the `archive` feature, 602 tests passed in
  both configurations (6 more: programmatic typing
  states nothing, double-toggle rollback, flag and
  channel-mute rollback, crash and disconnect
  marker loss, the non-roster blocked list,
  encrypted persistence with local favorites
  surviving a relink), clippy clean for the store
  and backend crates the round touched, store tests
  green, box paused after. Still UNVERIFIED:
  every wire path here against a real linked account
  (no QR scan in this lane), peers actually seeing
  typing and presence from this client, the synced
  sticker-favorite tiles painting in the picker
  (queued with the batch 29 sticker fetch seam, not
  part of this lane's landed scope), cleared call
  peers syncing (no contract command exists), and
  foreground
  presence semantics on a real window, where window
  activation stands in for the egui focused-and-visible
  check.

- Batch 27 call video lane (branch
  `feat/gpui-callvideo27`, base `d69cd59`, critic fix
  round on the lane head): remote call video no longer
  drops at the adapter. The shared `crates/video` gains
  `RawAuDecoder`, the raw Annex-B twin of the
  demux-shaped `DecodeSession`: a fresh session decodes
  only from a keyframe (the wire flag or an IDR unit in
  the bytes), a damaged unit (no NAL units, a picture
  past the 3840x2160 conversion bound, or the decoder
  rejects it) drops whole and the session waits for the
  next keyframe to resync, an empty keepalive breaks no
  chain, a keyframe the decoder buffers without a
  picture still starts the chain, and a keyframe with a
  new SPS changes the frame measure, each frame stating
  its own size. A unit the decoder accepts with its own
  error concealment can still present a torn picture;
  only rejected units are refused. The egui stage ports
  onto the same session and its private decoder copy
  leaves with its `openh264` dependency; the egui stage
  inherits the resync rule, so after a damaged unit it
  holds its last good frame until the next keyframe
  instead of feeding inter units into a broken chain.
  The port gains `CallRemoteAu`; the live adapter queues
  one chain per sender (a keyframe supersedes only its
  own sender's queued units, inter units keep their
  reference chain) bounded at 90 units, 2 MiB per unit
  and 8 MiB queued in total, and overflow drops the
  sender's whole chain and marks it resync, so its inter
  units drop until its next keyframe rather than the
  decoder receiving a chain with a silent hole. The
  shell owns one decoder session per sender in a capped
  pool (roster plus the unnamed stage sender, pruned on
  roster departure, remote camera off, stale expiry,
  call end and account reset), so a group call's cameras
  interleave without resetting each other; one drain
  decodes every unit chain-whole but only each sender's
  newest frame mints and lands on the stage or the named
  participant's tile (one slot owns a frame, never two).
  While remote video flows the backend poll stands at
  33 ms, the egui per-event wake, instead of the idle
  200 ms. A frame older than two seconds without a
  successor expires back to the avatar with its camera
  standing and its session, so a camera that stops
  inside a group call never freezes on a tile. The group
  stage paints an unnamed sender's stage frame above the
  grid, the caption names the stage frame's sender, and
  a departed stage sender's frame orphans into the same
  retired queue every replaced, cleared (remote camera
  off, preview off) and torn-down (call ended, ended
  elsewhere, account reset) frame retires through,
  deduplicated and capped at 32 held frames: a window
  that stops rendering stops applying new frames at the
  cap instead of accumulating one frame per presented
  picture. A decoded frame is the honest proof of a
  participant's camera standing (`video_on`, stage
  holder, remote-on), and clearing or expiring frames
  clears the standing. Headless shots stand for the 1:1
  stage and the group grid painting decoded fixture
  frames (`call-stage`, `call-group`, light and dark;
  the capture asserts a polychrome frame sprite paints),
  92 shots in total. Still honestly unavailable,
  audited this lane and unchanged: participant mute
  standings (the roster snapshot carries neither mute
  nor camera; the mute mark never paints from the
  wire), call history deletion (no backend command; the
  clear stands locally for the session), and frame
  orientation rotation (carried whole on the port, not
  applied when painting, the egui stage's standing
  limit). No call screen anatomy changed and no new
  wording stands, so both locales paint the same stage.
  Gate once on the lane box (folk-upstash-callvideo27,
  vital-shad-98739, cloned at the pushed fix head):
  `cargo fmt --all --check` clean, clippy
  `--all-targets -D warnings` clean for `video`,
  `gpui-app` with and without `headless-shots`, and
  `app`; 27 `video` tests passed (24 before, 3 new:
  rejected-slice resync, buffered-keyframe chain start,
  frame-measure bound); 599 `gpui-app` tests passed in
  both configurations (593 before, 6 new: caption and
  departure orphan, stale expiry, per-sender supersede,
  queue overflow resync, decoder-pool interleave,
  retired-queue cap; 1 ignored capture with the
  feature, 2 ignored doc tests in both); the full `app`
  suite ran 1695 passed and 5 ignored with one
  unrelated session-isolation failure that passed on
  rerun; the headless capture wrote 92 shots with the
  call stage painting 2 frame images and the group grid
  3, no missing tiles. Still UNVERIFIED: a
  live call's remote video against a real linked
  account (no QR scan or call in this lane), the stage
  and tile frames in a real GPU window, atlas eviction
  across a long real call, orientation on a phone
  peer's stream, and the stage frame's cover crop of a
  portrait stream where the egui stage letterboxes.

- Batch 27 info drawer i18n lane (branch
  `feat/gpui-infodock-i18n27`, base `d69cd59`): the
  right info drawer, the largest unlocalized surface
  in the batch 27 audit, now paints through the core
  catalog in both locales. `InfoDockProps` carries
  the locale (the shell drawer hunk feeds
  `self.locale`, the shots feed theirs), and every
  painted literal in `info_dock.rs` resolves by key:
  root titles per kind (direct, group, channel,
  broadcast), every drill-in sub-page title inside
  the dock (media, starred, notifications,
  disappearing, encryption, chat lock, group
  settings, invite link, add participant, member
  requests, reported messages, never a popup), the
  contact and group root rows, the business section
  with its open/closed row and the week's hours
  (weekday names and mode words localized at the
  `business` seam, `text_in`/`open_status_in`/
  `name_in`, the English wrappers unchanged for the
  business surface), gallery tabs and empty states,
  member rows and the label editor, and every
  group-settings, invite, request and reported
  string, empty, loading and failure states
  included. Named strings go through `tf`
  (block/unblock/report by name, member count, see
  all, reported by). Accessible names ride the same
  keys: the header close/back control, the action
  circles, the icon-only member controls (search,
  make/remove admin, remove by name), every row
  (button, or switch carrying its on/off toggled state
  on toggle rows) and every custom row and control
  outside the row primitive (see-all, member rows and
  the member-tag chip, gallery tabs with selected
  state and place in the set, starred entries,
  disappearing and permission radios with checked
  state, the member search and label fields as search
  and text inputs carrying value and placeholder,
  group buttons, request approve/reject and
  add-participant candidates named by who they act
  on) carry role and aria label in the drawer
  locale, through the `a11y` constructors. The shell-fed
  drawer strings localize too: the starred sender
  and member self row read the catalog "You", an
  unnamed member the catalog "Unknown", and member
  search matches the localized self name beside the
  English one. The core tables grow 595 to 680
  key-identical entries: 72 keys copied verbatim
  from the egui locale catalogs and 13 authored
  where egui carries no string (broadcast title,
  business and reported loading lines, members,
  group-settings, starred and no-contacts empty
  states, the admin badge, and the encryption and
  chat-lock prose), English keeping the drawer
  paint word for word so the English anatomy and
  shots do not move, Indonesian in WhatsApp's own
  wording. Eight keys the calls, channels and
  communities local tables carried now live only
  in core (their lookups already resolve core
  first, values identical), so no key stands in
  two tables. Drawer anatomy is untouched: still
  the 408 pt push column that wraps the
  conversation narrower, sub-pages drilling inside
  it. The headless capture grows 88 to 94 shots:
  the drawer root, media sub-page and group root
  repaint in Indonesian in both schemes at the
  English framing, and the capture test asserts
  their pixels differ from the English pair. A
  seam test paints the drawer strings for every
  main state (root titles per kind, all sub-page
  titles, gallery tabs and empty states,
  disappearing durations, the contact and group
  root rows, named templates) in Indonesian
  against English, and a second seam test pins the
  switch on/off state and a labelled, self-auditing
  node for every custom row and control. Gate once
  on the lane box (folk-upstash-infodock27,
  flexible-polecat-12890, created for this lane,
  cloned at `d69cd59`, reused for the critic fix,
  dev packages including dbus, cmake and xcb
  installed): fmt clean, clippy `--all-targets
  -D warnings` clean with and without
  `headless-shots`, 592 tests passed in both
  configurations (the drawer-localization and a11y
  seam tests new; 1 ignored capture with the
  feature, 2 ignored doc tests in both), the
  94-shot capture green
  with the Indonesian drawer pairs differing from
  English, box paused after. Still UNVERIFIED:
  Indonesian drawer paint in a real GPU window
  against a linked account (no QR scan in this
  lane), backend and caller error lines that feed
  the drawer as data (business profile and
  reported-messages failures arrive as strings and
  paint verbatim in both locales), and the
  business surface's own hours paint, which still
  calls the English wrappers until its locale lane
  lands.

- Batch 27 integration gate (the four lanes above
  merged over batch 26 `e41748a`, message menu then
  local settlement then call video then info drawer
  i18n). The merged seams needed two fixes before
  the gate stood: the message-menu lane's stub
  channel reaction arms stood unreachable past the
  settlement lane's real ones and went, and the
  conversation menu pick now settles by channel JID
  through the one pending queue, so a post opened
  from the chat list reacts before the channels
  roster ever listed it. Gate once on the worker box
  (well-shrew-21724, resumed warm, tree transferred
  as a binary patch from the box base with the gzip
  sha256 verified identical local and box before
  applying): fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 637 gpui-app tests passed in
  both configurations (590 at batch 26, 47 net new:
  the message menu 24, local settlement 12, call
  video 9, the info drawer 2, one moved test
  re-added under its own name; 1 ignored capture
  with the feature, 2 ignored doc tests in both),
  27 video tests, 1696 app tests passed with 5
  ignored on the pre-seam-fix tree (the seam fix
  touches gpui alone, outside the app package), the
  capture run writing 102 PNG (76 English, 26
  Indonesian, every report at `missing_tiles=0`),
  and `cargo check -p gpui-app --target
  x86_64-pc-windows-gnu` clean with the mingw
  linker and C++ compiler. Still UNVERIFIED:
  everything the four lane entries above name, none
  of it re-proven by this gate, which proves the
  seams and the paint layout only.

- Batch 28 poll and event lane (over batch 27
  `422bbba`). Received polls and events no longer
  flatten to text: the port message carries the whole
  standing (poll question, options with tallies, my
  ballot, quiz answer and the named voters; event
  fields with wire and wall instants, tallies, my
  answer and my guests), and the bubble paints the
  egui card anatomy and wording (select hint, option
  rows with checkbox, count and vote bar, View votes
  expansion with voter rows; date tile, when line,
  location, description, join link, tally or canceled
  line, the Going, Maybe and Not going cells and the
  guest stepper). Voting, answering, guest stepping,
  editing and canceling dispatch first
  (`VotePoll`, `RespondEvent`, `EditEvent`, channel
  polls through `VoteChannelPoll` by server id) and
  roll back whole on their typed failure events, a
  newer queued write re-basing instead of painting
  stale fields; peer votes, answers and edits land
  through the same core reducers egui uses, creation
  secrets register once per message so later
  encrypted votes and answers decrypt, and a
  re-upsert with zero tallies never erases a standing
  ballot. My own uncanceled event carries the Edit
  event and Cancel event menu rows; edit reuses the
  create form seeded from the standing fields, an
  untouched time keeps its exact wire instant, and
  cancel rides the egui confirm. The join link opens
  through the egui external-target allowlist. Poll
  and event wording joins the EN and ID catalogs
  verbatim from the egui catalogs. Named
  approximations: the cards stand at fixed measures
  (320 and 340 pt, past the egui 250 and 280 floors)
  where egui grows to the longest label, so long
  labels wrap instead; a failed answer restores my
  guests too, where egui leaves the stepper standing;
  voter names resolve from saved contacts and the
  roster, else the number, with no archive ballot
  table behind them, so tallies from before this
  session stand only as the wire upsert reports them;
  an edit carries the standing scheduled-call flag
  because the form has no switch for it, the create
  path included. The demo group carries labelled
  poll and event fixtures, and the capture run adds
  the poll and event cards in both schemes with the
  voters expanded. Gate once on the worker box
  (kind-vervet-54406, resumed warm, tree transferred
  as a binary patch from the batch 27 base with the
  gzip sha256 verified identical local and box
  before applying, three fix iterations inside the
  gate phase): fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 650 gpui-app tests passed in
  both configurations (637 at batch 27, 13 net new;
  1 ignored capture with the feature, 2 ignored doc
  tests in both), and the capture run writing 104
  PNG, every report at `missing_tiles=0`, the poll
  and event pair included. Still UNVERIFIED:
  the live wire against a real account (no QR was
  scanned in this lane), a real GPU window, quiz
  answers from a real payload, secret re-registration
  for a poll archived in an earlier session, and an
  edit across the autumn fold hour.

- Batch 28 poll and event critique fix (over
  `43c901e`). Four gaps from the independent critique
  close against the egui rules: my own ballot and
  answer stand in `my_votes` and `my_rsvp` alone, so
  an archive ballot table carrying my phone address
  or LID never lists or counts me beside myself, at
  upsert or at any later tally recompute; a bare
  re-upsert preserves the standing tally and my own
  answer independently, so a zero tally beside a
  stated answer (or the reverse) erases neither; the
  channel poll meta derives from the message standing
  itself, preservation included, so the channel
  surface and the conversation card state one tally,
  and a channel vote before the update's server id
  lands fetches the newest page and asks for a second
  tap in the egui wording; and a date-only event edit
  shifts an untouched end date by the start date's
  delta before validation, the egui
  `submit_event_edit` rule, with the create form's
  title and submit words joining the EN and ID
  catalogs verbatim (`event.create`,
  `event.create_title`) beside the edit pair. Gate
  once on the worker box (kind-vervet-54406, resumed
  warm, patch gzip sha256 verified identical local
  and box before applying, one compile fix inside
  the gate phase dropping a duplicate own-address
  helper for the standing device-suffix-aware one):
  fmt clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 652 gpui-app tests passed in
  both configurations (650 at the lane head, 2 net
  new; 1 ignored capture with the feature, 2 ignored
  doc tests in both), and the capture run writing
  104 PNG, every report at `missing_tiles=0`. Still
  UNVERIFIED: the live wire against a real account
  (no QR was scanned in this lane), a real GPU
  window, and a voter row seeded before my identity
  was known painting until the next tally recompute
  scrubs it.

- Batch 28 poll and event critique fix, round two
  (over `9835cb0`). Six gaps from the second
  independent critique close against the egui rules:
  an event without an end edits and saves as seeded,
  an empty end time reading as no end with the end
  date beside it ignored, the egui
  `validate_event_draft` rule; the pending poll vote,
  event answer, event edit and channel vote
  snapshots and the registered-secret ledger release
  with the ended session (logout, crash; a lost
  connection keeps them, corrected in round three
  below), the egui `release_in_flight_state` rule, so
  no later failure spends a dead snapshot and a
  restarted backend hears the archive secrets again;
  standing preservation is whole or not at all, only
  a bare re-upsert with no tally and no ballots
  keeping the tally and my own answer, so a stated
  tally without me reads as my retraction from
  another device instead of reviving my ballot beside
  a count that excludes me; the poll and event cards
  cap their fixed 320 and 340 pt measures at the
  stream room a narrow pane leaves, avatar seat and
  failed disc counted, and the capture run adds the
  pair in the mobile portrait framing; the event
  form labels, hints and validation refusals and the
  guest stepper accessibility names join the EN and
  ID catalogs, the form words verbatim from the egui
  catalogs; and a forwarded event starts fresh and
  uncanceled even when the original stands canceled.
  Gate once on the worker box (kind-vervet-54406,
  resumed warm, patch gzip sha256 verified identical
  local and box before applying, one compile fix
  inside the gate phase bundling the stream room
  into one struct for the argument-count lint, tree
  pulled back per chunk with the sha256 verified so
  the commit is the gated tree plus this entry): fmt
  clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 656 gpui-app tests passed in
  both configurations (652 at the round one head, 4
  net new; 1 ignored capture with the feature, 2
  ignored doc tests in both), and the capture run
  writing 106 PNG, every report at
  `missing_tiles=0`, the mobile poll and event pair
  included. Still UNVERIFIED: the live wire against
  a real account (no QR was scanned in this lane), a
  real GPU window, quiz answers from a real payload,
  secret re-registration for a poll archived in an
  earlier session end to end, and an edit across the
  autumn fold hour.

- Batch 28 poll and event critique fix, round three
  (over `0ae0b63`). Two gaps from the third
  independent critique close: a lost connection no
  longer releases the pending poll vote, event answer,
  event edit and channel vote snapshots or the
  registered-secret ledger, because the backend
  reconnects on the same link and a write dispatched
  before the drop still answers with its failure
  event, so the snapshot stands for that settlement
  and the rollback runs; only logout and crash
  release them, the egui rule. And a malformed event
  end date or time reads as the format refusal
  (`event.error_start`), only an end at or before the
  start as the order one (`event.error_end`), the
  egui `validate_event_draft` split. Gate once on
  the worker box (kind-vervet-54406, resumed warm,
  patch gzip sha256 verified identical local and box
  before applying, tree pulled back with the sha256
  verified so the commit is the gated tree plus this
  entry): fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 658 gpui-app tests passed
  in both configurations (656 at the round two head,
  2 net new; 1 ignored capture with the feature, 2
  ignored doc tests in both), and the capture run
  writing 106 PNG, every report at
  `missing_tiles=0`. Still UNVERIFIED: the live wire
  against a real account (no QR was scanned in this
  lane), a real GPU window, and the arrival order of
  a vote failure against a connection drop on the
  real wire.
- Batch 28 chat row menu and multi-select (surface map
  A8). The chat list carries the native row menu the
  egui shell measured: right-click on a row or its hover
  chevron opens Archive, Mute with the 8 hours / 1 week
  / always flyout beside the menu (hover opens it, a
  sibling row drops it, Right enters it, Left and Escape
  step back), Pin, Mark unread or read, Favorite, Add
  to list or Change list opening the label checklist
  (toggles apply at once through the port, the menu
  stays open until dismissed, an empty label set paints
  its honest empty row), Block or unblock on direct
  chats only with no confirm, Clear and Delete behind
  the native title-alone confirms, the clear dialog
  carrying the keep-starred checkbox at the user's last
  choice. Every row settles through the backend port
  dispatch-first with the adapter's pending-snapshot
  rollback; timed mute is the new port verb
  `mute_chat_for` sending the wire `MuteUntil` end the
  egui arithmetic computes, and no success toast speaks
  for a flip. Select chats enters from the list kebab
  only, exactly as native: the bar under the header
  carries close, the live count and bulk archive (which
  unarchives an all-archived selection and says so),
  mute always on the unmuted picks, mark read on the
  unread picks, and a two-click delete whose arm dies
  with the mode or an emptied selection; rows toggle
  with the avatar check disc and picked wash, the row
  menu stays shut while selecting, the selection prunes
  to the visible list on every snapshot rebuild, filter
  or search change, destination change and bulk entry,
  and
  Escape or the close leaves the mode. Menu rows carry
  the egui icon set through the primitives gutter, the
  menu hugs its longest label inside the measured
  184..=244 box and flips up at the window foot, and
  every new string resolves through i18n in both
  locales (25 keys added in this lane, EN and ID
  identical; 23 copied from the egui catalogs, and
  `business.tools` plus `connect.linked_devices`
  coined here because the egui catalogs carry neither
  key, for the shell rows the kebab already carried).
  The capture grows 102 to 106 shots: the row menu and
  Select chats standing over the shell list in both
  schemes. Named deviations: the kebab keeps the extra
  rows this shell already carried after the native row
  set (New group, Starred, Labels for a known business
  account, Select chats, Log out, each with its glyph,
  the menu hugging its longest label inside the egui
  popup range instead of a fixed slab; Business tools
  gated on the same known-business fact); a right-click on
  another row while
  the menu stands closes it instead of re-anchoring in
  one gesture. The independent critic pass closed the
  gaps it found against the egui shell: the keyboard
  walk over the rows (arrows, Home, End and Page keys
  with the focus ring and the focused row scrolled into
  view, Enter opens or toggles, the Menu key or
  Shift+F10 opens the focused row's menu under the row,
  Down from search enters the list), the timed mute end
  standing on the adapter entry, lifting locally at its
  end with no wire event, and surviving a refused
  unmute whole, the label
  checklist rows carrying the egui color dot and accent
  check with the checkbox node and a scroll-capped
  surface, the empty checklist at the egui height with
  the label glyph standing in for the raster pictogram
  until the asset pipeline lands, the clear dialog
  checkbox inside the keyboard
  trap, Select chats in its native kebab slot, the
  submenu expanded state following the flyout, hover
  washing the row-menu highlight and dropping the
  flyout from a sibling row, the dismissal catcher
  owning its click, and the clearing and deleting
  notices resolving through i18n (2 of the 25 keys above).
  The second independent critic pass closed its twelve
  gaps: selection pruning on filter, search, destination
  and bulk entry so bulk never reaches an invisible
  pick; the roster upsert protecting the known mute
  flag and timed end together (a spent end carries as
  unmuted); the check disc centred at the avatar centre
  plus 15; context rows at the measured anatomy (icon
  centre 30, label 52 truncating, WDS ChevronRight at
  right less 18) and checklist rows at theirs (dot
  centre 18, name 40 truncating, 16 pt check at right
  less 16); the native kebab set above; the clear and
  delete dialog cancelling on backdrop click, painting
  its trapped focus ring, and splitting Cancel left
  from the confirm right; clearing and deleting as
  busy notices that stand until the confirming or
  failure report, bulk delete included; the keyboard
  walk entering at the first row from search, Tab and
  Shift+Tab cycling inside menus, flyout and checklist,
  Page stepping the list viewport, the menu anchor
  reading the painted row-list top under the wrapping
  Archived explainer, and the focus ring standing only
  while the list holds focus; the checklist clamped at
  the egui screen margins, capped to the viewport less
  16, with keyboard highlight scrolling its row into
  view; the hover chevron anchoring from its painted
  bounds on the row surface fill; the Block row
  carrying its painted target; and the open chat's
  selected fill standing through Select chats with the
  picked wash over it. The third independent critic
  pass closed its seven gaps: the label checklist
  checks reading the live associations in open-time
  row order, so a toggle and its rollback repaint the
  row they flipped; the own business profile asked at
  link time and on Chats entry with the open kebab
  gaining its business rows when the answer lands;
  the clearing and deleting busy notice owned by the
  pending clear and delete chat ids (single, bulk and
  all-chats sweep), retiring only on its own last
  confirming or failure report, the failure reports
  carrying their chat through the port; the clear
  dialog checkbox click moving the keyboard trap to
  it; the picked wash compositing over the selected
  fill; the menu label truncation reserves at the
  egui 36 pt submenu and 32 pt checklist budgets; and
  the Page step measuring the list viewport above the
  Portrait bottom bar.
  Gate once on the lane box (folk-upstash-localsettle27,
  proud-boxer-80526, reset to the lane head, patch gzip
  sha256 `32686faf` verified identical local and box,
  the formatted tree pulled back byte-identical): fmt
  clean, clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 646 tests
  passed in both configurations (645 at the lane head,
  the focus walk seam 1 new; 1 ignored capture with
  the feature, 2 ignored doc tests), the 106-shot
  capture green with `missing_tiles=0` on every shot
  including the row-menu and Select chats pairs in
  both schemes, box paused after. The second critic
  fix gated once on the same lane box (reset to the
  lane head, patch gzip sha256 `6b3e3a20` verified
  identical local and box, the formatted tree pulled
  back byte-identical, tree diff sha256 `d4ddd075`):
  fmt clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 649 tests passed in both
  configurations (646 at the lane head, the kebab
  gating, checklist placement and mute protection
  seams 3 new; 1 ignored capture with the feature,
  2 ignored doc tests), the 106-shot capture green
  with `missing_tiles=0` on every shot including the
  row-menu and Select chats pairs in both schemes,
  box paused after. The third critic fix gated once
  on the same lane box (reset to 3fc732e, patch gzip
  sha256 `e92cad11` verified identical local and box,
  tree diff sha256 `150a1a7d`): fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 652 tests passed in
  both configurations (649 at the lane head, the
  checklist check, pending busy and picked wash
  seams 3 new; 1 ignored capture with the feature,
  2 ignored doc tests), the 106-shot capture green
  with `missing_tiles=0` on every shot including the
  row-menu and Select chats pairs in both schemes,
  box paused after. The fourth independent critic pass
  closed its nine gaps: dialog focus returning to the
  opener on every exit (Cancel, Confirm, backdrop,
  Escape, the shortcuts close) through one close
  helper; the header kebab and the selection bar as
  real Tab stops in painted order with focus rings,
  accessibility ids and Enter or Space activation, so
  Select chats runs keyboard-only end to end and focus
  lands on the row list on entry and on leave; the
  hover chevron absolute over the snippet line's right
  end at the egui rect, the preview keeping its 38 pt
  truncation reserve, so hover no longer raises the
  text column or shifts the title; hover washing the
  label checklist and kebab rows with the one highlight
  following the pointer, as the row menu already did; a
  refused bulk archive leaving the open pane standing,
  dispatch first as the single row; a row menu or
  checklist whose chat leaves the visible list closing
  on the snapshot rebuild instead of painting stale
  rows; menu dismissal answering every pointer button
  outside the surface and swallowing every button
  inside it and the flyout, middle included; channels
  leaving the chat list entirely (the egui filter rule,
  archived channels in their state folder only) with no
  row menu, no selection pick, no bulk or all-chats
  reach and clear or delete refused at both backends,
  the Channels surface untouched; and the kebab hugging
  its longest label inside the egui 168 to 256 popup
  range, its right edge anchored when the business rows
  land, with the key count above corrected to the 25
  this lane added. Still UNVERIFIED, inherited with
  every earlier menu surface: the egui menu entrance
  motion (the popup fade and scale) has no GPUI motion
  primitive yet, so these menus paint settled; no
  motion was invented in this lane. The fourth critic
  fix gated once on its own lane box
  (folk-upstash-rowmenu28, quiet-sailfish-83289,
  created for this lane, cloned at 30c9789, dev
  packages including dbus and cmake installed, patch
  gzip sha256 `d7267c3d` verified identical local and
  box, the formatted tree hash-identical local and box,
  tree diff sha256 `1cf6a9a2`): fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 660 tests passed in
  both configurations (652 at the lane head, the dialog
  focus, stale menu, dismissal, focus controls, chevron
  overlay, control activation, bulk refusal and channel
  seams 8 new; 1 ignored capture with the feature, 2
  ignored doc tests), the 106-shot capture green with
  `missing_tiles=0` on every shot including the
  row-menu and Select chats pairs in both schemes, box
  paused after. Still UNVERIFIED: every wire
  write against a real linked account (no QR scan in
  this lane), the menu, flyout, checklist and selection
  bar in a real GPU window, and hover chevron paint
  under a real pointer.
  The re-critic pass closed its two gaps: the archived
  channel in its state folder now carries its flag in
  the row snapshot, so it paints no dead hover
  chevron, no check disc and no checkbox node while
  Select chats stands, a stale pick never washes it,
  and the list walk's Enter or Space refuses the pick
  exactly as the pointer toggle door does; and the
  header kebab and selection bar answer Enter or
  Space only while no overlay stands over the list,
  so Space keeps the gallery viewer's play toggle and
  no bulk pick, delete included, fires behind the
  attach menu, a media picker, the camera, the
  account menu, the bug center or the update dialog
  (the dialog, choice, reaction and menu layers
  already answered earlier in the key handler). Two
  observations rode along: the shortcuts dialog
  backdrop closes on a press, the egui rule, with the
  card swallowing its own presses, and the
  focus-registry doc comment stands over
  `focus_entries` again instead of the controls
  struct. The fix gated once on the same lane box
  (folk-upstash-rowmenu28, quiet-sailfish-83289, reset
  to 16861ef, patch gzip sha256 `4fb40943` verified
  identical local and box, the formatted tree pulled
  back with tree diff sha256 `baa9b9b0` identical
  local and box): fmt clean, clippy
  `-p gpui-app --all-targets -- -D warnings` clean
  with and without `headless-shots`, 662 tests passed
  in both configurations (660 at the lane head, the
  archived channel row and overlay control seams 2
  new; 1 ignored capture with the feature, 2 ignored
  doc tests), the 106-shot capture green with
  `missing_tiles=0` on every shot including the
  row-menu and Select chats pairs in both schemes,
  box paused after.
  The next re-critic pass closed its two gaps: the
  header kebab and selection bar answer Enter or
  Space only while the chat-list panel itself paints
  (never on the single-pane conversation page or
  behind a full-screen drawer, where a standing focus
  stop would fire a bulk pick, delete included, on a
  surface nobody can see), the kebab stop answers
  nothing in the Archived destination whose header
  paints the back chevron instead, and the overlay
  gate also covers the emoji panel, an active call
  and the status overlay; and the hover chevron's
  preview truncation reserve is the egui 38 pt right
  limit (the square's left edge 32 pt short of the
  row edge, the preview 6 pt short of that), not
  the 40 pt the earlier pass painted.
  The fix gated once on the lane box
  (folk-upstash-localsettle27, proud-boxer-80526,
  resumed and reset to 1fffa63, patch gzip sha256
  `03691f7a` verified identical local and box, tree
  diff sha256 `2f829b5b` identical local and box):
  fmt clean, clippy `-p gpui-app --all-targets --
  -D warnings` clean with and without
  `headless-shots`, 662 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests), the 106-shot
  capture green with `missing_tiles=0` on every
  shot including the row-menu and Select chats
  pairs in both schemes, box paused after.
  The next re-critic pass found the overlay gate
  still missed two overlays the Chats destination
  can carry in from elsewhere: the channels emoji
  picker, which navigation does not clear and the
  emoji overlay paints over any destination, and
  the profile about dialog, which renders as a
  global modal; both now block the kebab and
  selection bar like every other overlay, and the
  panel-painted and Archived-kebab rules stand as
  pure seams with their own test.
  The fix gated once on the lane box
  (folk-upstash-localsettle27, proud-boxer-80526,
  resumed and reset to 1fffa63, patch gzip sha256
  `0723e05f` verified identical local and box):
  fmt clean, clippy `-p gpui-app --all-targets --
  -D warnings` clean with and without
  `headless-shots`, 663 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests), the 106-shot
  capture green with `missing_tiles=0` on every
  shot, box paused after.
  The exhaustive re-critic pass enumerated the
  whole global overlay stack against the gate and
  found one more carried overlay: the channels
  sheet, which paints full-window over any
  destination, is cleared only by rail navigation,
  and rides into Chats on the shortcut, deep-link
  and reconnect paths that set the destination
  directly; it now blocks the kebab and selection
  bar like every other overlay, and the gate
  comment carries the full enumeration (early
  answers, gated overlays, bottom notices,
  panel-internal sheets, drawer and composer
  popups beside the panel) so a new global
  overlay has a named place to land. The fix
  gated once on the lane box
  (folk-upstash-localsettle27, proud-boxer-80526,
  resumed and reset to 1fffa63, patch gzip sha256
  `5a2d68b0` verified identical local and box):
  fmt clean, clippy `-p gpui-app --all-targets --
  -D warnings` clean with and without
  `headless-shots`, 663 tests passed in both
  configurations (1 ignored capture with the
  feature, 2 ignored doc tests), the 106-shot
  capture green with `missing_tiles=0` on every
  shot, box paused after.
  The next re-critic pass found the list walk itself
  still leaked behind overlays: its arrows, Home, End
  and Page keys, Enter or Space opening or toggling a
  row, the Menu key and Shift+F10 row menu, and Down
  out of the search pill excluded only the attach menu
  and gallery viewer, while the full overlay gate
  covered just the header kebab and selection bar, and
  the chat-list focus stop stands uncleared when an
  overlay opens. The walk now answers under the same
  gate as the controls, panel painted and no overlay
  standing, through one shared seam. Escape also
  released a standing chat selection before peeling
  the bug center, account menu, camera, media picker,
  attach menu or emoji panel over it, so the attach
  menu's and gallery viewer's own Escape keys dropped
  the picks and left the overlay standing; the
  selection branch now sits below every overlay, the
  gallery viewer peels even when it rode into Chats,
  and a seam refuses the release while any of those
  overlays stands. The fix gated once on its own lane
  box (folk-upstash-rowmenu28fix, literate-racer-85512,
  created for this lane, cloned at bfdd846, dev
  packages including dbus and cmake installed, patch
  gzip sha256 `1b9a1a10` verified identical local and
  box, the gated shell.rs sha256 `161e8bb3` identical
  local and box): fmt clean, clippy `-p gpui-app
  --all-targets -- -D warnings` clean with and without
  `headless-shots`, 665 tests passed in both
  configurations (663 at the lane head, the walk gate
  and escape order seams 2 new; 1 ignored capture with
  the feature, 2 ignored doc tests), the 106-shot
  capture green with `missing_tiles=0` on every shot,
  box paused after.
  The next re-critic pass found that Escape claim
  overstated: the selection seam named only seven of
  the twelve overlays in the full enumeration, and
  three of the missing five had no branch above the
  selection at all. The update dialog, which can ride
  over a standing selection when a download finishes
  or the rail entry opens it, had no Escape branch,
  where egui closes it from the backdrop; the
  channels sheet paints full-window over every
  destination but peeled only back on Channels, so a
  sheet carried into Chats by FocusSearch left Escape
  releasing the picks behind it; and a live call had
  no branch either, where egui does nothing to the
  call and holds the press from the conversation
  behind the stage. Escape now closes the update
  dialog in paint order below the menu, closes the
  channels sheet wherever it rode to (its emoji
  picker still peels first), and holds the press
  behind a live call without ending it, above the
  sheet, status and gallery layers the stage paints
  over. The separate seven-field seam is gone: the
  selection gate reads the same twelve-overlay
  enumeration as the control and walk gates, and one
  shared test list enumerates all twelve for the
  three gates, so the enumeration cannot drift apart
  again. The fix gated once on its own lane box
  (folk-upstash-rowmenu28fix, literate-racer-85512,
  resumed and reset to 2b90408, patch gzip sha256
  `3b67b09a` verified identical local and box, the
  gated shell.rs sha256 `dd67a149` identical local
  and box): fmt clean, clippy `-p gpui-app
  --all-targets -- -D warnings` clean with and
  without `headless-shots`, 665 tests passed in both
  configurations (the escape test widened from seven
  overlays to the full twelve, no new test; 1 ignored
  capture with the feature, 2 ignored doc tests),
  the 106-shot capture green with `missing_tiles=0`
  on every shot, box paused after.
  The next re-critic pass found the paint-order claim
  above wrong in two places, and the peel order
  followed the claim instead of the paint. Escape
  peeled in child order, not deferred priority
  order: the menu, attach and account menus paint at
  priority 2 and the emoji pickers at priority 1,
  under the priority 3 update dialog, call stage,
  channels sheet, status, bug, camera and media
  backdrops, yet the early key handlers and the
  escape chain answered the covered menu, attach
  menu and emoji panel first. A finished download
  raises the update dialog over a standing row menu
  without closing it, and an incoming call raises
  its stage over a standing menu, attach menu or
  emoji panel, so the first Escape closed a layer
  hidden under a backdrop and a live call did not
  hold the press while any of them stood; inside
  priority 3 the dialog handler also answered
  before the choice, reaction and about layers
  painted after it. The update dialog therefore
  never sat below the menu in paint order, and the
  channels emoji picker, at priority 1, never sat
  above the channels sheet at priority 3. The same
  pass found the about dialog leaking while its
  save stood in flight: its branch required no save
  running, so the chain fell past the blocked
  selection to the chat search, recording, drawer,
  destination and close-conversation branches
  behind the priority 3 dialog. Escape now reads
  one seam for the whole deferred stack, priority 3
  in reverse child order (about, reaction, choice,
  dialog, update, bug, camera, media, call,
  channels sheet, status), then priority 2 in
  reverse child order (menu, account, attach), then
  priority 1 (channels emoji, emoji): the escape
  chain peels or holds at that layer before any
  body layer answers, the early dialog, choice,
  reaction, menu and attach handlers answer only
  while their layer stands on top, and the chat
  list, gallery and new-chat keys require no
  deferred layer at all. A layer that cannot peel
  holds the press where it stands: a live call as
  before, and an about dialog whose save is in
  flight, the close button's own refusal, instead
  of leaking behind it; the inline profile editor
  holds the same way. The twelve-overlay
  enumeration and its three gates stand unchanged.
  The fix gated once on its own lane box
  (folk-upstash-rowmenu28fix, literate-racer-85512,
  resumed and reset to 213e31e, patch gzip sha256
  `af9d60cc` verified identical local and box, the
  gated shell.rs sha256 `9e27ff03` identical local
  and box): fmt clean, clippy `-p gpui-app
  --all-targets -- -D warnings` clean with and
  without `headless-shots`, 666 tests passed in both
  configurations (665 at the lane head, the deferred
  stack peel order test 1 new, covering the
  menu-under-update and emoji, attach and
  menu-under-call async stacks and the about dialog
  standing on top; 1 ignored capture with the
  feature, 2 ignored doc tests), the 106-shot
  capture green with `missing_tiles=0` on every
  shot, box paused after.
  The next re-critic pass found the focus paths under
  the deferred stack still leaking: the composer entity
  holds its own focus past the shell key handler, so
  typing, editing commands, paste, formatting, mention
  completion and Enter sent behind an async call stage
  or update dialog raised over it, painted text fields
  answered Enter, Backspace and typed text under any
  layer but their own (the chat search pruning the
  selection behind a call, the status reply sending
  behind its stage), and Tab walked the focus registry
  behind every layer whose handler had not already
  taken the press. The shell now tells the composer
  each render whether a deferred layer or a standing
  gate covers it, the folder gate replacing the whole
  window exactly as the app gate does, and the entity
  holds every handler while covered, Escape and Tab
  excepted: those propagate, and the shell, which
  previously dropped them at its focus guard, now
  peels or holds at the covering layer and holds Tab
  under any deferred layer. The emoji panel and attach
  menu are the composer's own popovers and never cover
  it; a picked emoji waits out a cover raised between
  the pick and the frame, the field, emoji, attach and
  mic presses hold while covered (a recording already
  standing still finishes its gesture), and the shell
  event gate is the second line for a press that raced
  the sync, restoring a covered send as the standing
  draft. Painted fields answer only while their owning
  layer stands on top, a body field only with no layer
  standing, through pure seams naming every field's
  owner. The fix gated once on its own lane box
  (folk-upstash-rowmenu28fix, literate-racer-85512,
  resumed and reset to 34322f3, patch gzip sha256
  `7f64e190` verified identical local and box, the
  gated files sha256 `dded2855` and `934ad753`
  identical local and box): fmt clean, clippy
  `-p gpui-app --all-targets -- -D warnings` clean
  with and without `headless-shots`, 668 tests passed
  in both configurations (666 at the lane head, the
  painted field owner and tab registry and composer
  cover seams 2 new; 1 ignored capture with the
  feature, 2 ignored doc tests), the 106-shot capture
  green with `missing_tiles=0` on every shot, box
  paused after. Still UNVERIFIED: the covered
  composer, painted fields and Tab hold in a real GPU
  window under a real pointer and IME, and every wire
  write against a real linked account (no QR scan in
  this lane).
- Batch 28 auth lane (branch `feat/gpui-auth28`, base
  `e41748a`): the surface map A12 cluster wired end to
  end, no anatomy or wording invented; every flow
  follows the egui shell that already sliced native.
  - Pairing code: the phone form seeds from the shared
    country table (moved to `core::countries`, the egui
    file is a shim), locale country preselected with
    the egui Indonesia fallback, picker search filters
    the full roster, typed number edits through the
    shell text seam, and Next dispatches the wire
    `ConnectPairCode` with the composed digits. The
    `PairCode` answer lands on the standing tiles; the
    egui three-minute expiry sweep retires a stale code
    and names the expiry once. An empty number refuses
    in the connect strings before any dispatch; the
    demo backend refuses and invents no code.
  - Passkey: the ceremony extracted to the shared
    `crates/passkey` (request parsing, Linux
    `libwebauthn` engine, assertion assembly, ceremony
    slot and channel bridge; the egui paths are shims,
    its tests moved with it). `PasskeyRequired` arms
    the standing gate and retires any stale ceremony,
    the transport choice starts the ceremony thread
    with the platform engine, progress and the PIN
    prompt paint through the standing snapshot, the
    PIN draft is digits-only, masked, wiped on answer
    or cancel and never stored, a produced assertion
    submits only while its gate stands (the live
    adapter latches the stage and refuses a stale
    submit or confirm), `PasskeyConfirmation` shows
    the code or confirms at once under
    `skip_handoff_ux`, and `PasskeyFailed` settles in
    the egui stage words without unsettling a linked
    session. Off Linux the engine fails honestly, the
    egui standing.
  - Multi-account: the switcher lists this binary's
    stored slots from the shared registry labels plus
    the slot directories holding a session store,
    current included, unlabelled slots painting the
    stored-account words. Switch parks the running
    session (`Shutdown`, never the unlinking
    disconnect) and respawns the named slot through
    the host factory; add account pairs fresh in a
    fresh `gpui-<n>` slot with the parked account as
    the way back, and Back cancels back to it. The
    registry write preserves every other line. The
    slot namespace is two-sided: this binary keeps
    its own slots (`gpui`, `gpui-<n>`) inside the
    shared data directory and never lists or opens
    the egui binary's `default` or `account-<n>`
    slots, and the egui roster filters the `gpui`
    namespace out of its discovery, registry parse
    and switch the same way, preserving the GPUI
    registry lines verbatim on rewrite, so the two
    binaries can never run one session store at
    once; accounts added in one shell do not appear
    in the other.
  - Crash, bug report, demo, quit: the wire `Crashed`
    lands in the bug log and the crash dialog over
    whatever stands, restart offered only when the
    supervisor budget was spent, a restarted worker
    re-pairs behind the dialog and its fresh QR
    dismisses it. Report opens a prefilled issue over
    scrubbed text and settles the entry the egui way
    (the crash entry, recorded as a crash and settled
    by its fingerprint, dismisses; an error moves to
    Reported);
    report-all bundles the visible entries. Try demo
    parks the live slot and exit resumes it; a plain
    demo launch exits to the connect screen naming
    the demo state. Quit quits. Start fresh confirms
    in the egui wording first, then the host sets the
    slot's session store and archive aside (moved,
    never deleted) and spawns it empty, scoped to
    this binary's slot. A failed respawn connect parks
    on the failed phase with the inline start error.
  - i18n: the connect strings table gains its full
    Indonesian half (egui catalog wording copied where
    a key exists, authored in the same voice where the
    GPUI surface folds elsewhere), exhaustive by
    construction so a new field cannot silently paint
    English; the start-fresh confirm joins the core
    tables from the catalogs, key-identical. The
    `unavailable` toast sentence and its action names
    stayed English then; batch 30 (A18) localizes
    them.
  - Shots: connect-code, connect-passkey and
    crash-dialog join in both schemes (the pairing
    code and crash summary are labelled fixtures
    painting anatomy, never a real link), and the
    connect screen joins the Indonesian pass.
  - Gate on the lane box (folk-upstash-auth28,
    keen-catfish-56109, created for this lane after
    the assigned box refused resume, tree transferred
    as a binary patch from `e41748a` with the gzip
    sha256 verified identical local and box before
    applying): fmt clean, clippy `--all-targets
    -D warnings` clean for gpui-app in both
    configurations (default and `headless-shots`) and
    for passkey, core and app, 599 gpui-app tests
    passed in both configurations (590 at batch 26;
    1 ignored capture with the feature, 2 ignored doc
    tests), 14 passkey tests, 274 core tests, 1676 app
    tests with 5 ignored (the passkey suite now counts
  under its own crate), and the capture wrote 96 PNG
    (88 before: connect-code, connect-passkey and
  crash-dialog in both schemes, plus the connect
    screen in Indonesian in both schemes) with
    `missing_tiles=0` on every shot. Still UNVERIFIED: a live
    pairing code, passkey ceremony and account switch
    against a real linked account (no QR scan or live
    session in this lane), the authenticator transports
    on real hardware, the connect and crash paint in a
    real GPU window, and Windows or macOS runtime of
    the slot respawn and quit paths.
  - Independent critic round: a late passkey event no
    longer forces the connect destination over a
    linked session; a dispatched pairing-code request
    arms the shown latch at once (waiting tiles paint,
    no second dispatch while a code stands); minting
    an added account counts every slot directory on
    disk as taken, so an archive-only directory is
    never inherited; crash restart keeps its dialog
    when no factory stands, and reporting the standing
    crash settles its bug-log entry and dismisses it.
    Critic gate on the same box (patch gzip sha256
    verified identical local and box): fmt clean,
    clippy gpui-app `--all-targets -D warnings` clean
    in both configurations, 599 gpui-app tests passed
    in both, capture 96 shots with `missing_tiles=0`
    asserted per shot.
  - Independent critic round two (the nine-gap fix):
    a refused pairing code forwards as a scrubbed
    pairing failure and settles the failed phase with
    the latch reset, the egui Error arm; a temporary
    ban and an expired QR settle the banned and
    failed phases the egui way, a standing or
    outstanding code outliving the QR budget; start
    fresh aborts with the egui notice when the move
    aside fails, moves `db.key` only when no other
    slot's database stands on it, clears the slot's
    registry label, and a real session whose key
    cannot load fails closed with the egui words
    instead of spawning on a placeholder key (the
    fake/demo path keeps its placeholder, opening no
    database); a failed switch keeps the slot it came
    from as the way back and the connect screen
    carries the account switcher in its brand bar
    while other accounts stand; a crash over a linked
    session raises the dialog only and never
    overwrites the linked phase; a failed
    `skip_handoff_ux` confirmation retires the
    ceremony and settles the confirmation-failed
    stage words; the connect, account-switcher and
    crash surfaces are keyboard-complete (focus stops
    per painted control in painted order, role and
    label nodes on every control, Enter and Space
    activation, fields focused by Tab, the crash
    dialog trapping Tab with Escape closing it and
    focus returning). Recorded deviation:
    settling a pairing failure, ban or QR expiry
    also retires a standing passkey gate so the
    failure paints, where egui leaves its stage
    standing. Critic gate on the same box (patch
    gzip sha256 verified identical local and box,
    formatted tree pulled back hash-identical): fmt
    clean, clippy `--all-targets -D warnings` clean
    for gpui-app in both configurations and for app,
    609 gpui-app tests passed in both configurations
    (599 before this round; 1 ignored capture with
    the feature, 2 ignored doc tests), 1677 app tests
    with 5 ignored, and the capture wrote 96 PNG
    with `missing_tiles=0` on every shot. Still
    UNVERIFIED: the
    live behaviours above against a real account,
    and keyboard and screen-reader operation in a
    real window; the seam tests prove the stops,
    actions and settlements only.
  - Independent critic round three (the five-gap fix):
    the humanized error table moved to the shared
    `core::error_text` seam keyed by locale key, both
    shells translating the same key, so the
    pairing-failure notice speaks the fixed sentence
    in the shell locale (the error keys joined the
    core tables from the catalogs, and the calls
    table's local copy retired into them) while the
    failed phase keeps the scrubbed server words; the
    three settles retire the passkey gate uniformly
    (QR expiry retires the ceremony slot in the shell
    and, under the same settle guard, the stage latch
    through the port, a pairing failure retires the
    latch, as the ban already did); a start fresh keeps `db.key` while
    any other slot's archive stands on it, an
    archive-only slot included; the account switcher
    traps Tab in its own focus group under a dialog,
    opens with focus on its first row and returns
    focus on close, so the connect controls behind it
    are unreachable while it stands; every crash
    dismissal runs one close helper that returns
    focus, the report and auto-dismiss paths
    included; the older entries' whitespace churn
    from round two is restored, and the
    connect-accounts shot joins both schemes with
    the brand-bar switcher pill standing. Critic
    gate on the same box (patch gzip sha256 verified
    identical local and box, formatted files pulled
    back hash-identical): fmt clean, clippy
    `--all-targets -D warnings` clean for gpui-app in
    both configurations and for app, 611 gpui-app
    tests passed in both configurations (609 before
    this round; 1 ignored capture with the feature,
    2 ignored doc tests), 1677 app tests with 5
    ignored, 275 core tests, and the capture wrote
    98 PNG with `missing_tiles=0` on every shot.
    Still UNVERIFIED: the live behaviours above
    against a real account, and keyboard and
    screen-reader operation in a real window; the
    seam tests prove the stops, actions and
    settlements only.
  - Independent critic round four (the linked-ban and
    latch-guard fix): a QR expiry no longer retires
    the passkey stage latch in the live adapter, where
    a standing or outstanding pairing code keeps its
    gate; the shell retires the latch through the
    port only when its settle guard fires. A
    temporary ban over a linked session keeps the
    linked phase and names itself in the chat list
    banner, the egui surface, instead of re-raising
    the connect gate; a worker crash names itself in
    the same banner's terminal voice instead of a
    plain offline. Enter and Space refuse to activate
    connect, account or crash stops behind the bug
    center or update dialog. Critic gate on the same
    box (patch gzip sha256 verified identical local
    and box, PARITY hunk excluded on the box, docs
    only): fmt clean, clippy `--all-targets
    -D warnings` clean for gpui-app in both
    configurations and for app, 611 gpui-app tests
    passed in both configurations, 1677 app tests
    with 5 ignored, 275 core tests, and the capture
    wrote 98 PNG with `missing_tiles=0` on every
    shot. Still UNVERIFIED: the
    live behaviours above against a real account, and
    keyboard and screen-reader operation in a real
    window; the seam tests prove the stops, actions
    and settlements only.
  - Independent critic round five (ten gaps settled
    after the gpui integration merge): Escape on the
    connect surface closes the country picker first
    and otherwise holds while the pairing gate stands;
    adding an account from the demo mints a slot past
    the on-disk roster instead of colliding with it;
    Manage profiles opens the account switcher, then
    settings home from inside it; the switcher closes
    on an outside click and through
    `close_account_switcher`; the chat list banner
    Retry dispatches per connection state through the
    port reconnect; `AccountRestricted` is wired from
    the live adapter to a catalog notice in both
    locales; the passkey attempts and logged-out
    strings speak the i18n catalog; `is_gpui_slot`
    folds case before it judges a slot name; and
    MODULES.md names the passkey crate's real backend
    dependency. Critic gate on the same box (patch
    gzip sha256 verified identical local and box):
    fmt clean, clippy `--all-targets -D warnings`
    clean for gpui-app in both configurations and
    for app, 664 gpui-app tests passed in both
    configurations, 1677 app tests with 5 ignored,
    275 core tests, 14 passkey tests, and the capture
    wrote 112 PNG with `missing_tiles=0` on every
    shot. Still UNVERIFIED: the live behaviours above
    against a real account, and keyboard and
    screen-reader operation in a real window; the
    seam tests prove the stops, actions and
    settlements only.
  - Independent critic round six (the local-day and
    slot-identity fix): the restriction notice names
    its end day on the reader's local grid through
    `live::local_utc_offset_seconds` and
    `calls::local_day`, each instant reading its own
    zone offset, so an end at 17:30 UTC names the
    next day at UTC+8 and reads Hari ini then Kemarin
    on the local boundary, the egui `fmt_day_in_zone`
    rule; slot identity folds case everywhere it is
    judged through `backend::same_gpui_slot`
    (corrected in round seven below: the fold is the
    platform file system's, not every platform's) (registry
    parse, record and clear, taken, discover merging
    a `GPUI-2` folder with its `gpui-2` registry line
    into one switcher row under the folder casing,
    the first slot sorting first under either casing,
    the other-database key check, the switch decision
    reading a folded target as already current, the
    way-back filter, and the switcher and
    other-accounts filters), so one store never paints
    two rows and picking the running slot never
    respawns over it; navigation closes the country
    picker and `connect_escape` only closes it while
    the connect screen stands, so a picker left open
    behind a move to the chats, the demo or a linked
    landing never eats an Escape invisibly. Critic
    gate on the same box (patch gzip sha256 verified
    identical local and box, formatted files
    hash-identical pulled back): fmt clean, clippy
    `--all-targets -D warnings` clean for gpui-app in
    both configurations and for app, 665 gpui-app
    tests passed in both configurations (664 before
    this round; 1 ignored capture with the feature,
    2 ignored doc tests), 1677 app tests with 5
    ignored, 275 core tests, 14 passkey tests, and
    the capture wrote 112 PNG with
    `missing_tiles=0` on every shot. Still
    UNVERIFIED: the live behaviours above against a
    real account, keyboard and screen-reader
    operation in a real window, and the rail avatar
    toggle against the switcher's outside-click
    dismissal, whose dispatch order no static reading
    proves and for which no guard pattern stands
    elsewhere in the shell menus to copy; the seam
    tests prove the decisions and settlements only.

  - Independent critic round seven (the double-offset,
    platform-identity and stale-picker fix): the
    restriction notice takes now on the model's
    wall-clock grid in minutes, the value the call
    site feeds from `now_minutes`, so the zone offset
    folded into that grid by the live adapter is
    never applied a second time and a Makassar end
    at 17:30 UTC names 15 November from that morning,
    then Hari ini and Kemarin on the local boundary;
    `backend::same_gpui_slot` follows the egui
    `same_slot_id` rule through
    `CASE_INSENSITIVE_SLOT_FS`, folding case only on
    Windows and macOS, while `is_gpui_slot` keeps
    folding the namespace on every platform, so on
    Linux a `GPUI-2` folder and a `gpui-2` folder
    stay two stores with two switcher rows, two
    registry labels, a switch to the twin that
    respawns instead of reading already-current, and
    a start fresh whose shared-key check still sees
    the twin store standing; a pairing-code dispatch
    closes the country picker with the tiles, a
    landed link settles the phone form through
    `settle_phone_form_on_link`, and the logout
    landing reseeds the form, so no picker paints
    open on the connect screen after linking and
    logging out. Critic gate on the same box (patch
    gzip sha256 verified identical local and box,
    formatted files hash-identical, PARITY hunk
    excluded on the box, docs only): fmt clean,
    clippy `--all-targets -D warnings` clean for
    gpui-app in both configurations and for app,
    666 gpui-app tests passed in both configurations
    (665 before this round; 1 ignored capture with
    the feature, 2 ignored doc tests), 1677 app
    tests with 5 ignored, 275 core tests, 14
    passkey tests, and the capture wrote 112
    PNG with `missing_tiles=0` on every shot. Still
    UNVERIFIED: the live behaviours above against a
    real account, the folding branch of slot
    identity on a Windows or macOS file system (the
    gate box is Linux; both modes are unit-tested
    through `same_gpui_slot_on`), and keyboard and
    screen-reader operation in a real window; the
    seam tests prove the decisions and settlements
    only.
  - Independent critic round eight (the connect text
    target settle): a connect field keeps the keyboard
    only while it paints, settled through
    `connect_text_target_after` at every transition
    that takes it off screen (a landed link, the
    logout landing, the tiles landing or dispatching,
    the passkey gate, confirmation and failure, a
    pairing failure, a ban, a QR expiry, a worker
    crash, the code expiry sweep, a finished ceremony
    and a pair-mode switch), so typing and Enter never
    edit or re-dispatch a form behind the chats, the
    tiles or the passkey panel, while a reconnect over
    the chats keeps a standing chat search; opening
    the country picker clears the standing query and
    lands the keyboard in its search, the egui
    selector and combobox rules, and closing it by
    toggle, Escape or a pick re-homes the keyboard and
    its focus stop to the number field; a modal over
    the connect screen (the crash dialog, the account
    switcher, the bug center, the update dialog) or
    the failed-start prompt replacing the form counts
    as covering it, so no connect field, PIN included,
    edits or dispatches behind the surface that owns
    the keyboard. Critic gate on the same box
    (folk-upstash-auth28, keen-catfish-56109, resumed;
    patch gzip sha256 verified identical local and
    box, shell.rs hash-identical after applying,
    PARITY hunk excluded on the box, docs only): fmt
    clean, clippy `--all-targets -D warnings` clean
    for gpui-app in both configurations and for app,
    673 gpui-app tests passed in both configurations
    (666 before this round; 1 ignored capture with
    the feature, 2 ignored doc tests), 1677 app
    tests with 5 ignored, 275 core tests, 14 passkey
    tests, and the capture wrote 112 PNG with
    `missing_tiles=0` on every shot. Still
    UNVERIFIED: the live behaviours above against a
    real account, and keyboard and screen-reader
    operation in a real window, the picker focus
    landing and modal keyboard ownership included;
    the seam tests prove the decisions and
    settlements only.
- Batch 28 settings wire, critic round two (lane
  `feat/gpui-settings-wire28`, batch 27 `gpui`
  `422bbba` merged in, union resolution keeping both
  sides of the three conflicted files): Escape from
  a drilled settings page now dispatches the header
  Back action itself instead of applying it to the
  state alone, so the standing field edit ends (a
  dictionary edit on Chats cannot keep swallowing
  typing on the root page), landing back on the root
  refocuses its search field with its typing target,
  a door drilled past its page walks parents before
  exiting, and Back out of a standing setup prompt
  abandons it with the entry wiped. The app lock
  setup prompt traps Tab on its own stops alone, the
  egui code prompt modal: the composed registry
  holds only the prompt controls and the header back
  stop in the dialog group, a ring stranded outside
  resolves into the trap, Enter and Space dispatch
  the stop under the ring, and the password field
  keeps typing whole beside the modal keys. Focus
  landing on a drilled or door page names the header
  back stop the page registers, never an unpainted
  panel stop, and a ring naming a stop the painted
  page no longer registers resolves to that page's
  first stop. Three seam tests drive the dispatch
  paths: the Escape to Back chain with its field
  edit end and root landing, the setup trap walk
  with its key dispatch, and the landing stop
  against the composed registry. Gate on the lane
  box (busy-heron-62096, resumed, tree transferred
  as a binary patch from the batch 26 base with the
  gzip sha256 verified identical local and box
  before applying): fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 663 gpui-app tests passed in
  both configurations (660 from the union of the
  two lanes, 3 new; 1 ignored capture with the
  feature, 2 ignored doc tests in both), 27 video
  tests, 1687 app tests passed with 5 ignored.
  Still UNVERIFIED: the trap, the landing ring and
  the Escape path in a real GPU window with a screen
  reader and IME, and everything the batch 27 and
  batch 28 entries above name.
- Batch 28 settings wire, critic round three (lane
  `feat/gpui-settings-wire28`): the focus registry
  now rebuilds at the end of render, after the body
  and overlays painted and collected that frame's
  settings and About stops, instead of before the
  paint from the previous frame's stops. A cold
  Theme or About door landing keeps its ring on the
  header back stop the first frame registers rather
  than resolving onto the unpainted panel stop, and
  the app lock setup trap on its first frame holds
  only the prompt stops that frame painted. The
  setup stop test names the prompt controls
  explicitly (dial, clear, delete, Continue,
  password field and reveal, password toggle,
  Cancel, header back) instead of the whole app
  lock id prefix, so the idle page's enable, lock
  now and change code stops can never enter the
  trap or take an Enter meant for a painted stop.
  Back and Escape out of the profile editor land on
  the root search field with its typing target,
  the same root landing every other page gets,
  instead of the editor branch returning early with
  typing stranded. Two tests drive the paths: the
  first frame in order (transition lands the ring,
  paint collects the stops, rebuild composes them,
  a full Tab walk cycles only painted prompt stops
  and Enter dispatches each walked stop), and the
  profile Back step onto the root search. Gate on
  the lane box (busy-heron-62096, resumed, shell
  patch gzip sha256 verified identical local and
  box before applying, formatted shell sha256
  identical after): fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 665 gpui-app
  tests passed in both configurations (663 before,
  2 new; 1 ignored capture with the feature, 2
  ignored doc tests in both), 27 video tests, 1687
  app tests passed with 5 ignored. Still
  UNVERIFIED: the first-frame trap, the door
  landing ring and the profile root landing in a
  real GPU window with a screen reader and IME, and
  everything the earlier batch 28 entries name.
- Batch 28 settings wire, critic round four (lane
  `feat/gpui-settings-wire28`): the round three
  entry overstated the About dialog. The rebuild
  resolved the ring before the dialog stops joined
  the entries, so opening the dialog moved the ring
  off its thought field onto the header back stop
  behind the modal, and Enter left the profile with
  the dialog still open. The composition now runs
  through one seam, `frame_focus_entries`, which
  joins the About stops in dialog group before
  resolving; a ring stranded while the dialog stands
  (its emoji picker closed under the walked cell)
  resolves to the trap's first stop, never to a page
  stop behind the modal. A resolve also reports the
  moved ring, and render notifies once more so the
  resolved stop paints its ring before Enter can
  dispatch it: a drill that strands the root ring
  and a setup dial-to-password switch with Continue
  unready both resolved to the header back stop
  behind a frame that painted no ring there, with no
  poll repaint guaranteed. The owed frame cannot
  loop, because the resolved stop is one the painted
  frame registered and rebuilding the same stops
  resolves nothing. The first-frame and profile Back
  tests now drive that same seam instead of composing
  helpers by hand, and one new test covers the About
  ring, the trap walk, the stranded cell, and the
  moved-ring report settling in one frame for the
  drill and setup cases. The render call site order
  itself (paint, rebuild, notify on a moved ring)
  has no unit seam; it stands proven by reading that
  one call site, not by a test, and a headless shell
  render asserting it stays owed. Gate on the lane
  box (busy-heron-62096, resumed, fresh clone at
  `fcbc4bf`, shell patch gzip sha256 verified
  identical local and box before applying, formatted
  shell sha256 identical after): fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 666 gpui-app tests
  passed in both configurations (665 before, 1 new;
  1 ignored capture with the feature, 2 ignored doc
  tests in both), 27 video tests, 1687 app tests
  passed with 5 ignored. Still UNVERIFIED: the About
  ring, the owed repaint and the trap in a real GPU
  window with a screen reader and IME, and
  everything the earlier batch 28 entries name.
- Batch 28 settings wire, critic round five (lane
  `feat/gpui-settings-wire28`): the keyboard gap the
  first verdict named stands closed at `61da09d` by
  reading every dispatch path whole. A settings
  button stop dispatches Enter and Space ahead of a
  standing field edit, the walk ends the edit when it
  lands on a button and hands typing to the field
  stop it lands on, every painted settings text field
  (search, profile name and About, gradient hex,
  dictionary, app lock password) carries a registry
  stop, the setup prompt traps Tab on its painted
  stops with Enter and Space dispatching the stop
  under the ring, the About dialog traps the same
  way, and Escape walks the header Back dispatch.
  Three gaps beside that class closed this round.
  The settings group sorted after the conversation
  and composer in Tab order though the panel paints
  left of them, so Shift+Tab from the first settings
  stop landed in the composer; the group now sorts
  with the panel it replaces, rail then settings
  then conversation then composer. Activating a
  settings control never moved the ring onto it, so
  Tab and Enter after a tap answered the stop the
  walk last stood on; activation now names the
  painted stop dispatching that action, segment
  groups by any segment and the About stops ahead
  of the page behind them, with field and landing
  handlers still overriding where they name a stop.
  An About emoji or duration pick closed its picker
  under the walked cell and the ring resolved onto
  the dialog close stop, whose Enter discards the
  dialog; the pick now returns ring and typing to
  the thought field. Gradient editor save, cancel
  and Escape return the ring to the gradient row
  that opened the editor, and profile editor and
  About dialog cancel and confirm return it to the
  profile row, instead of resolving onto the header
  back stop. One test covers the panel Tab order
  against a standing conversation, the activation
  stop lookup, and the return landings. Gate once
  on the lane box (busy-heron-62096, resumed, patch
  gzip sha256 verified identical local and box
  before applying, formatted shell and a11y sha256
  identical after): fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 667 gpui-app tests
  passed in both configurations (666 before, 1 new;
  1 ignored capture with the feature, 2 ignored doc
  tests in both), and the capture run writing 102
  PNG with `missing_tiles=0` on every report. Still
  UNVERIFIED: the Tab order, click ring and focus
  returns in a real GPU window with a screen reader
  and IME, the ring while an async profile save
  stands (the editor stops rest while saving, so
  the ring resolves to the header back stop until
  the save settles), and everything the earlier
  batch 28 entries name.

- Batch 28 integration gate (the four lanes above
  merged over batch 27 `422bbba`, poll and event then
  chat row menu then auth then settings wire). The
  merged seams needed fixes before the gate stood:
  the auth crash dialog joined the row menu lane's
  deferred Escape stack at its painted priority
  (after the bug center, before the update dialog)
  and the chat-list overlay enumeration, so Escape,
  the covered composer, Tab and the list keys answer
  to it like every other modal; the connect, passkey
  PIN and dictionary fields joined the painted-field
  layer table as body fields, the settings button and
  stop dispatch and the dictionary editor hold under
  a covering layer, and the account switcher closes
  through the focus-restoring path on every door.
  The gate then found a duplicated pane width field
  where the poll card cap and the doodle bounds met,
  six settings focus tests still calling the focus
  registry without the chat-list controls argument,
  and the received-message event past the large
  variant bound once the poll and event standings
  landed on the message, now boxed. Gate once on
  the worker box (keen-catfish-56109, resumed warm,
  tree transferred as binary patches from the box
  base with the gzip sha256 verified identical local
  and box before applying; the first run filled the
  box disk mid-capture and the affected parts reran
  after clearing the incremental cache): fmt clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, clippy
  `-p app --all-targets -D warnings` clean, 755
  gpui-app tests passed in both configurations (637
  at batch 27, 118 net new: poll and event 21, row
  menu 31, auth 36, settings wire 30; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both), 1668 app tests passed with 5 ignored, 275
  core tests, 14 passkey tests, 9 spell tests, and
  the capture run writing 120 PNG (102 at batch 27,
  the poll and event cards 4, the row menu and
  Select chats 4, the auth surfaces and Indonesian
  connect repaint 10), every report at
  `missing_tiles=0`. Still UNVERIFIED: everything
  the four lane entries above name, none of it
  re-proven by this gate, which proves the seams
  and the paint layout only.

- Batch 29 message info and select messages lane
  (branch `feat/gpui-msginfo29`, base `b4c069a`): the
  two surfaces the batch 27 menu lane left uncarried.
  Message info stands in the message menu after Pin
  under the egui gate whole (my own message, never a
  channel post, never a tombstone), and opens the
  centred panel the egui popup paints: the message
  itself as a mini bubble over the per-person receipt
  sections (Read by, Played by, Delivered to, then the
  aggregate status rows), derived in the pure
  `msginfo` seam from identity the receipts actually
  carry. A person row exists only for a named actor,
  or for an actor-less receipt in a direct chat naming
  its one other person; actor-less group, channel and
  broadcast receipts stay aggregate lines, a reader or
  player leaves the delivered list, and a repeated
  receipt updates its row in place. The history rides
  one port read, `message_receipts`: the live adapter
  files every wire receipt into the bounded log the
  egui session keeps (32 entries a message, 4,096
  histories, oldest first out, and a message leaving
  the mirror forgets its history whole, log and order
  together, on delete, clear, chat delete and channel
  revoke alike, the channel revoke forgetting without
  condition so a receipt filed before its post ever
  upserted leaves no orphan history for a reused wire
  id to inherit) and resolves actor
  addresses to display labels at that boundary, never
  a raw JID; the demo backend answers one labelled
  fixture history for its seeded own read message so
  the sections paint in demo through the same read.
  With no section standing the panel states the
  message's delivery rung and the live-only note,
  never invented people or times. One member's named
  group Read now caps the ticks at Delivered, the
  egui group rule, while the panel still names the
  reader, and a Played or PlayedSelf receipt rises
  the ticks to Read, the egui receipt rule, under
  that same group cap for a named member. The panel
  is its own surface over the modal backdrop at the
  choice dialog's deferred priority: Escape, the
  header X and a backdrop click close it; the X is a
  real focus stop with the ring, Tab and the arrows
  trap onto it in the registry's dialog group, and
  Enter or Space closes only while it holds the
  ring, focus returning to the opener on close; the
  card yields on small windows by the egui geometry
  (272 content preference through
  `dialog_content_width_for`, scroll capped at
  `min(300, height - 180)`); the composer and text
  fields hold under it, and search, the profile
  drawer and a chat switch clear it, the egui
  clearing rules. Select messages stands in the
  direct and group header menu after Mute, before the
  closing separator, never in a channel or broadcast
  menu; that seat is not yet the egui position, which
  puts Disappearing and Add to favorites between Mute
  and Select messages, rows another lane still owes.
  While it stands the bar under the header carries
  close, the live count and Copy, Star and Delete in
  native order, disabled at an empty pick; the bar
  and every bubble pick are focus stops in painted
  order (close, Copy, Star, Delete while picked,
  then the picks in conversation order) with rings,
  Tab or Shift+Tab landing on a pick revealing its
  row in the bottom aligned stream first, so the
  oldest pick never rings outside the viewport, and
  Enter or Space toggles a pick or fires the bar
  action, so the mode runs keyboard-only; a ring
  stranded by an emptied pick, an ended mode or a
  pane that stopped painting resolves against the
  whole registry in Tab order, onto the bar close,
  the conversation, or the first standing stop, and
  clears when no stop stands, never naming a stop
  the frame does not paint; every
  bubble carries its checkbox disc and a picked
  bubble stands under the egui wash (accent alpha 36
  over a rect expanded 3 pt past the bubble, the
  focused pick ringed on that same rect), a bubble
  tap toggles the pick, and every inner bubble action
  (voice, video, poll, event, join link) stands
  suppressed at the dispatch seam. Copy joins the
  visible text in conversation order with view-once
  captions and deleted bodies redacted, keeps the
  mode standing and toasts; star reaches only the
  unstarred picks through the menu's own toggle, so
  bulk star never unstars; delete arms on the first
  tap with the confirm label and deletes for me on
  the second, any pick change or prune disarming it.
  The mode is bound to its chat, prunes picks whose
  messages leave, and leaves by its close, Escape
  (under every deferred overlay, which peels first),
  a chat switch, or a settled bulk star or delete.
  The locale tables gain the seven selection and
  live-only keys in both locales. Gate once on the
  lane box (folk-upstash-msgmenu27, kind-vervet-54406,
  resumed and reset to the `b4c069a` base, the lane
  tree transferred as a binary patch with the gzip
  sha256
  `50987dfbe880decf64eaba3fc54588adb1ad678b58596c527e9ba03c2f1171d6`
  verified identical local and box before applying): fmt
  clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 766 gpui-app tests passed in both
  configurations (755 at batch 28, 11 new; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both), and the capture run writing 124 PNG (120 at
  batch 28, Message info and Select messages in both
  schemes), every report at `missing_tiles=0`. The
  critic fix round (keyboard stops and rings for the
  bar and picks, the real Message info focus trap,
  the honest header-menu seat above, responsive panel
  geometry, the expanded alpha wash, per-message
  receipt forget, Played rising to Read) gated once
  on the same lane box, resumed and reset to the
  `b4c069a` base with the fix tree transferred as a
  binary patch, gzip sha256
  `0d19aad4bb09b193dcc802c84bcc35ba1ffbdb57197557802852f70d9e9e4f4b`
  verified identical local and box before applying,
  the box paused after: fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 773 gpui-app tests
  passed in both configurations (766 before the fix
  round, 7 new; 1 ignored capture with the feature,
  2 ignored doc tests in both), and the capture run
  writing 124 PNG, every report at `missing_tiles=0`.
  The re-critic fix round (Tab revealing the pick row
  it lands on, the channel revoke forgetting an orphan
  receipt history without condition, a stranded ring
  resolving against the whole registry or clearing)
  gated once on the same lane box, resumed and reset
  to the `b4c069a` base with the fix tree transferred
  as a binary patch, gzip sha256
  `32be1cbea95dc66907b2f7f88a745a2b7bfbd1c10a9a245ee0ee0794c493e923`
  verified identical local and box before applying,
  one rustfmt spot then applied identically on both
  sides, the box paused after: fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 775 gpui-app tests
  passed in both configurations (773 before the round,
  2 new; 1 ignored capture with the feature, 2 ignored
  doc tests in both), and no capture run, the round
  changing no painted surface.
  Still UNVERIFIED: receipt histories against a
  real linked account (no QR scan in this lane; the log is
  session state, so a restart starts it empty and the
  panel falls back), bulk copy, star and delete
  settlement on the wire, the panel, bar and discs in
  a real GPU window with a screen reader, and a
  keyboard-only walk of the picks and the panel trap
  in that window (the registry stops, rings, pick
  reveal, stranded resolve and activation are
  unit-proven, not yet walked live).
- Batch 29 rich text lane (branch `feat/gpui-richtext29`
  over batch 28 `b4c069a`): bubble bodies, media and
  document captions, and reply quote previews paint
  WhatsApp rich text instead of the raw markers. The
  `rich_text` module follows WA Web's eight formats:
  `*bold*`, `_italic_`, `~strikethrough~`, single-backtick
  inline code, inline triple-backtick monospace (content
  may span lines and stays literal, a language word is
  content, and monospace inside a quote or list item
  stays inside that block), `* `/`- ` bulleted items,
  `1. ` numbered items (one or two digits, never zero,
  the author's own number paints), and `> ` block quotes
  with the 3 px deemphasized bar. Markers count only at
  a word boundary in the WA Web format regex class
  (whitespace, punctuation and symbols, read in the
  local bundle): `a_b_c`, `snake_case`, `2*3*4`, and a
  marker glued to CJK or Arabic letters stay literal,
  while `_` bounds an adjacent format and a link glued
  to CJK or Arabic text still linkifies. A closer candidate that runs into a word ends
  the search, so adjacent formats each paint their own
  run and no opener pairs with a distant marker; formats
  nest and combine (`*_text_*` is bold and italic at
  once, a link or mention inside a bold run keeps the
  bold, code content never nests, and format content
  never holds its own marker, so `*hello *world*
  again*` bolds only `world`). The marker neighbour
  class (whitespace, punctuation and symbols) reads off
  the neighbour's Unicode general category, so every
  combining mark and format character binds a marker,
  Indic virama and nukta, Tamil pulli, supplementary
  variation selectors, soft hyphen and Mongolian vowel
  separators included. The parse is linear in the
  sender-controlled body with a small constant: a link
  attempt validates its authority before scanning any
  path, the authority scan is capped at 512 characters
  and a failed scan records the span it proved,
  walking its run once from the right to the first
  later start that could still succeed, so starts
  inside it never rescan it (alternating a
  boundary-script letter with an ASCII letter otherwise
  starts an authority scan every two characters,
  segmented into runs of any length included, linear
  with a freeze-sized constant on the preview path; no
  run length skips the walk, since a length threshold
  is a cliff at exactly that segmentation, and a valid
  domain, address or scheme at the end of a failed run
  still linkifies, however short the run),
  and a link only starts after whitespace, an opening
  bracket or quote, a format marker, or a non-ASCII
  boundary, a marker whose closer search reaches the
  line end is not searched again in that run, and the
  bracket trim is one backward pass. The cap's semantic
  cost stands: an authority past 512 characters
  (userinfo, label and subdomain chains included) does
  not linkify. Mentions paint only from metadata at
  their exact occurrence:
  the live backend substitutes each mentioned JID's
  whole `@<user>` token (saved contact, roster name,
  `@+number` for an unnamed phone JID, a masked span
  for a LID; glued shapes like `@628111abc`,
  `@628111_foo`, `foo@628111` and `@@628111` stand as
  typed) in one pass into the message `display_body`,
  recording the byte range each display name landed at,
  and only those ranges paint as mentions; a bare
  `@word` and a typed lookalike of a display name are
  plain ink, and a name carrying a marker paints whole.
  Links follow WA Web linkify: http(s) schemes with IP,
  userinfo, bracketed IPv6 and single-label hosts,
  mailto with its query, `www.` and bare domains on a
  real TLD (the full IANA generic list vendored in the
  module, `tlds-alpha-by-domain.txt` version
  2026121000 read 11 December 2026, plus twelve
  undelegated names senders type as domains; assigned
  country codes only, punycode and unicode IDN labels),
  email addresses, and `+` international numbers,
  parenthesised group included,
  as `tel:`; bare domains gain `https://`, trailing
  sentence punctuation, format markers, quotes and
  unmatched closing brackets stay outside, and a
  control character ends a link instead of painting a
  dead one. The href resolves at parse time and the
  shell's external allowlist (http, https, tel, mailto)
  still decides what may open, resolved from the
  display body with the same mention spans the paint
  used, so painted text never reaches the opener; a
  stale index past the end opens nothing, and an index
  left standing after an edit resolves against the
  edited body. Rendering is one GPUI `StyledText` per
  block (text run, quote, list item) so quotes paint
  their bar and items wrap under their own text; a
  block whose first strong character is right-to-left
  puts the bar and list gutter on the right, its start
  side, by the composer's direction rule. The parse
  cache is bounded by entries and bytes with
  least-recently-used eviction. Inline code wears the
  WA Web pill ground (GPUI highlights carry no radius
  or padding, so the ground hugs the glyphs),
  monospace takes the platform mono family with no
  ground, links are the external-link ink underlined,
  and mentions the same ink at body weight with no
  action. Every block carrying links is a keyboard
  stop with the link role: Tab, Shift+Tab and the
  arrow keys move between its links, Enter opens
  the selected one, and the selection stands across
  repaints scoped to its message and block, painting a
  focus wash and a thicker underline on the selected
  link once the keyboard has engaged the block and
  naming it as the stop's label. A quote card paints
  one truncated line from its first block with
  content (blank and whitespace-only lines and empty
  list items stand aside, trailing blank lines earn no
  ellipsis, an all-blank body paints nothing), with an
  ellipsis only when content stands below, and its
  links as plain text, because the card itself is the
  tap target; a quoted photo, video, voice note or
  location keeps its kind
  label and a quoted document its file name ahead of
  the rich caption, in the reader's locale. Document
  tiles paint the file name from `document_name` with
  the rich caption under it. Previews read the painted
  plain text with kind labels in the reader's locale:
  markers dropped, mention display names in place of
  wire numbers. Copy and search keep reading the raw
  body. Twenty parser tests pin the grammar and the
  adversarial shapes (the critics' quadratic
  bodies at full size, boundary-script link starts
  included, and their siblings), plus
  mention substitution, quote media label, localized
  preview and mailto allowlist tests, and the rich
  text fixture (five bubbles: nested runs, bare
  mention plain, www link, wrapping bullet, quote,
  inline mono, caption mention, snake_case literal,
  email) joins the shot surfaces in both schemes.
  Gate on the lane box folk-upstash-richtext29
  (`nearby-mosquito-16729`, resumed; the adversarial
  probe extracted the parser half and compiled it
  `rustc -O` on the box: the dotted token `"a."*16000`
  parses in 0.38 ms against the critic's 2.22 s, the
  unclosed-marker line in 1.6 ms against 231 ms, and
  the bracket-dot tail in 0.16 ms against 58 ms; the
  round 2 critic's boundary-script token, a CJK letter
  plus `a@b.` repeated 16000 times, fell from 2.48 s
  to 25 ms once the authority scan was capped; the
  round 3 critic's alternating boundary letter plus
  ASCII letter at 65536 characters fell from 373 ms
  (Arabic), 459 ms (Korean) and 83 ms (CJK) to 3.5 ms,
  4.5 ms and 1.3 ms once a failed scan recorded its
  dead span, cold `plain_text` preview included and
  15 distinct cold Arabic previews at 69 ms total;
  the same shape segmented into runs just under the
  cap measured 197 ms (Arabic) and 238 ms (Korean)
  against a first dead-span cut and fell to 8.1 ms
  and 10.2 ms once the walk covered validation
  failures too, with the valid-link control at
  5.5 ms; the round 4 critic then found the walk's
  48-character length threshold was itself the worst
  segmentation, 48-character runs at 22.1 ms
  (Arabic), 26.4 ms (Korean) and 8.0 ms (CJK) with
  15 cold previews at 334 and 398 ms, and dropping
  the threshold so every failed run records its span
  brought those runs to 3.5, 4.3 and 1.4 ms, the
  unsegmented level, 15 cold previews to 55 and
  67 ms, and the segmented-under-cap shape to
  3.6 ms, with ordinary words, ordinary text with
  links and valid-link floods unchanged): fmt clean,
  clippy `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 778 gpui-app
  tests passed in both configurations (1 ignored
  capture with the feature, 2 ignored doc tests in
  both), and the capture
  run writing 122 PNG, every report at
  `missing_tiles=0`, the rich text pair included.
  Still UNVERIFIED: bold and italic paint
  in the headless capture, where the inherited family
  resolves to a single face (the same single-face
  limit already flattens every semibold surface in
  these shots, so this needs a real GPU window with
  system fonts); mention substitution and document
  captions against a real linked account (no QR scan);
  link tap hit testing, keyboard link selection, the
  allowlist open, RTL bar and gutter geometry, and
  the inline-code pill radius and padding in a real
  window; the keyboard selection wash geometry in a
  real window; and everything the earlier entries
  name.
- Batch 29 photo editor lane (branch
  `feat/gpui-photoeditor29`, base `b4c069a`): the
  full-window photo editor stage before send, ported
  from the egui editor and overlay with its geometry,
  wording and file lifecycle. A staged photo tile (never
  a GIF) opens the stage; the toolbar carries close and
  title, the HD chip, undo, redo, rotate, Cancel and
  Apply, and the tool row carries crop, pen, text and
  sticker with their controls (aspect presets Free,
  Original, 1:1, 4:3, 3:4, 16:9 and 9:16, the eight
  colour swatches, pen and text sizes, the text draft
  with Add, and the local sticker row with its empty
  state). Crop drags answer the press zone (corner, edge,
  move, new) under the aspect lock, elements turn and
  composite with the image, undo and redo walk bounded
  snapshots, and only Escape, the close control, Cancel
  or Apply closes the stage. Apply writes the edited
  JPEG into the pasted scratch dir and repoints the
  staged item; an untouched edit keeps the staged file
  byte for byte. The lane also wires clipboard image
  paste into photo staging through the pasted-temp
  lifecycle (unique names, discard on unstage, send and
  account reset, startup sweep) and standard-quality
  sending for photos without HD (long side capped at
  1600 px, JPEG quality 80; HD, GIF, video and document
  bytes stay verbatim). One dependency joins the crate:
  `ab_glyph` 0.2, the same crate and major line the egui
  app carries, for placed-text rasterization in the
  composite. The independent critic returned BELUM and
  the fix round closed its gaps: the stage paints
  keyboard focus stops in painted order and traps Tab
  on them (close, HD, undo, redo, rotate, Cancel, Apply,
  tools, Delete, aspect presets, swatches, sizes, the
  text draft as a text input carrying its value, Add and
  sticker tiles), with the ring on the standing stop and
  Enter and Space dispatching its click action; the
  chrome heights are computed from the wrapped item
  widths per locale instead of width thresholds, so at
  the 320 pt minimum the toolbar actions wrap to two
  rows and the text controls allocate four rows with Add
  inside the stage; the stage cursor follows the egui
  table per tool and zone (diagonal and axis resize,
  grab and grabbing, crosshair, arrow in the letterbox);
  a plain crop or selection click records no undo
  snapshot and keeps redo, the snapshot landing on the
  first real drag travel; staged reads and the
  standard-quality transform run on the background
  executor, the egui worker shape, with the tray resting
  disabled while a send stands and a reset dropping the
  in-flight album; element preview matches the composite
  geometry (stickers paint their own aspect, long text
  paints the whole centred line, both clipped to the
  preview; the preview face is semibold system sans,
  the egui stage's own, while the composite stamps
  Roboto Bold, so a placed line's width is the preview
  face's, not the composite's); and
  the staged tray carries the HD chip on each editable
  photo tile, flipping the same choice as the editor
  chip. A second fix round closed the rest: the text
  controls register their focus stops in painted order
  (palette, sizes, draft field, Add), Tab landing on a
  sticker tile scrolls the sideways row to it so the
  ring never rests clipped away, and a fresh stage
  starts that row at the first tile; the staged-send
  worker checks metadata before reading and bounds the
  read at the egui 512 MiB cap, refusing an empty,
  oversized or non-file entry in the egui refusal's
  words in the dispatch locale; a refused album's
  caption returns ahead of a
  caption typed during the send instead of dropping
  either; only the tray Send control rests disabled
  while a send stands, so the next album can stage
  behind it; and a finished send refreshes and scrolls
  only the chat captured at dispatch while it still
  stands open. A third fix round closed the second
  critic's gaps: the tray's edit surface, remove badge
  and HD chip are sibling controls and keyboard focus
  stops tabbing before the composer (Enter and Space
  dispatch their clicks, the ring paints on the
  standing stop and returns to the tile after the
  editor), never a button inside a button; staged-send
  and staging refusals speak the egui catalog wording
  in English and Indonesian (empty, too large with the
  limit, not a file, unreadable, still sending) and
  the finish toast names every failed file with its
  reason, a partial album stated as partial, where it
  once named only the last failure in hardcoded
  English; the chrome is the egui button and chip
  anatomy (40 pt toolbar pills with the Quiet surface
  fill and hairline, hover stepping every fill
  including Apply, 28 pt tool and controls chips
  transparent with the inset ring when unselected,
  the Add button's 40 pt text row, the 10 pt gap
  before the stage, the crop frame and selection
  outline as a 1.5 pt stroke outside the rectangle,
  and a selected swatch keeping its accent ring under
  the focus ring); palette swatches announce as radio
  buttons with their place in the set, sticker tiles
  announce by file stem like the composer picker, and
  disabled Undo and Redo carry their disabled state on
  the a11y node as far as the pinned gpui-ce stamps
  it, which has no aria_disabled builder yet, so
  assistive technology is not told and that part is
  not 1:1; the editor focus trap yields to a covering
  call, dialog, update or crash layer instead of
  composing editor-only stops under it; and the seams
  are locked by tests (the painted focus-stop order
  collected from a real render per tool, apply
  repoint with thumbnail and old-temp discard, paste
  staging and classification, the send worker's
  refusals and standard-quality transform, the settle
  seam naming every failure with the caption riding
  once, and sticker placement compositing into the
  edit). Gate once on the lane box (pet-joey-22339, resumed;
the before capture ran on the critic's HEAD, then the
fix diff transferred as patch gzip sha256 verified
identical local and box, formatted files pulled back
byte-identical): fmt clean, clippy `-p gpui-app
--all-targets -D warnings` clean with and without
`headless-shots`, 792 gpui-app tests passed (782 at
the critic's HEAD, 10 net new; 2 ignored doc tests)
and 793 with `headless-shots` (the painted-order
render test joins; 1 ignored capture), and the
capture run writing 124 PNG before and after, every
report at `missing_tiles=0` in both. A fourth fix
  round closed the round two critic's last gap: the
  tray caption field, view-once toggle and Send
  control are keyboard focus stops in painted order
  after the tiles, not mouse-only paint. Landing on
  the caption starts its edit and Enter in the
  caption sends the album, the egui composer rule;
  Enter and Space flip view-once and send; Send
  rests disabled and leaves the stops while a send
  stands, so no key dispatches a second send. The
  three announce as a text input carrying its value
  and hint, a toggle button under the egui
  `attach.view_once` name, and a button, and their
  painted words come from the catalog in English
  and Indonesian (`attach.caption_hint`,
  `view_once.label`, `common.send` with the album
  count, `attach.sending`) where they once read
  hardcoded English. The seams are locked by tests
  (tray stop order and registry placement,
  view-once and sending stops in both locales, and
  the painted tray stop order collected from a real
  render). Gate once on the lane box: clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 793 gpui-app
  tests passed (792 at the critic's HEAD, 1 net
  new; 2 ignored doc tests) and 795 with
  `headless-shots` (the painted tray order test
  joins; 1 ignored capture), fmt clean after the
  rustfmt hunks were applied, and the capture run
  writing 124 PNG with every report at
  `missing_tiles=0`. A fifth fix round closed the
  round three critic's last gap, the ring and caption
  edit parking on stops that leave under them: Tab
  from the caption ends its edit wherever it lands
  but the caption stop itself, the composer included,
  which is the landing a standing album send creates
  (Send disabled and stopless, an album without
  view-once), so the ring and the typing never stand
  in two places and the next Enter answers the ring
  instead of sending the caption behind it; and the
  re-park check that already ran on removal now also
  runs after staging and after a finished send, so a
  ring on the view-once toggle lands on the first
  tray stop when a second file stages into an album
  or a refused file returns ahead of a staged one,
  instead of naming the dead toggle and jumping Tab
  out of the tray to the rail. The seams are locked
  by tests (the caption landing and ring re-park
  rules, and the three stop-set changes through a
  headless shell, both headless tests failing on the
  pre-fix code and passing after). Gate once on the
  lane box: fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 795 gpui-app tests passed (793 at
  the critic's HEAD, 2 net new; 2 ignored doc tests)
  and 799 with `headless-shots` (the two headless
  shell tests join; 1 ignored capture); no paint code
  changed, so no capture run this round. A sixth
  fix round closed the round four critic's last gap,
  the caption edit and its focused paint surviving
  every non-Tab exit: one `end_caption_edit` helper
  now ends the edit on Escape closing the
  conversation (the ring lands on the chat list,
  never a dead tray stop), on a chat switch, on the
  tray clicks that park the ring elsewhere (edit,
  remove, HD, view-once, a refused Send), on the
  editor open (failed opens included), close and
  apply, and on the same-class exits the enumeration
  found (rail navigation, archive or delete closing
  the pane, composer typing, send, attach, emoji and
  mic, the attach overlay and in-chat search
  opening). The chat switch also carries the egui
  per-chat staging rule whole: staging records its
  chat, switching or closing parks the album and
  caption with that chat and restores the entering
  chat's, a refused send return parks with its
  captured chat when another chat stands open, and
  the send backstop refuses and drops a stage that
  belongs to another chat in the egui
  `attach.different_chat_files` words, English and
  Indonesian, instead of sending it into the open
  conversation. The seams are locked by headless
  shell tests, one per face (Escape close and
  reopen, per-chat parking with the backstop and
  refused-return parking, tray clicks with Enter
  answering the ring, the editor round trip and
  failed open), failing on the pre-fix code and
  passing after. Gate once on the lane box: fmt
  clean after the rustfmt hunks were applied,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 795
  gpui-app tests passed (the critic's HEAD count;
  the four new tests are headless; 2 ignored doc
  tests) and 803 with `headless-shots` (799 at the
  critic's HEAD, 4 net new; 1 ignored capture); no
  paint code changed, so no capture run this round.
  A seventh fix round closed the round five critic's
  last gap, the mouse exits and two parking edges:
  a `leave_caption_edit` landing (edit and paint end,
  a tray ring lands on the clicked surface's stop)
  now runs on the drawer header open and close, the
  chat search pill, both search fields, a filter
  chip, and the reply and edit bars, and the
  same-class enumeration closed the funnels behind
  them (every chat-list click but a hover, a
  conversation click, any drawer click including
  its fields, any search-bar answer, every media
  click but the caption field and Send, menu,
  dialog, forward, camera, call, account and bug
  openings, the emoji and sticker panel shortcuts,
  composer mic and emoji toggles, reply and edit
  cancels, a toast answer), with a paint invariant
  in the registry rebuild so the focused caption
  paint can never outlive its edit by a frame. A
  refused return whose chat was deleted while the
  send stood drops with its temps instead of
  parking under the gone id, and parking merges
  ahead of an album already parked for the chat,
  caption included, instead of replacing and losing
  it; an album with no living chat to park under
  drops the same way. The seams are locked by
  headless shell tests, one per face (the mouse
  exits with their ring landings and a hover keeping
  the edit, the deleted-chat drop with its temp,
  the park merge), failing on the pre-fix code and
  passing after. Gate once on the lane box: fmt
  clean after the rustfmt hunks were applied,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 795
  gpui-app tests passed (the critic's HEAD count;
  the three new tests are headless; 2 ignored doc
  tests) and 806 with `headless-shots` (803 at the
  critic's HEAD, 3 net new; 1 ignored capture); no
  paint code changed, so no capture run this round.
  An eighth fix round closed the round six
  critic's last gap, the three exits the funnel
  enumeration missed, and swept their classes
  whole: the narrow back exit (single-pane Escape
  and the back rail, one `back_to_chat_list`) ends
  the caption edit and parks its ring on the chat
  list while the album stands with its chat, and
  the other direct panel doors (a join deep link,
  the demo exit and the log-out landing on the
  connect screen) leave the edit the same way; a
  backend `ChatDeleted` for the open chat parks
  the ring and any focus return captured over the
  tray on the chat list as the album drops, a
  foreign stage for the deleted chat drops with
  it, and `LoggedOut` parks edit, paint and ring
  on the rail ahead of the respawn reset; the
  direct conversation clicks outside the funnels
  (the recording bar's pause, cancel and send
  discs, the pinned banner reveal, a reaction
  pick and its expand, a message choice row) blur
  the caption like every funnel click, and a
  close re-parks a composer ring on the chat list
  so a recording cancel on the way out cannot
  strand it. Checked and left, with the native
  reason: every other `mobile_page` and
  `destination` assignment already ends the edit
  or unpaints nothing (rail navigation, chat
  activation, archive and bulk-archive closes,
  the in-chat search and starred-message doors
  back into the conversation, the FocusSearch
  shortcut through the chat-list funnel); the
  other backend events delete no chat, account or
  album (a clear keeps the chat and its tray, a
  disconnect or crash layer keeps the caption for
  the reconnect, the connect-gate events fire
  only unlinked where no tray stands); and every
  other `on_click` in the crate dispatches an
  action into a funnel the seventh round closed,
  paints on a surface where no tray stands, or is
  a composer-internal gesture whose edit event
  ends the caption edit (the composer field click
  itself stays UNVERIFIED below). The seams are
  locked by headless shell tests, one per face
  collecting every sub-face (the narrow exits,
  the deletion ring, the direct clicks), failing
  on the pre-fix code and passing after. Gate
  once on the lane box: fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 795 gpui-app
  tests passed (the critic's HEAD count; the
  three new tests are headless; 2 ignored doc
  tests) and 809 with `headless-shots` (806 at
  the critic's HEAD, 3 net new; 1 ignored
  capture); no paint code changed, so no capture
  run this round. A ninth fix round closed the
  round seven critic's last gap, the ring itself
  (not the edit) dying on those same exits when it
  stood on the composer or conversation stop
  instead of a tray stop, and replaced the door
  list with the invariant behind it: the exits
  that unpaint the conversation (the narrow back,
  the join deep link, a backend `ChatDeleted` for
  the open chat, `LoggedOut`, the log-out confirm
  and the demo exit landing on the connect
  screen) park every conversation stop, tray,
  composer and conversation, ring and captured
  focus return alike, and a close through
  `switch_staged_chat` (desktop, archive and
  bulk-archive) parks the conversation ring and
  return beside the composer. Behind the doors,
  the registry rebuild now re-parks any ring or
  focus return naming a stop the frame does not
  register onto the active surface's live home,
  so the conditionally registered stops the
  registry then named are covered by the one rule
  rather than by enumeration: the tray, composer and
  conversation, the info drawer, the selection
  bar, a left surface's panel, the rail over the
  connect screen (whose home is its first painted
  control, correcting the eighth round's rail
  park over a screen that registers no rail), a
  closed overlay's stop, and a settings or
  connect row of a page that no longer paints.
  The invariant stands down while a deferred
  layer, the app gate or a setup prompt stands,
  where a ring may rest under its layer or the
  surface owns stops outside the registry, and
  the editor, About and setup traps keep
  resolving their own stranded rings. The eighth
  round's sweep claim was accurate for the
  caption edit and overbroad for the ring; this
  round is the correction. The seams are locked
  by headless shell tests, one collecting every
  unpaint exit face and one collecting the
  conditional stops, the live and resting rings
  included, failing on the pre-fix code and
  passing after. Gate once on the lane box: fmt
  clean after the rustfmt hunks were applied,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 795
  gpui-app tests passed (the critic's HEAD count;
  the two new tests are headless; 2 ignored doc
  tests) and 811 with `headless-shots` (809 at
  the critic's HEAD, 2 net new; 1 ignored
  capture); no paint code changed, so no capture
  run this round. A tenth fix round closed
  the round eight critic's last gap, the registry
  itself lying about the paint the invariant trusts:
  portrait conversation and drawer pages painted
  neither rail nor bottom bar yet registered the
  full rail, so a bottom-bar ring stood invisible
  in the conversation, Tab walked nine unpainted
  stops, and a dead ring could home on the phantom
  rail instead of the standing drawer; and the
  gallery viewer, a body layer absent from the
  deferred stack and the registry, had its live
  ring read as dead and re-parked on the gallery
  under it. The rail now registers only in the
  modes that paint it, portrait keeping the bottom
  bar on the panel page and no navigation stop on
  the conversation or drawer page, so the
  invariant homes a dead portrait ring on the
  conversation or the drawer; the viewer registers
  its own dialog-group stop while it stands painted
  on the Media panel, trapping Tab on it like the
  other modal overlays, and ring liveness reads
  every registered stop rather than the
  trap-filtered walk, so the return captured behind
  the viewer stands until the close restores it.
  The same paint audit closed the neighbouring
  phantoms: no drawer stop behind the two-pane
  Status placeholder, no stale settings rows or
  staged tray stops behind a full-screen drawer,
  and the panel stop stands on a single-pane
  conversation page with no chat open, where the
  page paints the panel. The ninth round's audit
  claim is corrected above: it covered the stops
  the registry named, not the rail and viewer the
  registry misnamed. The seam is locked by one
  headless shell test collecting the portrait
  registry ids, the ring homes and the viewer
  open and closed faces, failing on the pre-fix
  code and passing after. Gate once on the lane
  box: fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and
  without `headless-shots`, 795 gpui-app tests
  passed (2 ignored doc tests), 812 with
  `headless-shots` (811 before this round, 1 net
  new; 1 ignored capture); no paint
  code changed, so no capture run this round.
  An eleventh fix round closed the round nine
  critic's last gap, the converse of the tenth:
  two painted surfaces the registry did not name.
  The staged tray paints in the conversation
  column beside every two-pane panel but the
  Status share placeholder, and navigation keeps
  the staged album and the open chat, yet its
  stops registered only on Chats, so beside the
  Media, Settings or Calls panel Tab could not
  reach the painted Send, caption, view-once or
  tile stops and the invariant re-parked a live
  tray ring on the composer; and a single-pane
  Status conversation page, which the in-chat
  search shortcut reaches from any destination,
  painted the conversation, composer and search
  bar over an empty portrait registry that
  cleared the ring and the focus return.
  Registering what paints, not aligning the
  paint away, is the native reading: the
  conversation column beside a panel and on the
  narrow page is the standing chat, so its
  controls tab. One shared rule now answers
  whether the column paints (two-pane beside
  every panel but the Status placeholder, the
  single-pane modes on the conversation page,
  never behind the connect screen or a
  full-screen drawer), and the conversation,
  composer and tray stops all register exactly
  while it holds. The tenth round's paint audit
  is corrected above: it closed the stops the
  registry misnamed, not yet every painted stop
  it did not name. The seam is locked by one
  headless shell test collecting the tray stops
  and ring beside the Media, Settings, Calls,
  Business and new-chat panels, the Status
  portrait and single-pane conversation ids,
  tray and ring, and the guards behind the
  Status placeholder, the full-screen drawer,
  the single-pane panel page and the connect
  screen, failing on the pre-fix code and
  passing after. Gate once on the lane box:
  fmt clean after the rustfmt hunks were
  applied, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 795 gpui-app tests passed
  (2 ignored doc tests), 813 with
  `headless-shots` (812 before this round, 1 net
  new; 1 ignored capture); no paint code
  changed, so no capture run this round. Still
  UNVERIFIED: the stage
  in a real GPU window (pointer drags, the painted
  cursor per zone, Tab order, click ring and focus
  return with a screen reader and IME), a live send of
  an edited or pasted photo through the worker,
  sticker packs beyond the empty state, Windows and
  macOS, and the native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray entry
  is still interim anatomy; the 1:1 verdict belongs
  to the independent critic on re-review.

  A twelfth fix round closed the round ten
  critic's last gap, the doors behind the
  registry: the registry named exactly what
  paints, but the shortcut doors still opened
  invisible state behind the three guards it
  honours. SearchChat set the in-chat query and
  its typing target behind the two-pane Status
  share placeholder, the connect screen and the
  full-screen drawer; ChatInfo toggled the
  drawer invisibly behind the placeholder and
  the connect screen, to paint unasked on the
  next destination; Attach, Emoji and Sticker
  opened the composer popovers with no composer
  painted, so a file staged into an invisible
  tray and an emoji wrote an invisible composer,
  behind the pairing screen included; and
  FocusSearch, OpenSettings and every `go`
  landing behind the full-screen drawer stood
  their typing target in a panel field the
  drawer page does not paint. The doors now
  answer the same shared column-painted rule
  the registry reads: conversation doors open
  only while the column paints, the search and
  info doors only where the page they land on
  paints, and closing a standing drawer, attach
  menu or picker stays allowed everywhere, so
  an invisible state can always be dismissed.
  Panel navigation and chat activation close a
  full-screen drawer as they land, the settings
  search landing included, and navigation or the
  drawer page closes the picker where they stop
  its composer painting; the other unpaint exits
  were corrected in the thirteenth round below. The rest of the
  shortcut table was audited against the same
  guard in the same round: EditLastMessage arms
  only beside a painted composer, and
  ToggleArchive, TogglePin, ToggleMute,
  MarkUnread and BlockChat act only while the
  chat context paints, as the column or as the
  drawer, whose own controls they then answer;
  ProfileAbout, NewChat and NewGroup land
  painted through the drawer-closing navigation
  and mutate nothing behind a pairing gate;
  NextChat and PrevChat remain the honest
  exception, navigating into the painted
  conversation with the drawer closed; voice
  speed, push-to-talk finish and the call chords
  act on audible or overlay state, not on an
  unpainted surface. The same-class non-shortcut
  doors ride the shared funnels: conversation
  menu picks, the composer emoji event, attach
  kind picks and their picker sends, reply and
  edit arms, and the in-chat search field focus
  all answer the same rule. The seam is locked
  by one headless shell test collecting 52 faces
  across the placeholder, connect, drawer and
  panel-page guards, the painted landings, the
  closing doors and the menu and composer doors,
  failing on the pre-fix code and passing
  after. Gate once on the lane box: fmt clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 795
  gpui-app tests passed (2 ignored doc tests),
  814 with `headless-shots` (813 before this
  round, 1 net new; 1 ignored capture); no paint
  code changed, so no capture run this
  round. Still UNVERIFIED: the stage in a real
  GPU window (pointer drags, the painted cursor
  per zone, Tab order, click ring and focus
  return with a screen reader and IME), a live
  send on a real account (no QR scan), sticker
  packs beyond the empty state, Windows and
  macOS, and the native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.

  A thirteenth fix round closed the round eleven
  critic's last gap, standing state surviving the
  exits that unpaint its surface: the twelfth
  round guarded the opening doors, but a typing
  target already standing survived the drawer
  page opening over it and a group field target
  survived the drawer closing, the emoji picker,
  attach menu and in-chat typing survived the
  back rail, the archive closes, a join deep link
  and a backend chat deletion, close_conversation
  closed the picker and search bar but not the
  attach menu, and the chat-list and search-page
  focus handlers, the composer send and the tray
  send still acted behind the Status placeholder
  or the drawer. One release rule now answers
  every unpaint exit instead of each exit
  remembering its own popover: the picker and
  attach menu close wherever the conversation
  column stops painting, the attach sub-picker
  closes wherever neither the column nor the
  gallery it forwards from paints, the channels
  picker closes off its panel and sheet, and a
  typing target whose surface unpainted clears
  with the caption's focused paint, each target
  naming its surface (a panel field its
  destination panel, the in-chat query and staged
  caption the column, a group field the drawer,
  an overlay field its overlay). The rule runs at
  the back rail, desktop close, both drawer
  transitions and the info close, back and
  subpage doors, the archive shortcut, row and
  bulk archive closes, the join link, chat
  deletion, navigation, the FocusSearch landing,
  the log-out and demo-exit connect landings and
  the LoggedOut landing, and as an invariant in
  the registry rebuild, the dead-ring shape, so
  an exit that unpaints a surface without
  releasing its state releases it on that frame;
  the app gate and setup prompt own the window
  while they stand and nothing releases behind
  them, and a deferred layer over a painted
  surface unpaints nothing, so an edit resting
  under a call or dialog stands. State beside a
  painted surface stands: the picker over a
  painted composer across NextChat and beside a
  panel, panel and in-chat typing beside the
  two-pane drawer, and the in-chat bar itself
  across a panel visit with only its typing
  released, the persistence the critic observed
  and did not count. The handler doors answer
  the same painted rule as their sibling arms:
  the chat-list funnel only as the Chats panel,
  the search-page focus only as the Search
  panel, in-chat next and previous only beside
  the column, the composer send, paste, mic
  press and user edit only beside the column
  (the send restoring its text as the standing
  draft, finishing a recording then still
  allowed everywhere and narrowed by the
  twenty-fifth round below, closing the picker
  still allowed everywhere), the tray
  arms only beside their painted tray, a media
  field focus only where the field paints, and
  the group field focus and saves only beside
  the painted drawer. The seam is locked by one
  headless shell test collecting 32 faces across
  the drawer transitions, the unpaint exits, the
  handler doors, the rebuild invariant and the
  painted guards, failing on the pre-fix code
  with 25 defect faces false and 7 guards true
  and passing after. Gate once on the lane box:
  fmt clean after the rustfmt hunks were
  applied, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 795 gpui-app tests passed
  (2 ignored doc tests), 815 with
  `headless-shots` (814 before this round, 1 net
  new; 1 ignored capture); no paint code
  changed, so no
  capture run this round. Still UNVERIFIED: the
  stage in a real GPU window (pointer drags, the
  painted cursor per zone, Tab order, click ring
  and focus return with a screen reader and
  IME), a live send of an edited or pasted photo
  through the worker against a real linked
  account (no QR scan), sticker packs beyond the
  empty state, Windows and macOS, and the native
  screenshot pair; the stage-before-send preview
  screen itself (doc_preview) remains unported,
  so the tray entry is still interim anatomy;
  the 1:1 verdict belongs to the independent
  critic on re-review.

  A fourteenth fix round closed the round twelve
  critic's last gap, the handler funnels the
  thirteenth round had not guarded still acting
  where their surface does not paint, with one
  paint guard per funnel instead of per arm, the
  closing and dismissing arms answering anywhere
  so standing state can always be dismissed. The
  app gate covers the whole window, so every
  funnel below also stands down behind it, the
  lock funnel and the closing arms excepted.
  That closing-arm claim was overbroad for the
  arms that navigate instead of dismissing; the
  fifteenth round below splits the two halves
  and this table now names the split.
  The complete funnel sweep, each event enum
  against the surface its arms paint on:

  | Funnel | Painted surface | Closing arms anywhere |
  | --- | --- | --- |
  | ChatListAction | Chats panel | SelectionClose |
  | ConversationAction | conversation column | none |
  | InfoAction | info drawer | Close; Back only beside the painted drawer |
  | MediaAction gallery and viewer arms | Media panel, viewer standing for viewer arms | CloseItemMenu, ViewerClose, ClearSelection; CloseGallery only on the painted gallery |
  | MediaAction tray arms | conversation column | none |
  | MediaAction picker arms | emoji picker over the column, or channels picker beside its panel or sheet, never behind the gate | none |
  | MediaAction Attach | attach menu over the column | CloseAttach |
  | MediaAction overlay arms | standing overlay over the column or gallery, location arms also on the location panel, forward arms also beside the status overlay that opened the picker | CloseLocation, CloseContacts, ClosePoll, CloseEvent, CloseForward |
  | MediaAction camera arms | camera capture standing | CameraCancel |
  | MediaAction FocusField and ClearSearch | the field's own painted surface above | none |
  | SearchAction panel arms | Search panel | CancelConfirm, CloseDateFilter, EndArchivedSelection; a drilled Back anywhere, a root Back only beside the panel |
  | SearchAction in-chat arms | conversation column | CloseInChatSearch, ClearInChatSearch |
  | BusinessAction | Business panel | a drilled or browse Back dismisses anywhere, a root Back only beside the panel |
  | StatusAction | Status panel or its viewer and composer overlay | CloseViewer, CancelDelete, CloseComposer, CloseSheet, Escape |
  | ChannelsAction | Channels panel, its sheet, or the portrait Updates channels section | CloseSheet; a drilled Back anywhere, a root Back only beside the panel |
  | CommunitiesAction | Communities panel | CloseSheet; a drilled Back anywhere, the overview Back only beside the panel |
  | CallsAction | Calls panel or the active-call stage | CloseSheet, DeclineCall, EndCall; a drilled Back anywhere, a root Back only beside the panel |
  | NewChatAction | NewChat panel | CancelConfirm; a drilled Back anywhere, a root Back only beside the panel |
  | SettingsAction | Settings, Theme or About panel, about-dialog arms beside the standing dialog too | CancelProfileEdit, CloseAboutDialog, CancelGradientStop, CancelAppLockSetup; a drilled Back anywhere, a root or door Back only beside the panel |
  | ConnectAction screen arms | connect screen | CancelPasskeyPin, ClosePanel |
  | ConnectAction account arms | account switcher, manage and add also on the connect screen | none |
  | ConnectAction banner, update, crash and bug arms | panel banner, update dialog or toast phase, crash dialog, bug center | BannerDismiss, UpdateLater |
  | EditorAction | photo editor stage standing | Cancel |
  | LockAction | app gate standing | Cancel |
  | DialogAction | dialog standing | Cancel |
  | Menu, mute flyout, message choice, reaction and toast picks | the standing menu, flyout, choice sheet, reaction strip or picker, or toast | Escape and outside-click dismissal, unchanged |
  | ComposerEvent | conversation column | recording finish and picker close, unchanged |
  | ShortcutAction | the twelfth round's door rules, locked behind either gate purpose | unchanged |
  | NavTarget pick | rail modes, or the portrait panel page bottom bar | none |
  | LinkAction and notification clicks | external doors landing on a painted surface, waiting behind either gate purpose | unchanged |

  The release rule grew the standing selections
  and panel-bound sheets and menus: a bulk chat
  selection releases wherever the Chats panel
  stops painting instead of standing unpainted
  on the Media panel and resurfacing on the
  return, and the gallery selection, viewer and
  item menu, the archived selection, the
  communities and calls sheets and the status
  create and kebab menus release off their
  panels the same way. The seam is locked by
  one headless shell test collecting 44 faces
  across every funnel above, the painted guards
  and the closing arms, failing on the pre-fix
  code with 27 defect faces false and the
  painted and closing guards true and passing
  after; two older caption tests now stand
  their picker and reaction surfaces painted
  before clicking them, assertions unchanged.
  Gate once on the lane box: fmt clean after
  the rustfmt hunks were applied, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 795
  gpui-app tests passed (2 ignored doc tests),
  816 with `headless-shots` (815 before this
  round, 1 net new; 1 ignored capture); no
  paint code changed, so no capture run this
  round. Still UNVERIFIED: the stage in a real
  GPU window (pointer drags, the painted cursor
  per zone, Tab order, click ring and focus
  return with a screen reader and IME), a live
  send of an edited or pasted photo through
  the worker against a real linked account (no
  QR scan), sticker packs beyond the empty
  state, Windows and macOS, and the native
  screenshot pair; the stage-before-send
  preview screen itself (doc_preview) remains
  unported, so the tray entry is still interim
  anatomy; the 1:1 verdict belongs to the
  independent critic on re-review.

  A fifteenth fix round closed the round thirteen
  critic's last gap, the closing arms that
  navigate still acting where nothing paints and
  three sibling predicates missing their surface.
  Every Back and CloseGallery arm now splits into
  its dismiss half, a drilled page stepping to
  its parent or standing state closing anywhere,
  and its navigation half, a root Back or
  CloseGallery landing on Chats only beside its
  painted panel with no gate standing and never
  from the connect screen: search, business
  (the browse landing included), settings (the
  deep-door landing included), channels,
  communities, new-chat, calls and the gallery,
  with the Escape landing beside the painted
  panel and the info Back, which steps only
  beside its painted drawer, answering the same
  rule. The channels branch of the picker
  predicate names the gate like its composer
  branch, and the picker and overlay typing
  targets answer the painted predicate instead
  of mere standing. Either gate purpose paints
  the whole window, so either locks the
  shortcuts, and a notification click or deep
  link behind the folder gate raises or waits
  exactly as behind the app gate; the backend
  poll halt and the generic status notification
  stay app-purpose, the folder gate being an
  in-app surface over a live session. The
  forward overlay stands and answers beside the
  status overlay that opened it, in the release
  rule and the media guard alike, like the
  gallery; the other attach overlays keep the
  column and gallery, the location arms their
  panel. The seam is locked by one headless
  shell test collecting 41 faces across the
  navigation arms behind the gate, the connect
  screen and the placeholder, the picker,
  shortcuts and deep link behind the folder
  gate, the status forward standing, picking
  and sending, the info Back, and the painted
  and dismiss guards, failing on the pre-fix
  code with 22 defect faces false and the 19
  painted and dismiss guards true and passing
  after. Gate once on the lane box: fmt clean
  after the rustfmt hunks were applied, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 795
  gpui-app tests passed (2 ignored doc tests),
  817 with `headless-shots` (816 before this
  round, 1 net new; 1 ignored capture); no paint
  code changed, so no capture run this round.
  Still UNVERIFIED: the stage in a real GPU
  window (pointer drags, the painted cursor per
  zone, Tab order, click ring and focus return
  with a screen reader and IME), a live send of
  an edited or pasted photo through the worker
  against a real linked account (no QR scan),
  sticker packs beyond the empty state, Windows
  and macOS, and the native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.

  A sixteenth fix round closed the round fourteen
  critic's last gap, the two navigation arms still
  acting where their panel does not paint. The
  channels sheet paints full-window but carries no
  Back control, so its root Back no longer
  navigates beside a sheet standing over another
  destination; it answers only beside the painted
  channels panel, like every sibling root Back,
  and closing the sheet lands back on the
  destination it rode over. The Escape landing
  likewise answers only beside the painted panel:
  from the single-pane or portrait conversation
  page the press peels to the panel page through
  the chat-list back exit, chat still open,
  standing whatever destination the conversation
  opened over instead of replacing it with Chats
  in the same press. That sentence covered the
  landing only: the drilled, browsing and
  settings branches ahead of it still answered
  the unpainted panel, as the seventeenth round
  below records and closes. The seam is locked by one
  headless shell test collecting 38 faces across
  the channels root Back beside a sheet over nine
  destinations and the conversation page, the
  Escape peel over nine destinations and in
  portrait, the sibling root arms beside the
  sheet, and the painted, dismiss and landing
  guards, failing on the pre-fix code with 21
  defect faces false and the 17 guards true and
  passing after. Gate once on the lane box: fmt
  clean, clippy `-p gpui-app --all-targets -D
  warnings` clean with and without
  `headless-shots`, 795 gpui-app tests passed (2
  ignored doc tests), 818 with `headless-shots`
  (817 before this round, 1 net new; 1 ignored
  capture); no paint code changed, so no capture
  run this round. Still UNVERIFIED: the stage in
  a real GPU window (pointer drags, the painted
  cursor per zone, Tab order, click ring and
  focus return with a screen reader and IME), a
  live send of an edited or pasted photo through
  the worker against a real linked account (no QR
  scan), sticker packs beyond the empty state,
  Windows and macOS, and the native screenshot
  pair; the stage-before-send preview screen
  itself (doc_preview) remains unported, so the
  tray entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.

  A seventeenth fix round closed the round
  fifteen critic's last gap, Escape from the
  single-pane or portrait conversation page
  answering the unpainted panel behind it when
  that panel stood drilled, browsing or in the
  settings family. Every Escape branch now
  answers only beside the surface it paints on:
  the deep layer's drilled pages, panel sheets
  and confirmation, the settings editors and
  Back, the business browse and drilled page,
  the gallery, the chat selection and the chat
  search field all require their painted panel,
  while the painted conversation layers keep
  peeling ahead of the page in their standing
  order, the deferred stack (sheet, picker,
  attach menu), the status overlay, the in-chat
  search, the recording, the message edit, the
  reply and the drawer, and the album caption
  edit ends with the page peel itself, the album
  standing with its chat. That order sentence
  covered the conversation page only: beside a
  two-pane root module panel the in-chat search
  was still skipped, as the eighteenth round
  below records and closes. The press then peels
  to the panel page through the chat-list back
  exit, chat still open, the drilled, browsing
  or settings page standing exactly as it stood
  for the return, and the next press answers
  that landed panel. The same branches answer
  beside their painted panel in two-pane and on
  the single-pane panel page, and the drilled
  Back handler's dismiss half still answers
  anywhere, so nothing is over-guarded. The
  sixteenth round's settings-stands guard face
  now locks the peel instead. The seam is locked
  by one headless shell test collecting 41 faces
  across the settings root, theme, about and
  drilled pages, the settings body editors,
  every drilled module page, the panel sheets
  and confirmation, the business browse, the
  status menu, the gallery viewer, the chat
  selection and search field, the portrait page,
  the painted layers peeling first, the album
  caption, and the two-pane, panel-page and
  drilled-Back guards, failing at `8cdbcf6` with 29 defect faces
  false and the 12 painted-layer and panel
  guards true, all passing with the fix. Gate once on
  the lane box: fmt clean after the rustfmt
  hunks were applied, clippy `-p gpui-app
  --all-targets -D warnings` clean with and
  without `headless-shots`, 795 gpui-app tests
  passed (2 ignored doc tests), 819 with
  `headless-shots` (818 before this round, 1
  net new; 1 ignored capture); no paint code
  changed, so no capture run this round. Still
  UNVERIFIED: the stage in a real GPU window
  (pointer drags, the painted cursor per zone,
  Tab order, click ring and focus return with a
  screen reader and IME), a live send of an
  edited or pasted photo through the worker
  against a real linked account (no QR scan),
  sticker packs beyond the empty state, Windows
  and macOS, and the native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.

  An eighteenth fix round closed the round
  sixteen critic's last gap, Escape beside a
  two-pane root module panel navigating to
  Chats over the painted in-chat search bar
  instead of peeling it. The deep layer's root
  branches matched on the painted panel alone
  and returned without peeling, preempting the
  in-chat branch below them, and the new-chat
  root navigated inside the deep layer itself.
  Every deep branch now answers only while its
  own layer stands and a branch that peels
  nothing falls through, so beside the Channels
  Followed, Communities Overview, Calls List
  and NewChat Picker roots the press closes the
  search bar and stands the panel, the next
  press landing on Chats as before; the
  new-chat root navigation belongs to that
  landing alone. The drilled, sheet and
  confirmation faces of the same panels still
  peel their own layer ahead of the search bar,
  the sibling root panels (search, business,
  settings, media, chats, location, theme) keep
  answering as they did, the status root still
  lands over the share placeholder where the
  search bar does not paint, the recording,
  edit, reply, picker, attach menu and caption
  exits beside the root panels are unchanged,
  and the drawer now closes beside the new-chat
  root as it already did beside the other roots,
  so nothing beside a root panel is over-released
  or over-guarded for the bar standing for the
  open chat; a bar standing for another chat was
  still answered there and beside the drawer, as
  the nineteenth round below records and closes.
  The header Back control stays
  the panel's own explicit door and navigates
  beside the standing search bar. The seam is
  locked by one headless shell test collecting
  45 faces across the four root panels and the
  second-press landing, the sibling roots, the
  status placeholder, every drilled, sheet and
  confirmation face, the search bar's standing
  place ahead of the drilled search, business
  and settings pages and the gallery, selection
  and chat search layers, the other conversation
  layers beside the roots, the root landings,
  the single-pane and portrait pages, and the
  header Back doors, failing at `710fa74` with
  the 6 defect faces false (the four root peels,
  the second-press landing and the new-chat root
  drawer close the same preemption hid) and the
  39 guards true, passing with the fix. Gate
  once on the lane box: fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 795
  gpui-app tests passed (2 ignored doc tests),
  820 with `headless-shots` (819 before this
  round, 1 net new; 1 ignored capture); no
  paint code changed, so no capture run this
  round. Still
  UNVERIFIED: the stage in a real GPU window
  (pointer drags, the painted cursor per zone,
  Tab order, click ring and focus return with a
  screen reader and IME), a live send of an
  edited or pasted photo through the worker
  against a real linked account (no QR scan),
  sticker packs beyond the empty state, Windows
  and macOS, and the native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.

  A nineteenth fix round closed the round
  seventeen critic's last gap, the in-chat peel
  answering for a bar no frame paints. The bar
  paints only while it stands for the open chat
  beside the painted conversation column, but
  the peel read only that the bar was open beside
  that column, so a bar standing for another
  chat ate the press ahead of the painted
  surface: beside the Channels and NewChat roots
  it stood the panel instead of landing on
  Chats, and beside Chats with the drawer open
  it stood the drawer instead of closing it. One
  painted predicate now names the bar everywhere
  it answers, the render's own rule shared by
  the typing target, the Escape peel and the
  search funnel's in-chat arms, so the focus arm
  sets no typing target and the stepping arms
  move and reveal no match while the bar paints
  nowhere, closed bar included. No door found
  today creates the mismatch, the bar opens only
  for the open chat and switching, deleting,
  archiving, bulk actions and account reset all
  close or replace it, so this closes a
  standing-state predicate defect, not a
  door-reachable regression. The bar for the
  open chat still peels ahead of the landing and
  the drawer and answers its arms, a drilled
  panel still steps ahead of the mismatched bar,
  and closing or clearing that bar still answers
  anywhere; the closing arms still blurred the
  painted caption where no search surface
  painted, clearing still released an unrelated
  typing target, the opening door still ignored
  the app gate, and Escape on the connect screen
  still closed the conversation behind it, as
  the twentieth round below records and closes.
  One existing mouse-exit face now
  opens the bar before clicking its field, the
  state the click exists in. The seam is locked
  by one headless shell test collecting 21 faces
  across the five root landings, the drawer, the
  recording beside a root, the single-pane and
  portrait conversation pages, the focus and
  stepping arms, and the painted-bar, drilled,
  close and clear guards, failing at `26587a6`
  with the 13 defect faces false (the five root
  landings, the drawer close, the recording
  beside a root, the two conversation-page peels
  and the four focus and stepping arms) and the
  8 guards true, passing with the fix. Gate once
  on the lane box: fmt clean, clippy `-p
  gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 795 gpui-app
  tests passed (2 ignored doc tests), 821 with
  `headless-shots` (820 before this round, 1 net
  new; 1 ignored capture); no paint code
  changed, so no capture run this round.
  Still UNVERIFIED: the stage in a real GPU
  window (pointer drags, the painted cursor per
  zone, Tab order, click ring and focus return
  with a screen reader and IME), a live send of
  an edited or pasted photo through the worker
  against a real linked account (no QR scan),
  sticker packs beyond the empty state, Windows
  and macOS, and the native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.

  A twentieth fix round closed the round
  eighteen critic's last gap, the search closing
  arms, the in-chat opening door and the connect
  Escape answering where their surface does not
  paint. The closing arms dismissed standing
  state anywhere, which stands, but each also
  ended the painted caption edit and re-parked
  its ring beside Chats, where no search panel
  or bar paints and some arms dismissed
  nothing at all, and clearing a bar for
  another chat released an unrelated chat
  search typing target. The caption now leaves
  only while the search panel or the in-chat
  bar paints, closing and clearing release
  only the in-chat typing target, and the
  opening door names the app gate beside the
  conversation column, so it stands no bar or
  typing target behind the gate; beside the
  lock screen and, with no chat open, behind
  the gates and beside the connect screen it
  still answered, as the twenty-first round
  below records and closes. Escape with
  the connect or lock screen standing and a
  chat open holds instead of peeling the bar,
  backing to the panel or closing the
  conversation, its album parking included,
  behind a screen that does not move; the
  country picker still closes first, the same
  press with no chat open answers as before,
  the app gate still holds the press until it
  releases and the peel answers after, and a
  painted bar or panel still blurs the caption
  on close, clear and the closing arms. No
  door found today fires the closing arms off
  their surface or opens the bar behind the
  gate, so those faces close a standing-state
  predicate defect; the connect Escape is
  door-reachable through Linked devices. The
  seam is locked by one headless shell test
  collecting 23 faces across the six closing
  arms beside Chats, Channels and the unpainted
  panel, the mismatched close and clear, the
  gated opening door, the connect and lock
  Escape with a chat open on both pages, and
  the painted close, clear, closing-arm and
  opening guards, the no-chat connect and lock
  presses, and the gate hold and release,
  failing at `1ecb70d` with the 12 defect faces
  false and the 11 guards true, passing with
  the fix. Gate once on the lane box: fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and
  without `headless-shots`, 795
  gpui-app tests passed (2 ignored doc tests),
  822 with `headless-shots` (821 before
  this round, 1 net new; 1 ignored capture);
  no paint code changed, so no capture run
  this round. Still UNVERIFIED: the stage in a
  real GPU window (pointer drags, the painted
  cursor per zone, Tab order, click ring and
  focus return with a screen reader and IME),
  a live send of an edited or pasted photo
  through the worker against a real linked
  account (no QR scan), sticker packs beyond
  the empty state, Windows and macOS, and the
  native screenshot pair; the stage-before-send
  preview screen itself (doc_preview) remains
  unported, so the tray entry is still interim
  anatomy; the 1:1 verdict belongs to the
  independent critic on re-review.

  A twenty-first fix round closed the round
  nineteen critic's last gap, the opening doors
  answering where their surface does not paint.
  The conversation column predicate excluded
  the connect screen but not the lock screen,
  so beside the lock destination the in-chat
  door opened the bar over the painted caption
  and a standing bar counted as painted, and
  with no chat open the door's landing, and the
  search and new-chat doors beside it, checked
  only the live pairing gate, so they navigated
  to Search or the picker behind the app and
  folder gates and beside the connect and lock
  screens. One whole-window rule now names both
  screens for the column, panel and drawer
  predicates, the focus registry, the nav pick
  and the GIF tile, so nothing paints or
  registers beside either, and one opening
  guard holds the search, new-chat and no-chat
  landing doors behind any standing gate or
  whole-window screen, page state included,
  while closing doors still answer anywhere
  and those doors still land with no gate
  standing; the remaining opening doors are
  the next round's subject, not this one's. No door found today stands
  the lock destination or fires these doors
  behind a gate, so this closes a
  standing-state predicate defect, not a
  door-reachable regression. The seam is locked
  by one headless shell test collecting 25
  faces across the lock predicates, registry
  and opening door, the no-chat landing behind
  both gates and both screens, the search and
  new-chat doors behind the gates and beside
  both screens, the nav pick beside lock, and
  the landing, predicate, registry, nav and
  gate-release guards, failing at `c65b872`
  with the 15 defect faces false and the 10
  guards true, passing with the fix. Gate
  once on the lane box: fmt clean, clippy `-p
  gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 795
  gpui-app tests passed (2 ignored doc tests),
  823 with `headless-shots` (822 before this
  round, 1 net new; 1 ignored capture);
  no paint code changed, so no capture run
  this round. Still UNVERIFIED: the stage in a
  real GPU window (pointer drags, the painted
  cursor per zone, Tab order, click ring and
  focus return with a screen reader and IME),
  a live send of an edited or pasted photo
  through the worker against a real linked
  account (no QR scan), sticker packs beyond
  the empty state, Windows and macOS, and the
  native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.

  A twenty-second fix round closed the round
  twenty critic's last gap, the opening guard
  standing on only three doors. Navigation,
  the shortcuts beside a whole-window screen,
  chat activation, the drawer, the profile
  doors and the panel and overlay doors still
  answered behind a standing gate or beside
  the connect or lock screen, a deep link
  opened and marked read behind the gate
  instead of parking, and three typing arms
  counted an unpainted field as painted
  behind the app gate. The same opening rule
  now holds at every opening door the sweep
  found: navigation through `go`, with the
  painted landings that must answer from a
  whole-window door (the connect Back, the
  account switcher's own rows, the profile
  editor it opens, a deep door's return)
  calling the landing by name; the shortcut
  gate locking beside the lock screen and
  suppressing screen switches beside the
  connect screen linked or not; chat
  activation, the drawer opening, business
  browse, the forward picker, the photo
  editor and the camera (no capture thread
  spawns for an unpainted dialog) as column
  and panel doors; the about dialog, bug
  center, account switcher, dialog and menu
  as overlay doors that paint over Connect
  and answer beside the linked screen but
  stand down behind a gate or beside the
  lock screen (the unlinked half of that
  sentence was overbroad as shipped here and
  is corrected by the twenty-third round
  below);
  a deep link parking whole in the held-link
  slot behind a gate or screen for the drain
  to retry, and a pending open or dial
  parking the same way. The typing arms for
  the bug search, the profile about dialog
  and the editor text now name the gate (and
  the lock screen, and for the editor the
  whole-window screens), with the status,
  channels, communities and calls overlay
  arms naming the lock screen beside the
  gate they already named. Closing doors
  keep answering everywhere, and no door
  found today fires behind a gate except the
  shortcut, deep-link and notification
  shapes named here, so this closes a
  standing-state door defect with those
  door-reachable faces, not a wider
  regression. The seam is locked by one
  headless shell test collecting 82
  faces across navigation, shortcuts,
  activation, parked links, the drawer,
  profile, business, forward, bug, account,
  dialog, menu, editor and camera doors and
  the typing predicates, with the Connect
  overlay, landing, closing and beside-Chats
  guards, failing at `bec2c8f` with the
  55 defect faces false and the
  27 guards true, passing with the
  fix. Gate once on the lane box: fmt clean,
  clippy `-p gpui-app --all-targets -D
  warnings` clean with and without
  `headless-shots`, 795
  gpui-app tests passed (2 ignored doc
  tests), 824 with `headless-shots` (823
  before this round, 1 net new; 1 ignored
  capture). No paint
  code changed, so no capture run this
  round. Still UNVERIFIED: the stage in a
  real GPU window (pointer drags, the painted
  cursor per zone, Tab order, click ring and
  focus return with a screen reader and IME),
  a live send of an edited or pasted photo
  through the worker against a real linked
  account (no QR scan), sticker packs beyond
  the empty state, Windows and macOS, and the
  native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic
  on re-review.

  A twenty-third fix round closed the round
  twenty-one critic's last gap, the overlay
  guard over-guarding the live unlinked
  connect screen. The overlay rule also named
  the pairing gate, so while pairing held the
  painted connect doors died: ManageProfiles
  no longer opened the account switcher,
  StartFresh no longer opened its confirm,
  and the bug center, about dialog, dialog,
  account switcher and menu doors refused
  beside Connect, a door-reachable regression
  the linked-only Connect guards never
  probed. The overlay rule now names only a
  standing gate and the lock screen, the
  screens no overlay paints beside, while
  the profile and settings landings out of
  those overlays keep standing down before
  linking at their own doors and in the
  landing itself. The same sweep closed the
  mutation-before-guard tail: the attach door
  ends the caption edit only once its column
  paints, so behind a gate, beside Lock or
  beside Connect the edit stands whole and no
  refusal toasts over the screen, its closing
  arm and painted opening still answering;
  the two shot doors insert no poll expansion
  and stand no selection behind a gate or
  beside a whole-window screen; the
  toast-only shortcut arms (call end,
  archive, block, mute, chat info and attach
  with no chat open) stay silent beside the
  linked connect screen and behind a gate
  and still answer beside the painted panel,
  an active call still answering beside
  Connect where its stage paints; the voice
  speed chord steps only where its note row
  paints; and the communities typing arm
  names its panel, whose sheet renders
  inside it, while the channels sheet
  overlay keeps counting as painted beside
  Connect. The seam is locked by one
  headless shell test collecting 45 faces
  across the unlinked overlay doors and
  landings, the attach, shot, toast and
  voice doors and the typing arms, with the
  linked, closing and beside-Chats guards,
  failing at `d35c587` with the 25 defect
  faces false and the 20 guards true (the
  seven unlinked overlay faces true at
  `bec2c8f`, the regression),
  passing with the fix. Gate once on the
  lane box: fmt clean after the one rustfmt
  hunk was applied, clippy `-p gpui-app
  --all-targets -D warnings` clean with and
  without `headless-shots`, 795 gpui-app
  tests passed (2 ignored doc tests), 825
  with `headless-shots` (824 before this
  round, 1 net new; 1 ignored capture). No paint code
  changed, so no capture run this round.
  Still UNVERIFIED: the stage in a real GPU
  window (pointer drags, the painted cursor
  per zone, Tab order, click ring and focus
  return with a screen reader and IME), a
  live send of an edited or pasted photo
  through the worker against a real linked
  account (no QR scan), sticker packs beyond
  the empty state, Windows and macOS, and
  the native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the
  tray entry is still interim anatomy; the
  1:1 verdict belongs to the independent
  critic on re-review.

  A twenty-fourth fix round closed the round
  twenty-two critic's last gap, the send doors
  and the voice chord still answering beside
  Connect and behind the gate. The
  twenty-third round's toast sentence named
  only the toast-only shortcut arms; the send
  doors were outside that scope and still
  toasted "Select a chat first" over the
  whole-window screen. The SendPtt chord now
  finishes a standing recording only beside
  the painted bar, so beside Connect, linked
  or not, the take and any caption edit beside
  it stand whole, while the painted send disc
  and the chord beside Chats still finish. The
  sticker, local GIF, location and contacts
  send doors stand down behind a gate or
  beside a whole-window screen before any
  refusal or dispatch, and their no-chat
  refusal rides the same silent-behind-a-screen
  toast as the drawer, confirm, mute, archive
  and attach doors; the remaining no-chat
  sites (poll, event, the staged tray and
  start recording) ride that toast too, so no
  "Select a chat first" site answers over a
  screen that paints no chat. The forward send
  stands down at its head the same way, its
  picker and picks standing whole beside
  Connect while a forward beside Chats still
  sends. The staged send
  stands down at its head the same way, so a
  foreign or standing album keeps its files,
  caption and edit whole for the screen to
  lift instead of draining behind it with the
  different-chat toast, while beside Chats the
  foreign-stage backstop still drops and a
  standing send still refuses. The seam is
  locked by one headless shell test collecting
  43 faces across the voice chord, the
  four send doors, the staged tray and the
  remaining no-chat sites, with the
  beside-Chats guards, failing at `e8ab030`
  with the 24 defect faces false and
  the 19 guards true, passing with the
  fix. Gate once on the lane box: fmt clean,
  clippy `-p gpui-app --all-targets -D
  warnings` clean with and without
  `headless-shots`, 795 gpui-app tests
  passed (2 ignored doc tests), 826
  with `headless-shots` (825 before this
  round, 1 net new; 1 ignored capture). No
  paint code changed, so no capture run this
  round. Still UNVERIFIED: the stage in a real
  GPU window (pointer drags, the painted
  cursor per zone, Tab order, click ring and
  focus return with a screen reader and IME),
  a live send of an edited or pasted photo
  through the worker against a real linked
  account (no QR scan), sticker packs beyond
  the empty state, Windows and macOS, and the
  native screenshot pair; the
  stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic
  on re-review.

  A twenty-fifth fix round closed the round
  twenty-three critic's last gap, the direct
  recording doors and the voice-speed pill still
  answering beside Connect and behind the gate.
  The send disc now finishes a standing
  recording only beside its painted bar, so
  beside Connect, beside Lock or behind a gate
  the take and any caption edit beside it stand
  whole, the SendPtt chord rule at the door
  itself, while the painted disc beside Chats
  still finishes and the five-minute cap keeps
  watching behind a screen instead of stranding
  the take. The pause disc, a mic release and
  the lock gesture stand down the same way
  before any pause, lock, press-stamp clear or
  caption blur, through the composer event
  arms as well as the doors, and still answer
  beside Chats; cancelling a take stays a
  closing door and answers beside Connect. The
  speed pill mutates no rate map beside a
  whole-window screen or behind a gate and
  cycles beside Chats, the chord rule at the
  pill door itself. The same sweep guards the
  play disc and the waveform seek, which start
  and refuse nothing beside Connect or behind
  the gate and answer beside Chats, and a
  fetched note parks its start behind a screen
  instead of playing where its row paints
  nowhere. The composer comment that finishing
  a recording stays allowed everywhere is
  reconciled to the painted bar in the same
  commit. The seam is locked by one headless
  shell test collecting 26 faces across
  the finish, pause, release, lock, cancel,
  speed, play and seek doors, with the
  beside-Chats and closing guards, failing at
  `9bd044b` with the 19 defect
  faces false and the 7 guards true, passing with
  the fix. Gate once on the lane box: fmt clean
  after the one rustfmt hunk was applied, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 795 gpui-app
  tests passed (2 ignored doc tests), 827
  with `headless-shots` (826 before this
  round, 1 net new; 1 ignored capture). No paint code
  changed, so no capture run this round. Still
  UNVERIFIED: the stage in a real GPU window
  (pointer drags, the painted cursor per zone,
  Tab order, click ring and focus return with a
  screen reader and IME), a live send of an
  edited or pasted photo through the worker
  against a real linked account (no QR scan),
  sticker packs beyond the empty state, Windows
  and macOS, and the native screenshot pair;
  the stage-before-send preview screen itself
  (doc_preview) remains unported, so the tray
  entry is still interim anatomy; the 1:1
  verdict belongs to the independent critic on
  re-review.
- Batch 29 i18n lane (lane `feat/gpui-i18n29` over batch
  28 `b4c069a`): the GPUI catalogs now carry every egui
  key. Measured before: 1029 unique keys across the
  central table (790) and the calls, channels,
  communities and status module tables (242 entries,
  with `notice.retry` in three tables and
  `profile.link_copied` in two), so 645 of the 1482 egui
  keys resolved nowhere and an Indonesian surface fell
  back to English or the raw key. The missing keys
  (about_page, bug_center, business, connect, editor,
  voice, empty, profile, attach, custom_theme and the
  long tail) were copied verbatim, English and
  Indonesian, from `crates/app/locales/*.toml` and
  `id/*.toml` into the central catalog, the one table
  every `label(key, fallback)` site reaches; the two
  duplicated keys moved there too and their module
  copies were deleted. Measured after: 1674 unique keys
  (1437 central, 237 module, no key in two tables),
  which is all 1482 egui keys plus 192 GPUI-only keys,
  key-identical English and Indonesian in every table.
  Of the 317 literal-key `label(key, fallback)` sites
  (255 unique keys; an earlier count of 318/256 was off by
  one in both), the two that
  fell back before (`conversation.editing_message`,
  now catalogued, and `chat.you`, rekeyed to the
  catalogued `common.you`) now resolve in Indonesian,
  so no label site falls back. The status module table
  also carried English values on its Indonesian side
  for 19 keys under a stale partial-catalog note; those
  now carry the locale files' Indonesian verbatim, and
  `notice.retry` resolves for the status surface that
  already asked for it. Keys for surfaces GPUI has not
  painted yet (the photo editor's 28 `editor.*` keys
  among them) stand in the catalog ahead of the paint,
  and the business and voice keys are catalogued while
  those surfaces keep their standing string wiring.
  Two tests pin the counts and the disjoint module
  tables; the value guards named at the end of this entry
  pin the wording. The
  capture run gained the About dialog and the bug
  center (over an empty log, no fabricated entry) in
  both schemes and both locales. Gate once on the lane
  box (busy-heron-62096, resumed, fresh checkout at
  `b4c069a`, patch gzip sha256 verified identical local
  and box before applying, formatted tree transferred
  back with its gzip sha256 verified identical): fmt
  clean, clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 757 gpui-app
  tests passed in both configurations (755 before, 2
  new; 1 ignored capture with the feature, 2 ignored
  doc tests in both), and the capture run writing 128
  PNG (120 before, the About dialog and bug center
  pairs 8), every report at `missing_tiles=0`, the
  Indonesian settings, connect, About dialog and bug
  center shots among them. The critic round then closed
  the duplication this lane left standing: `new_chat`
  and `search` still carried verbatim copies of the 41
  catalogued fields their `Strings` structs name (30 in
  `new_chat`, 28 central plus the two `chats.*` lookup
  lines in the `calls` table; 11 in `search`, all
  central) under notes claiming the catalog had not
  copied them yet. Both structs now resolve those fields
  through their keys in `for_locale`, the fields with no
  catalog key yet (28 in `new_chat`, 21 in `search`)
  keep their paired local wording, and the stale notes
  say so. The value guard grew with it: two keys per
  completed group pinned with the locale files' wording
  in both locales, every pinned key one the completion
  itself copied in, two keys per module table pinned to
  that table's own wording (not every module key came
  from the locale files; `calls.clear_history` and
  `channels.post_hint` are GPUI-only), and a
  field-to-key mapping test in each rewired module, so a
  swapped mapping or a one-sided value edit fails a test
  instead of painting. A re-critic round then caught the
  guard as first written pinning keys the completion had
  not copied (the GPUI-only `about_page.auto_check_caption`
  and `common.you`, plus pre-existing `common.cancel` and
  seven more catalogued before the lane) under that claim;
  the pins now name only completion-copied keys, the
  `common` pair replaced by an `attach` pair, still 24
  pins over 12 groups, each verified against the locale
  files and the pre-lane catalog. Gate once on the critic box
  (heroic-guppy-05228, resumed at `eba9ea3`, patch gzip
  sha256 verified identical local and box before
  applying, paused after): fmt clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 760 gpui-app tests passed in
  both configurations (757 before, 3 new; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). No capture rerun: no shot or value changed, the
  rewired fields resolve to the same strings the copies
  carried, verified verbatim field by field before the
  move. Gate for the pin correction once on the same box
  (heroic-guppy-05228, resumed, patch gzip sha256 verified
  identical local and box before applying, paused after):
  fmt clean, the 11 i18n tests passed, and the full 760
  gpui-app tests passed with 2 ignored doc tests; no
  clippy or capture rerun, the change is test pins and
  comments only. A lane audit then re-measured the
  catalog against the locale files (all 1482 egui keys
  present, 1674 unique, no key in two tables, the 317
  literal-key `label` sites all resolving) and found the
  search
  date picker's month discs still carrying English-only
  accessible names outside `Strings`, plus full month
  names duplicated in local tables beside the catalog's
  `time.month_*` keys. The discs now resolve through
  paired `prev_month` and `next_month` fields (23
  no-key fields in `search`), and the picker title and
  the Indonesian date chip read `i18n::month_name`, the
  local full-month tables deleted with identical
  values. An independent critic then returned BELUM on
  five gaps, closed in this round. (1) Chat-row accessible
  names hardcoded English state words (`pinned`, `muted`,
  unread counts) in `a11y::chat_row_label` with no locale,
  heard on search, chat-list and communities rows; the
  helper and its callers now thread the locale, pinned and
  muted resolve through two new GPUI-only keys
  (`chats.row_pinned`, `chats.row_muted`, catalog passive
  forms in label case, since no egui key carries the
  adjective) and unread through `conversation.unread_*`,
  so the catalog stands at 1676 unique keys (1439 central,
  194 GPUI-only). The shell's hardcoded `Back to chats`
  and `Close` accessible names resolve through
  `settings.back_chats` and `common.close` the same way.
  (2) The value guard pinned only 24 of the roughly 647
  completion-copied keys plus 8 module keys, and the
  placeholder and empty checks iterated the central table
  alone. It now locks every value: all 1482 egui keys are
  checked against the locale files themselves
  (`include_str!` of `crates/app/locales`, both locales,
  the four documented deviations pinned exact), a pinned
  FNV-1a snapshot hash folds every key and value in all
  five tables so the 194 GPUI-only values are locked too,
  and the empty and placeholder checks iterate all five
  tables. Any one-sided edit, swap, emptying or dropped
  placeholder in any table fails a test. (3) Stale notes
  the lane left standing (the status partial-catalog note,
  two "core catalog subset" mentions) now say what the
  catalog is. (4) Catalogued is not wired, measured: 621
  of 1676 keys still have no literal reference outside
  their table definitions and tests, by group about_page
  65 of 90, profile 63 of 195, business 54 of 63, attach
  51 of 53, editor 28 of 28, bug_center 27 of 53,
  conversation 25 of 41, custom_theme 24 of 52, notice 23
  of 30, voice 20 of 20, the rest in smaller groups.
  Those keys stand ahead of paint or behind standing
  struct wiring in other lanes (business, voice, attach,
  editor) and are not claimed as wired. What this lane
  painted no longer duplicates the catalog: the connect,
  update-dialog, account-menu, crash and bug-center
  surfaces paint from `ConnectStrings`, whose 115 catalog
  fields now resolve through their keys in `for_locale`
  (a mapping test pins every field in both locales; six
  fields whose struct Indonesian had drifted from the
  catalog now paint the catalog wording), leaving 12
  paired no-key fields. The About dialog already painted
  through `label` sites; its unreferenced keys are dialog
  states GPUI has not painted. `new_chat`'s unread
  `load_failed` field is deleted, the failed state paints
  the caller's reason; 27 paired no-key fields remain
  there. Literal-key `label` sites now measure 314 over
  254 unique keys (five shell connect overrides deleted
  as redundant, two accessible names added), all
  resolving. Gate once on the lane box
  (classic-seagull-36892, resumed, patch gzip sha256
  verified identical local and box before applying, paused
  after): fmt clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`,
  763 gpui-app tests passed in both configurations (760
  before, 3 new; 1 ignored capture with the feature, 2
  ignored doc tests in both), and the capture run writing
  128 PNG, every report at `missing_tiles=0`. Still
  UNVERIFIED: the Indonesian paint
  in a real GPU window with a screen reader and IME, and
  every catalogued key whose surface GPUI has not painted
  yet, counted above.
  A second critic round then returned BELUM on three
  gaps in that fix round, closed here. (1) The connect
  Starting line resolved `connect.status_connecting`
  through the central catalog while the key lived in the
  calls table, so it painted the raw key in both locales;
  the key now lives in the central catalog (the calls
  `s()` falls back to central first, so call paint is
  unchanged), the connect mapping test asserts `try_t`
  is `Some` for every one of its rows instead of comparing
  against `t` alone, and a new guard enumerates the
  literal lookups in the crate and asserts each key
  resolves in the table that lookup searches. (2) The update
  dialog and toast and the bug center still painted
  English literals beside catalog keys that existed:
  the dialog Ready bodies, the toast Available,
  Downloading and Ready lines, and `Fixed in {version}`
  now paint through their nine catalog keys as new
  `ConnectStrings` fields (136 fields, 124 catalog, the
  same 12 paired no-key fields), templates filled at
  the paint site. (3) The chat-list archived empty state
  painted a hardcoded English title; it and the search
  archived page now share the GPUI-only central key
  `chats.archived_empty` (the egui catalogs carry no
  such line), and the filter empty state's unreachable
  English fallback is an exhaustive match over the
  filter enum. The catalog now stands at 1677 unique
  keys (1441 central, calls 50, channels 65,
  communities 54, status 67; 195 GPUI-only), and the
  catalogued-but-unwired count drops to 613 of 1677
  (about_page 58 of 90, bug_center 26 of 53, the other
  groups as counted above), still ahead of paint or
  behind standing struct wiring, not claimed wired.
  Gate once on the lane box
  (classic-seagull-36892, resumed, patch gzip sha256
  verified identical local and box before applying, paused
  after): fmt clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`,
  764 gpui-app tests passed in both configurations (763
  before, 1 new literal-lookup guard; 1 ignored capture
  with the feature, 2 ignored doc tests in both), and
  the capture run writing 128 PNG, every report at
  `missing_tiles=0`. Still UNVERIFIED: the Indonesian paint
  in a real GPU window with a screen reader and IME.
  A third critic round then returned BELUM on the
  guard's scope alone, closed here with no paint change.
  The literal guard now also scans the `tr` wrappers
  (the generic surfaces helper and the info-dock helper,
  key in either position or a branch), the bare imported
  `t` / `tf` / `try_t` / `plural` forms, whitespace
  before the parenthesis, and raw-string keys: 1299
  literal lookup sites, each resolving in the table it
  names. Its source list is pinned against the `lib.rs`
  module declarations, so a new module file fails the
  guard until it joins the list, and the fallback-probe
  allowances are exact counts, so one more site naming a
  probe key fails instead of standing exempt. A second
  guard inventories every key-shaped string literal in
  the crate (5504 sites), so a key named away from its
  lookup, in a const, a match arm or a chip table,
  resolves in some table; filenames, domains and the
  fallback probes are allowlisted by exact count. Gate
  once on the lane box (classic-seagull-36892, resumed,
  patch gzip sha256 verified identical local and box
  before applying, formatted file sha256-identical back,
  paused after): fmt clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 765 gpui-app tests passed in both
  configurations (764 before, 1 new inventory guard; 1
  ignored capture with the feature, 2 ignored doc tests
  in both). No capture run: no paint changed. Still
  UNVERIFIED: the Indonesian paint in a real GPU window
  with a screen reader and IME.
  A fourth critic round then returned BELUM on the
  guard's enumeration again, proven by execution on its
  own box: import aliases, a function-pointer binding,
  escaped and dotless literal keys, a `pub(crate) mod`
  file, dynamic central keys and a comment parenthesis
  in a `tr` list all named a calls-only key through a
  central lookup and passed both guards, while no paint
  was wrong. Closed here with no paint change. The
  literal guard now scans the aliased and bound forms
  beside the qualified and bare ones, unescapes literal
  keys and asserts dotless ones, folds same-file consts,
  `concat!` and fully literal `format!` arguments
  against the table their lookup searches (both plural
  keys, each on its own), and blanks comments before
  scanning: still 1299 statically named lookup sites.
  Its source list is pinned against every module
  declaration whatever its visibility, submodule paths
  and `include!` targets, and target discovery is off
  in the crate manifest, so a new module file fails the
  guard until it joins the list and no stray target file
  compiles unscanned. The dotted inventory unescapes
  before checking and allowlists filenames, domains and
  fallback probes by exact count per file (5504 sites),
  so a removed filename site cannot offset a new one in
  another file, and a non-catalog const feeding a lookup
  fails the literal guard whatever the allowance says.
  Two scopes stand explicit. A `format!` key with a
  runtime hole cannot fold: its template joins a pinned
  inventory (the month and weekday templates in
  `i18n.rs` today) and its runtime value is not
  verified against any table. A key reaching a lookup
  through a runtime variable is asserted only where it
  is named, in some table, by the dotted inventory, not
  against the table its lookup searches. Regression
  probes in the guard tests pin each bypass form the
  critic executed.
  Gate once on the lane box (classic-seagull-36892,
  resumed, patch gzip sha256 verified identical local
  and box before applying, formatted file
  sha256-identical back, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`,
  766 gpui-app tests passed in both configurations (765
  before, 1 new bypass-forms probe; 1 ignored capture
  with the feature, 2 ignored doc tests in both; one
  default-configuration run in the gate sequence failed
  a single test whose name the log filter dropped, and
  three reruns passed 766). The bypass probes were also
  executed against the pre-fix guards on the box, where
  they passed, and against the fixed guards, where they
  fail. No capture run: no paint changed. Still
  UNVERIFIED: the Indonesian paint in a real GPU window
  with a screen reader and IME.
  A fifth critic round then returned BELUM on the guard's
  enumeration again, executed on its own box: the plain
  module-path form already used 47 times in the tree
  (`calls::s` in shell, `status::s`/`sf` in video_stage)
  was not scanned at all, and alias chains, cross-file
  `pub use` re-exports, a `macro_rules!` wrapper,
  parenthesised, block and cast arguments, `self::t`
  inside `i18n.rs`, statically named keys reaching a
  lookup indirectly (let, lowercase and chained and
  cross-file and scoped and type-alias consts, array
  index, closure, wrapper function and method, branch,
  function-pointer array, `concat!(..).into()`), a
  dynamic `include!`, a `cfg_attr` path, a new `build.rs`
  and an explicit extra `[[bin]]` all passed both guards,
  while no paint was wrong and the 47 plain sites all
  resolved. Closed here with no paint change. The text
  scan is replaced by an AST guard: every scanned source
  is parsed with `syn` (a test-only dev-dependency, the
  shipped binary carries no parser), every call's callee
  is resolved through imports, alias chains, re-exports,
  glob imports, function-pointer and closure bindings and
  crate-defined wrappers (a parameter flowing into a
  lookup, free function, method or `macro_rules!`), and
  every statically named key argument folds (literal in
  any spelling, let/const/static binding in any file,
  branch, array, tuple or struct field, `concat!`, fully
  literal `format!`, string constructors, a crate
  function or method returning a static key, resolved
  against the receiver's impl type). A static form the
  guard cannot fold is an error, never a silent pass.
  The enumeration now counts 2312 statically named lookup
  keys, each resolving in the table its lookup searches,
  beside the dotted inventory's 5504 key-shaped literals
  resolving in some table with per-file exact allowances;
  the allowance swap through a let fails the literal
  guard against the lookup's own table. The source list
  is pinned against the files the scanned sources
  declare, with `#[path]` and literal `include!` targets
  resolved as the compiler resolves them (against the
  declaring file's directory) and a dynamic include, a
  `cfg_attr` path or a macro declaring a module rejected;
  the manifest surface is pinned (target discovery off,
  exactly the one binary target at `src/main.rs`, no
  build script declared or present, no cargo config
  redirecting compilation), so no unscanned file compiles
  through a target, a build script or a generated
  include. The two explicit scopes stand as the critic
  accepted them: a `format!` key with a runtime hole
  joins the pinned template inventory (the month and
  weekday templates) with its runtime value unverified,
  and a genuinely runtime key (a parameter, a field, an
  external function or macro expansion) is asserted only
  where its literal is named, in some table, by the
  dotted inventory, not against the table its lookup
  searches. Regression probes in the guard tests pin each
  bypass form the critic executed, and the combined
  real-file probe fails the new guards on the box where
  it passed the old ones in the critic's execution. Gate
  once on the lane box (classic-seagull-36892, resumed,
  patch gzip sha256 verified identical local and box
  before applying, formatted file sha256-identical back,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 766 gpui-app tests passed in
  both configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture run:
  no paint changed. Still UNVERIFIED: the Indonesian
  paint in a real GPU window with a screen reader and
  IME, and the runtime values of the two pinned format
  templates.
  A sixth critic round then returned BELUM on the guard's
  enumeration again, executed on its own box: callee
  indirection (a `Box<dyn Fn>` holding the lookup, a
  generic wrapper function and struct, a closure
  returning the lookup, a Deref callable, a trait method
  on `&str`, a raw-identifier alias), key indirection (an
  associated function, a trait associated const, an
  if-let, an iterator element, `Cell`, `Rc` and
  `thread_local!` containers, a custom `Index`, a macro
  returning the key, and a key built by `push_str`), and
  two manifest spellings (a spaced `[[ bin ]]` extra
  target and a quoted `"build"` key) all named a
  calls-only key through a central lookup, or compiled
  unscanned, and passed both guards, while no paint was
  wrong. Closed here with no paint change. The guard now
  taints both sides of a lookup: the callee resolves
  through containers, Deref, generic wrappers settled
  against the callable actually passed, and trait
  methods on the key itself, and every statically named
  key folds through associated functions and consts,
  pattern and iterator bindings, containers, custom
  `Index`, macro expansion and string mutation, with a
  static form it cannot fold an error rather than a
  silent pass. The twelve further forms the critic
  queued (`use` inside a function, an inline module
  reaching through `super`, `AsRef`, `Mutex`, `Arc`,
  `replace`, an enum match, a table find, a function
  type alias, `Box<dyn FnOnce>`, an async key and
  `strip_prefix`) are swept into the same regression
  probes. The manifest pin parses TOML (a test-only
  dev-dependency, already in the lockfile), so every
  spelling Cargo accepts for an extra target or a build
  script is the same manifest here. The enumeration now
  counts 2755 statically named lookup keys (2312 at the
  fifth round: the taint enumeration also folds the
  mapping-table loops in connect, search and new_chat,
  the entry tables in settings_deep, the
  completed-group pins in `i18n.rs` and the `search_pill`
  key parameter its handler flow used to shadow, less
  duplicate match arms and dead precisely-typed
  `label_key` arms the old widening counted more than
  once), each resolving in the table its lookup
  searches, beside the dotted inventory's 5504
  key-shaped literals. The two explicit scopes stand:
  a `format!` key with a runtime hole joins the pinned
  template inventory with its runtime value unverified,
  and a genuinely runtime key is asserted only where its
  literal is named, in some table, by the dotted
  inventory, not against the table its lookup searches.
  Gate once on the lane box (delicate-goat-60139, patch
  gzip sha256 verified identical local and box before
  applying, formatted file sha256-identical back,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 766 gpui-app tests passed in
  both configurations (1 ignored capture with the
  feature, 2 ignored doc tests in both). The combined
  real-file probe (a boxed lookup and a `push_str` key
  naming the calls-only key in `info_dock.rs`, and the
  spaced `[[ bin ]]` and quoted `"build"` manifest
  spellings) fails the new guards on the box where the
  same forms passed the old guards in the critic's
  execution. No capture run: no paint changed. Still
  UNVERIFIED: the Indonesian paint in a real GPU window
  with a screen reader and IME, live QR pairing,
  Windows and macOS, and the runtime values of the two
  pinned format templates.
  A seventh critic round then returned BELUM on the
  guard's enumeration again, executed on its own box:
  a key built from numeric bytes or code points
  (`str::from_utf8` and `String::from_utf8` over a byte
  array, `char::from_u32` collected), the parts of
  `split_once` and `rsplit_once` on a literal that is
  not key-shaped, an iterator accumulator (`fold`,
  `reduce` and `scan`, and a `chars` collect), a
  `macro_rules` repetition wrapping the lookup, and
  `mem::replace` and `mem::swap` moving the new key
  into the binding that paints all named a calls-only
  key through a central lookup and passed both guards,
  eleven planted forms in a real file included, while
  no paint was wrong. Closed here with no paint
  change. The guard now folds a static byte or code
  point sequence into the string it names and fails
  closed on a static sequence it cannot fold, cuts a
  static literal at a static split separator, runs an
  accumulator over the known element list in order
  (an empty `String` seed folds as the empty key, and
  `scan` carries its state binding through each step),
  expands a macro repetition once per argument it
  binds, and stores the new value of a
  `mem::replace`, `mem::swap` or `mem::take` into the
  destination binding it paints through. The
  enumeration now counts 2762 statically named lookup
  keys (2755 at the sixth round: the element-wise
  iterator flow also enumerates the seven
  `ROOT_WHATSAPP` subtitle keys in settings_deep
  through the filter and collect into the root rows,
  measured as the only change in the enumerated key
  list against the sixth round), each resolving in
  the table its lookup searches, beside the dotted
  inventory's 5504 key-shaped literals. The two
  explicit scopes stand: a `format!` key with a
  runtime hole joins the pinned template inventory
  with its runtime value unverified, and a genuinely
  runtime key is asserted only where its literal is
  named, in some table, by the dotted inventory, not
  against the table its lookup searches. Gate once on
  the lane box (delicate-goat-60139, file sha256
  verified identical local and box before the gate,
  formatted file sha256-identical back, paused after):
  fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 766 gpui-app tests
  passed in both configurations (1 ignored capture
  with the feature, 2 ignored doc tests in both). The
  thirteen round seven forms in the guard
  regression probes name the calls-only key through
  the central lookup and are captured by the new
  guard on the box where the same forms passed the
  old guard in the critic's and the fixer's execution,
  and the combined real-file probe fails the new
  literal guard naming that key. No capture run: no
  paint changed. Still UNVERIFIED: the Indonesian
  paint in a real GPU window with a screen reader and
  IME, live QR pairing, Windows and macOS, and the
  runtime values of the two pinned format templates.
  An eighth critic round then returned BELUM on the
  guard's enumeration again, executed on its own box:
  a key built by an unrecognised static String, byte
  or char operation (a push loop over chars,
  `format_args!` rendered to a string, a `Box<str>`
  conversion, bytes decoded by xor or by adding one,
  byte chunks and byte iteration collected as chars,
  and an `encode_utf16` and `from_utf16` round trip),
  a key bound by destructuring an enum payload, a
  `macro_rules` callee fragment and a macro calling
  another macro, and a key sent through an mpsc
  channel all named a calls-only key through a
  central lookup and passed both guards, twelve
  planted forms in a real file included, while no
  paint was wrong. Closed here with no paint change.
  The guard now folds static numeric values through
  arithmetic and casts, runs a push loop and a
  `for_each` building a key element by element in
  order, folds the parts of a static split, lines,
  chunks and drain or splice range exactly, applies
  exact range mutation, retain, extend and ascii
  case mutation to the binding it changes, binds an
  enum or tuple-struct payload to its arguments,
  scans the expansion a macro invocation actually
  produces when its callee or inner macro only
  appears after substitution, and pairs an mpsc
  sender with its receiver so a sent key taints the
  receiving binding, while a static key sent on an
  unpaired channel fails closed. The same-class
  sweep (a write hole, exact replace, retain, drain
  and splice forms, reversed chars, a range get, a
  find slice, `Cow` and `Rc` conversions, a macro
  expression callee, a macro calling a wrapper
  function, an enum payload in a match arm and a
  `try_recv` channel) stands in the guard regression
  probes beside the twelve. A collect now keeps its
  elements and a zip pairs them, so the module
  tables' disjointness probes enumerate like any
  other lookup; each module key stands allowed
  exactly once through the central `try_t` and, where
  the probe also paints it through the module lookup,
  exactly twice there, and one more site naming it
  in its own file is asserted and fails. The
  manifest pin also covers the dependency and
  workspace surface: no workspace, patch or replace
  table, no build-dependencies with or without a
  target table, no git dependency, and path
  dependencies only the seven workspace crates this
  manifest already names, whose dependency direction
  forbids them naming this crate's lookup and none
  of which is a proc-macro crate; a new path or git
  dependency fails the guard until it joins the list
  on purpose with that checked. That manifest
  surface stands proven by the synthetic manifest
  probes in the guard tests, not by compiling a
  real member or patched crate. The enumeration
  still counts 2762 statically named lookup keys,
  each resolving in the table its lookup searches,
  beside the dotted inventory's 5504 key-shaped
  literals. The two explicit scopes stand: a
  `format!` key with a runtime hole joins the pinned
  template inventory with its runtime value
  unverified, and a genuinely runtime key is asserted
  only where its literal is named, in some table, by
  the dotted inventory, not against the table its
  lookup searches. Gate once on the lane box
  (delicate-goat-60139, patch gzip sha256 verified
  identical local and box before applying, formatted
  file sha256-identical back, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 766 gpui-app tests passed in both
  configurations (1 ignored capture with the feature,
  2 ignored doc tests in both). The thirty-two round
  eight forms in the guard regression probes name the
  calls-only key through the central lookup and are
  captured or fail closed in the new guard, and the
  twelve core forms planted in `info_dock.rs` on the
  box fail the new literal guard naming that key,
  where the same forms passed both guards in the
  critic's execution. No capture run: no
  paint changed. Still UNVERIFIED: the Indonesian
  paint in a real GPU window with a screen reader and
  IME, live QR pairing, Windows and macOS, and the
  runtime values of the two pinned format templates.
  A ninth critic round then returned BELUM on the
  guard's enumeration again, executed on its own box:
  a key built by an iterator, container or thread
  form the guard did not recognise (an `encode_utf8`
  into a buffer, a slice `concat`, an `iter::once`
  chain, a `cycle` and `take`, a `step_by`, an
  `enumerate` and `filter_map`, an `array::from_fn`,
  a `VecDeque` pop, a `split_off` and a scoped
  thread) named a calls-only key through the central
  lookup and passed both guards in a real file, six
  more forms folded to the wrong key, a key literal
  in a workspace crate reached the central lookup
  through a runtime variable with no enumeration at
  all, and the manifest pin checked a path
  dependency's name but not its target, while no
  paint was wrong. Closed here with no paint change.
  The guard now folds iterator adapters exact where
  the count or predicate is static (take, skip,
  step, cycle, chain, once, repeat, enumerate pairs,
  filter, filter_map, take_while, skip_while,
  intersperse, flatten, partition and unzip), folds
  container and thread forms exact (slice and vector
  concat, append, insert and remove, dedup, rotate,
  swap_remove, retain, insert_str, split_at,
  split_off, VecDeque ends, an `encode_utf8` buffer
  and a thread scope or spawn through its join), and
  applies a static format spec (precision, width,
  alignment and debug) instead of folding the raw
  value, so the trim chain, filter, skip and take,
  insert and remove, append and format precision
  forms fold to the key they build. A key-shaped
  literal in the seven path dependencies now stands
  enumerated against the central catalog, the table
  the shell lookup searches with the key core's
  error text returns: 105 such literals, the eleven
  central keys among them, and filenames, domains
  and test data allowlisted by exact count per file,
  so one more site naming one fails; none of the
  seven is a proc-macro crate, none declares a build
  script, the one build script on disk declares a
  cfg name and generates nothing, and none exports
  a macro. The manifest pin now pins each path
  dependency's target exact in every dependency
  table, rejects a workspace dependency, a renamed
  package outside the standing renames, a registry
  and any unpinned spec key, and reads the root
  manifest, where no patch or replace table stands
  and the workspace dependencies stand pinned to
  the three registry crates already named, with no
  path or git definition to inherit. The enumeration
  now counts 2752 statically named lookup keys,
  each resolving in the table its lookup searches,
  beside the dotted inventory's 5504 key-shaped
  literals: the exact fold drops duplicate copies
  the old widening counted in channels and search
  and enumerates fifteen distinct keys it missed,
  measured as the whole change in the enumerated
  key list against the eighth round, with no
  distinct key lost. The two explicit scopes stand:
  a `format!` key with a runtime hole joins the
  pinned template inventory with its runtime value
  unverified, and a genuinely runtime key is asserted
  only where its literal is named, in some table, by
  the dotted inventory, not against the table its
  lookup searches. Gate once on the lane box
  (delicate-goat-60139, patch gzip sha256 verified
  identical local and box before applying, formatted
  file sha256-identical back, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 767 gpui-app tests passed in both
  configurations (1 ignored capture with the feature,
  2 ignored doc tests in both). The thirty-five round nine forms
  in the guard regression probes name the calls-only
  key through the central lookup and are captured or
  fail closed in the new guard, and the ten core
  forms planted in `info_dock.rs` on the box, with
  one core error-text key renamed to that key, fail
  the new guards, the workspace guard naming it and
  the literal guard failing closed, where the same forms
  passed both guards in the critic's execution; a
  path dependency spelled to another directory and
  a workspace dependency planted in the real
  manifest fail the manifest pin, with every planted
  file restored sha256-identical. No capture run: no
  paint changed. Still UNVERIFIED: the Indonesian
  paint in a real GPU window with a screen reader and
  IME, live QR pairing, Windows and macOS, the
  runtime values of the two pinned format templates,
  and a real member, patched or path-elsewhere crate
  compiling against this manifest, which the
  synthetic manifest probes and the planted spelling
  stand in for.
  A tenth critic round then returned BELUM on the
  guard's enumeration again, executed on its own box:
  a key bound through a let by a method, iterator,
  container or synchronisation form the guard did not
  recognise (an `as_mut_str`, a `Cow` `into_owned`, a
  `Result` `ok`, a map `into_keys`, a set `pop_first`,
  an iterator `max` or `nth_back`, a `OnceLock`
  `get_or_init`, a channel `try_iter`, a `parse`, a
  byte `to_vec` and `from_utf8`, a `stringify!`, a
  xor byte sequence, a closure or function parameter
  destructure, a macro ident with `stringify!`, an
  `iter::successors`, a thread `Builder` spawn, a
  UFCS `Index` or `from_iter`, a map `keys` loop, a
  `split_at_mut` and an `escape_default` collect)
  named a calls-only key through a central lookup and
  passed both guards in a real file, a key built by
  `concat!` in the core error text passed the
  workspace guard once its pins were bumped, and
  further manifest spellings stood unproven either
  way, while no paint was wrong. Closed here with no
  paint change. The guard now fails closed
  generically: a static value passed through an
  unknown method, call, macro or operator, however it
  is bound, carries a sentinel key no table carries
  instead of widening to runtime, a `stringify!`
  folds to the key it names, a destructuring closure
  or function parameter binds its parts from the
  argument actually passed, and an unknown UFCS or
  external form over a static argument fails the
  same way. The enumeration covers shipped code only:
  a `cfg(test)` item cannot paint in the shipped
  binary, so the test probes and the guard's own
  verification lookups over the keys it enumerated
  stand outside it. The workspace guard folds the
  forms that build a key in a path dependency
  without naming it as one literal (a `concat!`,
  `stringify!` or fully literal `format!`, a byte or
  char array, and string literals inside macro
  tokens) into the same enumeration against the
  central catalog, and fails closed on a `concat!`
  part it cannot fold, an include outside the pinned
  spell dictionaries and media fixtures, an
  environment read beyond the package version, an
  exported macro, a module path escaping the scanned
  tree, a library target moved out of that tree and
  the one core build script changed from its pinned
  content. The manifest pin now also names every
  top-level, package and binary target key, pins the
  feature set exact, rejects a public dependency,
  and reads the root manifest's member and default
  member sets, workspace package and lints keys,
  profile keys and workspace dependency feature sets
  exact, with a cargo config in the crates directory
  rejected beside the crate and root ones. The
  enumeration now counts 2189 statically named
  lookup keys in shipped code (2752 at the ninth
  round, which also counted the `cfg(test)` probes),
  each resolving in the table its lookup searches,
  beside the dotted inventory's 5504 key-shaped
  literals and the workspace guard's 136 key-shaped
  literals in the path dependencies, the sixteen
  central keys among them. The two explicit scopes
  stand: a `format!` key with a runtime hole joins
  the pinned template inventory with its runtime
  value unverified, and a genuinely runtime key is
  asserted only where its literal is named, in some
  table, by the dotted inventory, not against the
  table its lookup searches. Registry proc-macro
  expansion, a derive among it, likewise stands in
  that runtime scope: the manifest pins name the
  dependencies and their feature sets, and no guard
  enumerates the code a registry macro generates.
  Gate once on the lane box (delicate-goat-60139,
  patch gzip sha256 verified identical local and box
  before applying, formatted file sha256-identical
  back, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 767
  gpui-app tests passed in both configurations
  (1 ignored capture with the feature, 2 ignored doc
  tests in both). The forty-three round ten forms in
  the guard regression probes name the calls-only
  key through the central lookup and are captured or
  fail closed in the new guard, and the same forms
  planted in `info_dock.rs` on the box fail the new
  literal guard, with a `concat!`, `stringify!`,
  fully literal `format!` and byte array key planted
  in the core error text failing the workspace guard
  naming that key, where the same forms passed both
  guards in the critic's execution; every planted
  file restored sha256-identical. No capture run: no
  paint changed. Still UNVERIFIED: the Indonesian
  paint in a real GPU window with a screen reader
  and IME, live QR pairing, Windows and macOS, the
  runtime values of the two pinned format
  templates, and a real member, patched or
  path-elsewhere crate compiling against this
  manifest, which the synthetic manifest probes
  stand in for.

- Batch 29 integration gate (the four lanes above merged over
  batch 28 `b4c069a`, message info and select messages then rich
  text then photo editor then i18n, each lane critic-passed before
  its merge). The merged seams needed fixes before the gate stood:
  the selection preview reads through `preview_in` so a selected
  message previews the same body the conversation paints; the
  `conversation_painted` guard and the caption blur close
  together, so a caption edit cannot outlive the surface that
  painted it; Escape leaves message selection before it reaches
  the layers under it; the reveal pick and the sticker scroll
  answer to the same painted surface; selection and message info
  fold outside the editor trap instead of being captured by it; a
  ring whose stop leaves the registry reparks instead of pointing
  at a dead stop; the capture set stands at 138 shots; and the
  attach refusal names `attach.wrong_kind` through the catalog.
  The catalog now counts 1443 central keys, 1679 in total, 197 of
  them GPUI-only, with 2322 statically named lookup keys checked
  against the table each lookup searches and the dotted inventory
  at 5768 key-shaped literals, its non-catalog allowance carrying
  the filename and domain sites the four lanes added by exact
  count per file. Gate once on the integrator box (noble-
  lionfish-62708, tree identical to the local clone, the i18n
  allowance patch sha256-verified identical local and box before
  applying): fmt `--all --check` clean, clippy `-p gpui-app --all-
  targets -D warnings` clean with and without `headless-shots`,
  850 gpui-app tests passed in the default configuration and 882
  with `headless-shots` (0 failed in both; 1 ignored capture with
  the feature, 2 ignored doc tests in both), the i18n tests 17
  passed on their own before the full gate, and the capture run
  writing 138 PNG (120 at batch 28), every report at
  `missing_tiles=0`. Still UNVERIFIED: everything the four lane
  entries above name, none of it re-proven by this gate, which
  proves the seams and the paint layout only; the paint in a real
  GPU window, live QR pairing, and Windows and macOS stand
  unproven, and the theoretical guard forms beyond the shipped
  code stand as accepted limits rather than integration blockers.

- Batch 30 Meta AI math lane (branch `feat/gpui-latex30` over batch
  29 `1c86b7c`, class A item A16). Meta AI text bodies carrying
  formulas now typeset instead of painting raw source: `latex`
  ports the egui module whole, delimiter segmentation for
  `$...$`, `$$...$$`, `\(...\)` and `\[...\]` with the currency
  guard, fenced code raw, list markers kept, WhatsApp inline
  styles through `rich_text`, each formula typeset by latex-rust
  (the same crate and version the egui app carries, already in
  the lockfile) and rasterized once into a cached image at three
  times the point size under the egui raster budget, words and
  inline formulas flowing on shared baselines and a display
  formula centered on its own row, scaled down whole past the
  bubble room. The gate is the egui gate: only a text body in a
  Meta AI chat (the model flag stamped on the row, never the
  chat name) with math outside fenced code reaches the path;
  captions and ordinary chats keep rich text untouched. A
  formula that cannot typeset, or one past the raster budget,
  falls back to its raw source in mono with dollar delimiters,
  and the stored body is never altered, so copy keeps the
  original delimiters; link taps and text selection are not
  registered on math bodies, the egui accepted cost on this
  path only. The capture set stands at 140 shots (138 at batch
  29), the new `latex-math` pair standing inline and display
  formulas, the currency guard and the raw fallback in demo
  Meta AI bubbles. Gate once on the lane box
  (arriving-stud-68052, patch sha256 verified identical local
  and box before applying, formatted patch sha256-identical
  back): fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 863 gpui-app tests passed in the default
  configuration and 895 with `headless-shots` (850 and 882 at
  batch 29, the thirteen new tests being the twelve `latex`
  tests and the conversation gate test; 0 failed in both, 1
  ignored capture with the feature, 2 ignored doc tests in
  both), and the capture run writing 140 PNG, every report at
  `missing_tiles=0`, the `latex-math` pair carrying image
  sprites in both schemes. Still UNVERIFIED: the paint in a
  real GPU window, live QR pairing with a real Meta AI answer,
  Windows and macOS, and a screen reader over the formula
  images, which carry no text alternative on this path.
- Batch 30 album, link preview and notice lane (branch
  `feat/gpui-albumlink30` over batch 29 `1c86b7c`, class A4 plus
  A9 of the batch 27 surface map). Consecutive photos and videos
  from one sender on one day collapse into the album grid card:
  166 by 124 tiles, a 2 pt gap, at most four tiles with the rest
  under a `+N` overlay, the first caption under the grid, the last
  item's time and ticks closing the card, reactions per message
  under it, and every shown tile opening its own message (a
  video tile toggles its pick while Select messages stands,
  the photo tile rule, and a GIF tile the shared player
  presents paints that frame over its poster with the play
  disc standing down, the single tile rule; only a shown
  album tile can own the player, so a GIF past the grid
  never starves a later visible GIF); a
  view-once, deleted or quoted item stands alone. A carried link
  preview rides the wire whole into the model (title, description,
  URL and the sender's embedded thumbnail, never fetched here),
  paints the embed card above the body in the egui grammar (site
  line, semibold title, description clamped to the egui two
  line budget, accent bar, or the big-left
  thumbnail column when bytes ride), and a tap opens the preview
  URL through the external allowlist; the media gallery names the
  preview's URL and title exactly. Official notices are their own
  message kind with the core notice set whole: encryption,
  business and Meta AI paint the centered tinted cards with the
  bold learn-more span as the tap target to the service help
  page, the one-time passcode notice keeps its incoming-bubble
  silhouette with the key glyph and italic text, a stored
  encryption notice stands the synthetic card down, stub notices
  never notify, and a notice breaks a sender run and is never
  selectable. The bubble tail is the native triangle fused to
  the run-first top corner in the egui `tail_points` geometry,
  and the bubble width cap is the egui stream law: 0.72 of the
  stream beside the row furniture, at most 620, a channel post
  taking its column to 760. The capture set stands at 140 shots
  with the album, link embed and notice fixture in both schemes.
  Gate once on the lane box (polite-bonefish-42812, created for
  this lane, patch gzip sha256 verified identical local and box
  before applying, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 856 gpui-app tests passed in the
  default configuration and 888 with `headless-shots` (0 failed
  in both; 1 ignored capture with the feature, 2 ignored doc
  tests in both), and the capture run writing 140 PNG (138 at
  batch 29), every report at `missing_tiles=0`. Still
  UNVERIFIED: the paint in a real GPU window against a native
  screenshot pair, live QR pairing with a real album, link
  preview and notice arriving over the wire, and Windows and
  macOS.
  The link embed stands on the fixed 360 pt card measure instead
  of the egui natural text width, stated in the module header.
- Batch 30 advanced lane (branch `feat/gpui-advanced30`
  over batch 29 `1c86b7c`, surface map A11 plus A19): the
  whatNext Advanced page offers every row the egui page
  offers, each persisted in the slot document under its
  egui key and applied at a real seam, with the renderer
  row staying the honest GPUI statement batch 28 landed
  (no glow or wgpu choice exists to offer). Render scale
  (75 to 150) scales the theme token ladders in
  `Theme::scaled`, and the composer entity receives the
  same factor beside its scheme, so its tokens and caret
  geometry move with the rest; the shell geometry pair
  (rail, chat list) and literal sizes outside the tokens
  do not move,
  because the pinned gpui-ce has no zoom factor, and that
  bound stands here instead of a resolution claim. The
  frame rate cap (unlimited, 30, 60, 120) throttles the
  shell render the egui way, holding the frame until the
  cap interval since the last frame start. Animations
  gates the GIF tile autoplay loop beside the autoplay
  choice (an explicit play still plays); GPUI paints no
  interface transitions yet, so no other surface moves
  with it today. Media quality (512, 1024, 2048) caps
  display photos at the media source seam, re-encoding
  over-cap bytes under the cap with a bounded cache so a
  repaint never re-decodes; GIFs keep their bytes whole.
  Debug logging and cache size keep their batch 28 seams.
  Values outside the offered sets settle nothing in the
  page state and clamp to the egui defaults on load, and
  a refused settings write reseeds the advanced rows
  with the rest of the paint. Theme System resolves the
  desktop scheme for real: the XDG appearance portal on
  Linux with the GTK settings file behind it, the
  per-user personalize value on Windows, and the global
  interface style on macOS, probed at launch, on the
  System pick and on settings events behind a ten second
  cache, with the document's standing scheme behind a
  desktop that states no preference. Language System
  keeps the POSIX variables first and reads the platform
  statement behind them (the Windows per-user locale
  name, the macOS global locale, `/etc/locale.conf`).
  A19: the corner radius slider drags for real (press and
  drag report the track fraction through the painted
  bounds, the voice scrubber rule), stamps its slider
  node under an id with the localized label and range,
  and keeps the step buttons and presets; menu and
  context-menu containers stamp `Role::Menu` through
  `a11y::menu` with a localized label, the hand-built
  media item menu and the status menus included, and
  their rows stamp menu-item nodes. The advanced
  page joins the capture set in both schemes and both
  locales (142 shots). The unavailable-note catalog key
  retires with the note, and the two menu container
  labels join it (1444 central keys, 198 GPUI-only).
  Gate on the lane box (expert-bass-23309,
  diff sha256 identical local and box): fmt clean,
  clippy `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 855 tests passed
  default and 887 with the feature (baseline 850 and
  882 at batch 29, five new tests, 1 ignored capture,
  2 ignored doc tests), capture 142 shots with every
  report `missing_tiles=0`. Still UNVERIFIED: the advanced
  rows and the system scheme and locale probes in a real
  GPU window on a real desktop (the portal, registry and
  defaults reads are parser-tested, not run against a
  live desktop in this lane), live QR pairing, and
  Windows and macOS.
- Batch 30 i18n lane (branch `feat/gpui-i18n30` over batch 29
  `1c86b7c`, surface A18). The media picker sheets (attach menu,
  emoji, sticker and GIF picker, poll, event, location and camera
  sheets, gallery and viewer), the shell toasts, menus and dialog
  copy, the unavailable-action sentence with its action names, and
  the composer placeholder, formatting toolbar, mention list and
  send and record labels now resolve through the central catalog
  in English and Indonesian; the emoji names and skin tones carry
  catalog keys, and the composer view takes the shell locale the
  way it takes the scheme. The four pre-batch-22 label fallbacks
  (`business.tools`, `chat.you`, `connect.linked_devices`,
  `conversation.editing_message`) resolve in both locales, the
  second through `chat.you_suffix`. The catalog counts 1711
  central keys, 1947 in total, 465 of them GPUI-only, key-identical
  across locales with matching placeholders; the literal guard
  checks 2809 statically named lookup keys and the dotted
  inventory stands at 6793 key-shaped literals; the gallery
  delete-selection toast resolves `shell.messages_deleted`
  with its count in both locales. The Indonesian
  capture pass gains the composer emoji picker, attach menu,
  location picker, media gallery and media viewer, 148 shots in
  all. Gate once on the lane box (hip-drake-10799, tree
  sha256-identical to the local clone before the run): fmt `--all --check` clean after a formatting-only pass,
  clippy `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 850 gpui-app tests passed in the
  default configuration and 882 with `headless-shots` (0 failed
  in both, the batch 29 counts; 1 ignored capture with the
  feature, 2 ignored doc tests in both), and the capture run
  writing 148 PNG (138 at batch 29), every report at
  `missing_tiles=0`.
  Still UNVERIFIED: the Indonesian paint in a real GPU window
  with a screen reader and IME, live QR pairing, and Windows
  and macOS.
- Batch 30 proof lane (A20 screenshot coverage, A21 secondary
  virtualization, over batch 29 `1c86b7c`). The capture set
  stands at 296 shots (206 at the first proof commit, 138 at
  batch 29): 95 module surfaces in light and dark, 43 of them
  again in Indonesian in both schemes where a catalog table
  backs the surface, plus the shell states. The surfaces past
  the first proof commit are the channel admin settings, the
  call link create, join and send dialogs, the drawer media
  links and docs, notifications, disappearing, encryption,
  chat lock and group management sub-pages, the business
  product, cart, orders, quick replies, labels, payments,
  profile and hours pages, every toast state, and the emoji,
  sticker, GIF, contacts, forward and camera pickers, over
  the status viewer and composer, channel view and info,
  community home and create, the call dialpad, starred,
  labels, blocked and archived, the profile, wallpaper and
  custom theme settings pages, the lock dial, the staged
  tray, the poll and event picker sheets, the video
  transport over a labelled fixture player, voice and rich
  kind bubbles, the drawer starred sub-page and the business
  catalog the first commit shot. Fixture-backed shots name
  their seed; no native-reference pair stands behind any
  shot yet, and the CPU raster still does not prove GPU
  compositing. The fixed height secondary lists (channels
  followed, calls history and favorites, new chat labels,
  label chats and blocked, search labels, blocked and
  archived) and the gallery grid chunks build only the
  visible window through `uniform_list` past forty rows, the
  chat list pattern with a shared scroll handle in
  `virtual.rs`. The mixed chrome bodies (status feed,
  communities home and overview, business list pages, media
  gallery document and link rows, the drawer group root
  member list) flatten their section chrome and rows into
  owned item thunks and build only the visible window
  through the variable height `list` past forty rows, the
  section chrome flattened into the window where it
  belongs to the body (communities home, business pages,
  gallery rows, drawer root) while My Status and the
  communities overview New community row stand pinned
  above the window; at or below forty rows the standing
  paint, chrome scrolling with the rows, stays exact on
  every list. The scroll states key on list identity: a
  different drawer chat, community home, gallery scope,
  tab or query, browsed business, or catalog and orders
  search resets to the top, changed content at the same
  length remeasures, and the status feed and the own
  business pages keep their scroll when reopened. The bench at 10,000 rows on the lane
  box (credible-aphid-31058, aarch64, release, headless):
  GPUI chat window query 3.6 ns, secondary 72 pt rows 3.6 ns,
  secondary 64 pt rows 3.1 ns, variable height bubbles
  80.9 ns, mixed chrome flatten 27.386 ms for 100 passes
  over 10,000 rows, visible window clone 3.403 ms for 10,000
  windows of 20 rows, search 29.194 ms for 100 queries over
  the GPUI chat rows, channel snapshot clone 282.001 ms for
  100 clones of 10,000 channel entries, fixture build
  0.508 ms, RSS 18,653,184 bytes. The egui side of the same
  fixture (`cargo run --release -p app --example bench_10k`,
  same box and conditions): fixture build 0.514 ms, search
  7.035 ms for 100 queries over plain name strings, snapshot
  clone 31.814 ms for 100 clones of 10,000 name strings,
  mixed chrome flatten 33.085 ms for the same 100 passes,
  and real headless egui frames over a
  `ScrollArea::show_rows` chat list at 72 pt rows scrolling
  through all 10,000 rows at 0.197 ms per frame over 100
  frames, 1,300 rows painted. The asymmetries stand named:
  the egui frame covers CPU layout and paint shapes only,
  no GPU tessellation or presentation; the GPUI side has no
  equivalent headless frame in the pinned stack, so its
  numbers are window query, flatten and clone derivations;
  the search and snapshot rows differ in entry shape between
  the shells, so only the fixture build and the mixed
  flatten compare like for like, and neither side claims a
  GPU frame time. Gate on the lane box, tree identical to
  the local clone with the transferred files sha256-verified
  identical before applying: fmt `--all` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 854 gpui-app tests passed in
  the default configuration and 886 with `headless-shots`
  (0 failed in both; 1 ignored capture with the feature, 2
  ignored doc tests in both), the added test locking the
  keyed scroll reset and remeasure. The capture run
  stands at the proof commit's 296 PNG, every report at
  `missing_tiles=0`: scroll keying changes no paint, so
  no shot was recaptured for it. The i18n pins
  move with the lane: 2350 statically named lookup keys
  checked and 5797 key-shaped literals. Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint and frame
  time, the mixed chrome lists at live scale on a real
  account, live QR pairing, Windows and macOS.
- Batch 30 ratchet lane (branch `chore/gpui-ratchet30` over
  batch 29 `1c86b7c`, surface-map item A22). The dead generic
  surfaces slicing is deleted: `surfaces::render` and
  `surfaces::navigation` had no caller and no surface routed
  `DeepRoute::GenericOnly`, so the module stands as the
  routing table only (1125 to 184 lines) and the shell's
  generic arm is gone; every surface still names its deep
  home in the pinned routing test, so no live door breaks.
  Module headers that claimed closed gaps are refreshed
  against the code: shell group creation, the status reply
  quoted send, the connect QR and passkey payload and the
  local-zone clock all stand wired, the a11y constructors and
  focus registry are shell-wired (reading `A11yPrefs` from
  settings is the part still owed), and the composer, calls,
  channels, communities and status wiring notes now say the
  shell holds and feeds their state. The verdict table at the
  top replaces the stale unchecked boxes with the batch 29
  state per surface, none of it claimed 1:1. The crate-wide
  `allow(dead_code)` is retired: the 22 warnings it hid are
  deleted, cfg-gated to their platform or test, or narrowed
  to the one module that needs it (`shots` while
  `headless-shots` is off) and the two guard record fields in
  `i18n`. The giant-function lints deny at the workspace
  thresholds (1596 lines, cognitive complexity 278); measured
  on the lane box, every function stands under them except
  `live::apply_wire_event` at 2650 lines and cognitive
  complexity 307, which carries the one named allowance until
  it splits by event family. The i18n pins move with the
  deleted lookups: 2283 statically named lookup keys checked
  (2322 at batch 29) and the dotted inventory at 5729 (5768),
  the 39 deleted generic-surfaces lookups in both. Gate once on the lane box (closing-sponge-53472, patch
  applied to a fresh clone at the base, tree identical to
  the local clone): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 850 gpui-app tests passed in
  the default configuration and 882 with `headless-shots`
  (0 failed in both; 1 ignored capture with the feature,
  2 ignored doc tests in both), the same counts as batch
  29. The first gate pass caught the two shot probes as
  dead outside tests; they stand `cfg(test)` now.
  No capture run: no paint changed, the deleted slicing
  painted nothing a door could reach. Still UNVERIFIED: GPU
  window paint, live QR pairing, Windows and macOS.
- Batch 30 integration (all six lanes merged into `gpui` one
  by one, no cherry-picking: latex, album and link, advanced,
  i18n, proof, ratchet). The seams the merges left stand
  settled in one fix commit: the composer carries the render
  scale and the locale side by side, the gallery row and cell
  paints take the locale the i18n lane threaded through them,
  the proof picker shots name their locale, the caption and
  notice bodies pass no math room, `rich_text::parse_inline`
  stands compiled for the latex flow instead of test only,
  and the Windows and macOS scheme parsers stand cfg-gated
  to their platforms and tests under the retired crate-wide
  dead code allowance. Counts recounted on the merged tree,
  not carried from the lanes: 314 shots (98 module surfaces
  in both schemes, 49 of them again in Indonesian), the
  central catalog at 1712 keys and 1948 in total, 466 of
  them GPUI-only, 2813 statically named lookup keys checked
  and the dotted inventory at 6805. Gate once on the
  integration box (inspired-airedale-52956, fresh clone at
  batch 29 plus the integration patch, tree diff sha256
  identical to the local clone, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`, so
  the dead code and giant-function ratchets hold on the
  merged tree with the one named `live::apply_wire_event`
  allowance, 878 gpui-app tests passed in the default
  configuration and 910 with `headless-shots` (0 failed in
  both; 1 ignored capture with the feature, 2 ignored doc
  tests in both), and the capture run writing 314 PNG,
  every report at `missing_tiles=0`. Still UNVERIFIED:
  everything the six lane entries above name, none of it
  re-proven by this gate, which proves the seams and the
  paint layout only; native-reference pixel pairs, the
  paint in a real GPU window, live QR pairing, and Windows
  and macOS stand unproven.
- Batch 31 settings lane (branch `feat/gpui-settings31`
  over batch 30 `910e962`): the persisted settings rows
  stand audited against their seams. The advanced page
  rows batch 30 landed each drive a real seam (render
  scale, frame cap, animations, debug logging, media
  cap, cache scale), and the cache scale pick now
  settles only inside its offered set (50, 100, 200,
  400) like the other advanced choices, instead of
  clamping a value the page cannot show. The one
  persisted switch whose seam was missing is Keep
  chats archived: it painted and persisted, and the
  demo model applied it, but the live message upsert
  never did. With the switch off, a new incoming
  message now unarchives its chat back to the main
  list through the live upsert, the WhatsApp rule the
  egui upsert applies, and the unarchive reaches the
  shell as a chat upsert; own messages never unarchive
  through this seam, and the default keeps the chat
  archived. Gate once on the lane box
  (trusted-bobcat-57467, fresh clone at the base plus
  the lane patch, diff sha256 identical local and box,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 879 gpui-app tests
  passed in the default configuration and 911 with
  `headless-shots` (0 failed in both; 1 ignored capture
  with the feature, 2 ignored doc tests in both). No
  capture run: no paint changed, the switch already
  painted. Still UNVERIFIED: the unarchive against a
  live linked account, native-reference pixel pairs,
  GPU window paint, live QR pairing, and Windows and
  macOS.
- Batch 31 picker audit lane (branch `feat/gpui-picker31`
  over batch 30 `910e962`): the attach menu, emoji, sticker
  and GIF picker, staged tray, camera, location, contact,
  forward, poll and event sheets in `media.rs` paint no
  source-locale literal; every label, hint, empty state and
  validation line resolves through the central catalog in
  English and Indonesian, and the shell threads its locale
  into every sheet. The audit found two source-locale
  leftovers in the proof shots, not the shell: the
  standalone emoji, sticker and GIF picker shots painted
  the default locale, and the camera picker shot named its
  unavailable error as an English literal. Both now take
  the shot locale, the camera error through
  `attach.camera_capture_failed`. A new test pins the
  picker label vocabulary (attach rows, picker tabs and
  search hints, emoji categories, skin tones, staged kinds)
  resolving in both locales with no raw-key fallback, 29 of
  34 labels translated and the rest the shared cognates
  (Audio, Emoji, Video, GIF), plus the staged send label
  in Indonesian. What stays unlocalized by design, stated
  plainly: caller data the sheets paint verbatim (emoji,
  sticker and GIF names, pack names, place names and
  addresses, contact and chat names, file names and size
  labels) and caller-supplied error text on the camera and
  location sheets, which no catalog key can translate
  after the fact. The i18n pins recount with the one new
  lookup: the central catalog stays 1712 keys, 1948 in
  total, 466 of them GPUI-only, statically named lookup
  keys 2814 and the dotted inventory 6806. Gate once on
  the lane box (awake-chipmunk-65102, fresh clone at the
  base plus the lane patch, patch sha256 identical local
  and box, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 879 gpui-app tests
  passed in the default configuration and 911 with
  `headless-shots` (0 failed in both; 1 ignored capture
  with the feature, 2 ignored doc tests in both), and the
  capture run writing 314 PNG, every report at
  `missing_tiles=0`, the Indonesian picker and camera
  shots now painting their catalog words. Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, the live picker wire on a real
  account, live QR pairing, and Windows and macOS.
- Batch 31 channels lane (branch `feat/gpui-channels31`
  over batch 30 `910e962`): the directory fetch and the
  channel report flow audited against the backend, core
  and store contracts as they stand, and the gap proven
  in code rather than carried as a note. The contract
  channel commands are the followed list, follow and
  unfollow, create, history, watch, react, poll create
  and vote, post edit and revoke, info, mute, info edit,
  picture, ownership, demote and follower mute; no
  directory or discovery command and no channel report
  command stands among them, and core and store carry
  neither. The live session reaches the protocol library
  only through `list_subscribed`, per-channel metadata
  (`fetch_newsletter` by key) and the typed newsletter
  writes; no discovery operation is called anywhere in
  the tree, and `LiveChannel` carries no category a
  directory could group by. `ReportSpam` is the only
  report command and it names one message (protocol id,
  sender, timestamp, the message-menu flow) with no
  reason and no details, so filing the channel report
  page through it would misreport. The contract this
  surface needs, recorded for whoever builds it: a
  directory fetch command answered by entries with
  categories and a next-page cursor plus a typed failure,
  over a protocol discovery operation the library does
  not yet expose to this tree; and a channel report
  command carrying the channel JID, the picked reason,
  the optional details and the also-block choice,
  answered by a reported or failed event, over a
  protocol newsletter report operation. Until those
  stand, both pages paint honest unavailable states and
  no fake data: the report page already did, and the
  directory now does too. It previously borrowed the
  followed list load state, so an empty directory under
  Ready read as a fetch that answered with nothing, and
  its retry refreshed the followed list. The channels
  load state now carries an explicit `Unavailable`
  variant, distinct from an answered-empty Ready and a
  refused Failed, the directory body classification is
  one pure function the render and its test share
  (unavailable wins over any rows, loading and failed
  replace the body only while nothing stands, an
  answered fetch is the empty state), the unavailable
  body is the notice and a Close pill with no search
  pill over nothing and no retry, and a stray retry or
  load-more answers with the unavailable toast. New
  wording `channels.find_unavailable` in both locales,
  UNVERIFIED against a native frame like the rest of the
  directory and report wording. Gate on the lane box
  (folk-channels31, rare-spider-93813, fresh clone at the
  base, patch sha256 identical local and box, paused
  after): fmt check clean, clippy `--all-targets
  -D warnings` clean in the default and headless-shots
  configurations, tests 879 passed default and 911
  passed with headless-shots, capture 314 shots at
  `missing_tiles=0`. The new key moves the i18n pins
  with it: 1949 keys in total, 467 of them GPUI-only,
  2816 statically named lookup keys and the dotted
  inventory at 6814.
  Still UNVERIFIED: the directory and report pages
  against a native frame, GPU-window paint, live QR
  pairing, and Windows and macOS.
- Batch 31 business lane (`feat/gpui-business31`): payments
  and order placement audited against the backend contract
  and left unwired, because there is nothing to wire. The
  command inventory in `crates/backend/src/contract` carries
  no payments command at all and exactly one order command,
  the read `FetchOrderDetails`; payment message kinds only
  label an unsupported bubble in the translator. The surfaces
  now state that up front instead of after a tap: payments
  paints loading rows or the notice card alone while it
  stands loading or unavailable, with no method or history
  sections over lists nobody fetched and no disabled add row,
  and the Business tools payments row carries the reason as
  its subtitle. The cart states the placement reason where
  the sent-as-message promise stood and its Place order pill
  rests disabled; an inquiry order detail states the update
  reason instead of Accept and Decline controls. The
  payments and cart shots paint the same unavailable states
  the shell stands in, fixture payment rows deleted. The
  contract this needs before either can wire: a payments
  fetch answering availability with real method and history
  lists plus its failure, add-method and record-detail
  commands with their answers; an order placement command
  naming the business chat, the cart lines by product id and
  quantity, and the note, answering the placed order id and
  message or the failure, idempotent per send id; and an
  order status command naming the chat and order id (the
  per-order token stays in the backend) with the accepted
  flag, answering the settled status or the failure. The
  two shell reason lookups move the i18n pins to 2815
  statically named keys and 6807 dotted sites. Gate on the
  lane box (adapting-satyr-96093, fresh clone at the batch
  30 base plus the lane patch, patch sha256 verified
  identical local and box, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`,
  880 gpui-app tests passed in the default configuration
  and 912 with `headless-shots` (0 failed in both; 1
  ignored capture with the feature), and the capture run
  writing 314 PNG, every report at `missing_tiles=0`, the
  business cart and payments shots among them painting the
  unavailable states. Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint, live QR pairing, Windows and
  macOS, and every payments or order action above until the
  contract commands exist.
- Batch 31 scroll lane (branch `feat/gpui-scroll31` over batch
  30 `910e962`, the three bounds the batch 30 proof critique
  accepted). The mixed chrome bodies below the forty row
  line no longer scroll on a static element id: the drawer,
  communities, media gallery and business pages paint into
  a keyed standing handle (`StandingScroll` in
  `virtual.rs`), recorded at any count so a list that
  virtualized still breaks the key, and another drawer
  chat or sub-page, community home, gallery scope, tab or
  query, or business page opens at the top below the line
  exactly as past it, while the standing list keeps its
  position. The label chats lists in new chat and search
  key their scroll per label (search on the label and its
  query), recorded while loading or empty so the first
  painted rows never inherit the last label's offset. The
  catalog and cart scroll identities key on the browsed
  business's chat, threaded through `BusinessProps` from
  the shell, never the display name two businesses can
  share; the own business stands as no chat. Four tests
  lock the standing reset, both label keys, and the
  chat-not-name catalog and cart identity. Gate on the
  lane box (tough-mackerel-35651, rust large aarch64,
  clone at the base plus the lane patch gzip and base64
  transferred with sha256 identical local and box, system
  link libraries installed on the box, paused after):
  fmt `--all` and `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 882 gpui-app tests passed in
  the default configuration and 914 with `headless-shots`
  (0 failed in both; 1 ignored capture with the feature,
  2 ignored doc tests in both), four more than batch 30
  in each. No capture run: scroll keying changes no
  paint, so the 314 shots stand. Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint and
  frame time, the scroll reset live in a real window,
  live QR pairing, Windows and macOS.
- Batch 31 search lane (branch `feat/gpui-search31` over
  batch 30 `910e962`). The archive reads stand whole
  behind the `archive` feature: global search, jump to
  date with no query (the store's new half-open
  `messages_between` day window, deleted and view-once
  rows never standing) and the starred rows (the store's
  starred messages merged with fresher cached stars,
  archive-only stars unstar through their filed wire
  target and hide at once) bind through one
  `store_archive` attach. A failed archive read paints
  the failed state with its reason on the global,
  starred and new-chat starred pages and names itself
  in the in-chat counter, never no results; without an
  archive the search and starred pages label the
  session-only scope in both locales. In-chat search
  unions the archive matches with the loaded
  conversation, and a hit in a chat the roster no
  longer lists still stands named by the hit. The
  nested icon controls in search and new chat (unstar,
  label edit and delete, remove from label) stop their
  tap so the row under them never also opens, and the
  blocked rows name their detail and the unblock verb
  in their accessible label, four new `common.unblock`
  sites moving the i18n pins to 2817 checked and 6809
  dotted. Gate once on the lane box
  (prepared-marmoset-28731, patch sha256 identical
  local and box, tree reset to the base before the
  patch applied): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean in the
  default, `headless-shots` and `archive`
  configurations and for the store crate, the gpui-app
  tests in the default, `headless-shots` and `archive`
  configurations, the store tests, and the headless
  capture counted from its report. Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing against a real archive,
  Windows and macOS.
- Batch 31 integration (all six lanes merged into `gpui`
  one by one, no cherry-picking: settings, picker,
  channels, business, scroll, search). The integration
  gate caught one seam the lane gates could not: the
  scroll lane identity test built `BusinessProps`
  without the order placement and update fields the
  business lane added, so the merged tree failed
  E0063 in the test build; the test now supplies both
  fields and an independent review passed the fix.
  Gate once on the integration box
  (loving-cougar-90033, fresh clone at batch 30 plus
  the integration patch, patch sha256 identical local
  and box, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 890 gpui-app
  tests passed in the default configuration and 922
  with `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both), and the capture run writing 314 PNG, every
  report at `missing_tiles=0`. Still UNVERIFIED:
  everything the six lane entries above name, none of
  it re-proven by this gate, which proves the seams
  and the paint layout only; native-reference pixel
  pairs, the paint in a real GPU window, live QR
  pairing, and Windows and macOS stand unproven.
- Batch 32 calls lane (branch `feat/gpui-calls32` over
  batch 31 `755be10`). The nested icon controls in calls
  stop their tap, the rule the batch 31 search lane set
  for its rows: the shared icon button (favorite and
  picker call discs, history info and call-back discs)
  and both clear discs (search pill, link field) call
  `stop_propagation` before their action, so a tap on
  the history info disc opens call info without also
  placing the row's call-back, a favorite video disc
  calls without also opening the chat, and a clear disc
  clears without refocusing its field. One headless
  test drives the four pressable parents at panel width
  through `TestApp` clicks and asserts each nested tap
  fires its control alone; with the stops removed on
  the gate box it fails with the doubled actions
  (`OpenHistoryDetail` plus the call-back `StartCall`,
  `StartCall` plus `OpenChat`, each `ClearSearch` plus
  its `FocusField`). Gate once on the lane box
  (legible-boa-76400, rust large aarch64, fresh apt
  deps plus libdbus-1-dev, clone of the remote `gpui`
  head `910e962` plus the lane patch gzip and base64
  transferred with sha256 identical local and box, the
  patch taken from that remote head because the batch
  31 base is not on the remote yet, so the gated tree
  is the lane head itself; paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 890 gpui-app tests passed in the
  default configuration and 923 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: tap routing changes no paint, so the standing
  shots stand. Still UNVERIFIED: native-reference
  pixel pairs, GPU window paint and frame time, the
  nested taps live in a real window, every live call
  wire, Windows and macOS.
- Batch 32 communities lane (branch
  `feat/gpui-communities32` over batch 31 `755be10`).
  The community home filed the announcement group as
  item 1 of the Groups you're in set, then restarted
  the joined groups at item 1 of a smaller set, so a
  screen reader announced two first items and a set
  size that excluded the announcement row standing in
  it. The joined run now continues the announcement
  row's numbering and shares its set size; the
  archived run behind See archive and the joinable
  section keep their own sets. One test locks the
  positions across all three runs. Gate on the lane
  box (quality-racer-39407, rust large aarch64, clone
  of `gpui` over https checked out at the base plus
  the lane patch, sha256
  85e343797e91acc293753bb643ec5235757e7fabe9dcc09ccf9676359446f03c
  identical local and box, system link libraries
  plus libdbus-1-dev installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 891 gpui-app tests
  passed in the default configuration and 923 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). No capture run: accessible numbering changes
  no paint. Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, the live
  community wire path against a real linked account,
  screen reader announcement in a real window,
  Windows and macOS.
- Batch 32 composer lane (branch `feat/gpui-composer32`
  over batch 31 `755be10`). Multiline, mentions,
  formatting and the recording gesture audited against
  the egui composer contract and the message parser.
  One gap fixed: formatting markers now hug the
  selection's non-whitespace core. A double-click word
  selection brings its trailing space, and the old
  toggle wrapped the whole selection, leaving the
  closing marker beside whitespace, which the parser
  refuses to format, so the sent message carried a
  literal marker and no styling. Edge whitespace
  (newline included) now stays outside the markers,
  selecting the wrapped word with its edge spaces
  unwraps instead of wrapping a second pair, a
  whitespace-only selection stands unchanged with no
  undo step, and the toolbar active check shares the
  same core range so it never disagrees with the
  toggle. Gate on the lane box (key-cougar-38384, rust
  large aarch64, clone of gpui at `910e962` plus the
  patch carrying the tree to this lane, patch sha256
  verified identical local and box, system link
  libraries installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 891 gpui-app tests passed in the
  default configuration and 923 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). Still
  UNVERIFIED: IME composition and candidate placement
  on a real device, the mic press, slide lock and
  slide cancel on a real microphone, native-reference
  pixel pairs, GPU window paint and frame time, live
  QR pairing, Windows and macOS.
- Batch 32 status lane (branch `feat/gpui-status32` over
  batch 31 `755be10`): the portrait Add status card was a
  dead tap. It toggled the shared create-menu state, but
  only the panel render painted that menu, and portrait
  Updates paints the card section over the channels panel
  with no panel header, so the tap flipped state nothing
  showed (and the open menu could surface later on the
  panel). The egui card opens the shared create menu
  anchored to itself. The menu construction is now one
  helper both doors paint: the panel header plus as
  before, and the portrait section over its cards at the
  left edge while the state stands open. Picks settle as
  they did: Photos and videos closes the menu and hands
  the file pick to the caller, Text closes it and opens
  the composer, a second card tap dismisses. One new
  test pins those transitions from the card's toggle.
  No new wording: both rows already resolve in English
  and Indonesian. Gate once on the lane box
  (folk-status32, first-catfish-63187, rust large, fresh
  https clone of the remote `gpui` head `910e962` plus
  the lane patch, patch sha256 identical local and box,
  paused after; `status.rs` is byte-identical between
  `910e962` and the lane base, the PARITY hunk excluded
  on the box, docs only): fmt `--all` and `--all --check`
  clean with no reformatting, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 879 gpui-app tests passed in the
  default configuration and 911 with `headless-shots`
  (0 failed in both; 1 ignored capture with the feature,
  2 ignored doc tests in both), the new portrait test
  among them in both. No capture run: the proof set has
  no portrait status shot and the panel menu paint is
  unchanged. Still UNVERIFIED: the portrait menu paint
  in a real window (position and overlap over the cards
  and the channels section below), native-reference
  pixel pairs, GPU window paint and frame time, live QR
  pairing, and Windows and macOS.
- Batch 32 info dock lane (branch `feat/gpui-infodock32`
  over batch 31 `755be10`). The contact, group, channel
  and community dock and its drill-in sub-pages stand
  audited against the native anatomy and the repo
  contracts; the drawer push column and the in-dock
  drill (back arrow to the root, never a popup) stand
  as coded. The one gap proven in code: gallery
  membership in `MediaTab::includes` had drifted from
  both the bubble and the core contract the egui dock
  paints from (`conversation_counts` and the
  `gallery_*` collectors). Links stood only for a
  text message whose body contains the substring
  http, so an attached link preview with no URL in
  the body, a caption URL on a photo and an uppercase
  scheme, all of which core counts, missed the Links
  tab and its count, while the bare word http, which
  neither core nor the bubble linkifies, stood as a
  link; and a deleted message still counted and
  painted on every tab, where core excludes it
  everywhere. A `www.` or bare-domain link missed the
  tab too, but core misses those as well: its
  `first_url` admits only an explicit http(s) scheme,
  in any case, in the body, an image or video
  caption, or carousel body and card text. Membership
  now overlaps that contract without matching it,
  through the one predicate the counts and the
  gallery items share: deleted stands on no tab,
  media is the image and video kinds and docs the
  document kind with a view-once photo keeping its
  placeholder tile (a wire sticker arrives as image,
  so it stands as media as in core; a wire carousel
  arrives as text, so it stands on no media tab
  where core counts and collects it as media), and a
  link is an attached preview or an http(s) href the
  rich text linkify finds in the painted text, the
  display body when one stands else the body, which
  carries a media caption. That link rule is
  deliberately wider than core, so `www.` and
  bare-domain links stand here and not in core,
  while the mailto and tel hrefs the bubble also
  linkifies are filtered out and view-once content
  surfaces no link. The gallery bytes do not read
  the predicate; they align by index with the slice
  it built. One new test locks the membership and
  the counts agreeing with the gallery slices. No
  new UI wording, so the i18n pins stand.
  Gate on the lane box (folk-infodock32,
  well-pug-85276, rust large aarch64, https clone of
  `gpui` plus the batch 31 base bundle, the lane patch
  sha256 identical local and box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 891 gpui-app tests passed in the
  default configuration and 923 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: no paint code changed, only which loaded
  messages the gallery counts and lists. A later
  wording-only correction rewrote this entry, the
  dock comments and the new test name to state the
  divergence from core plainly; no behaviour
  changed, and the box gate above was not rerun for
  wording alone. Still
  UNVERIFIED: native-reference pixel pairs for the
  dock and every sub-page, GPU window paint and frame
  time, the gallery membership against a live linked
  account, live QR pairing, Windows and macOS.
- Batch 32 connect lane (branch `feat/gpui-connect32` over
  batch 31 `755be10`). The bug center whole-set actions
  rest disabled while no issue is visible, the egui rule:
  report-all, copy-bundle and export-bundle answer no
  click over an empty visible set, paint in the faint
  voice, and carry the catalog
  `bug_center.nothing_to_report` reason as their
  accessibility description, so an empty bundle is never
  copied or exported behind a success toast. Clear-all
  rests only while the log itself stands empty, so a
  filter or query hiding every entry still leaves the
  real log clearable. The rule stands as the pure
  `bug_bundle_actions` count decision with one test over
  the empty, hidden and visible sets and the reason
  resolving in both locales, the catalog mapping pin
  moving to 125 rows and the i18n pins to 2824 checked
  and 6823 dotted. Gate on the lane box
  (folk-connect32, rust large aarch64, clone of the gpui
  branch at the base plus the lane patch with sha256
  identical local and box, system link libraries
  installed on the box, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`,
  the gpui-app tests in both configurations. Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, the disabled paint and blocked
  click live in a real window, live QR pairing, Windows
  and macOS.
- Batch 32 integration (all six lanes merged into `gpui`
  one by one, no cherry-picking: calls, communities,
  composer, status, info dock, connect). The independent
  review of the connect lane passed it and named one
  seam: clear-all carried the bundle disabled reason as
  its accessibility description, so a screen reader
  heard the bundle reason on the clear action; the
  clear action now carries no reason. Gate once on the
  integration box (loving-cougar-90033, clone reset to
  the remote `gpui` head `149f0aa` plus the integration
  patch, patch sha256
  e4f74040b806a837e1aa525dcf3fdaab8705d230bf2ed96e6c634009506e26f0
  identical local and box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 895 gpui-app tests passed in the
  default configuration and 928 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: the batch changed tap routing, accessible
  numbering, selection wrapping, one menu door, gallery
  membership and disabled states, and the lane entries
  above state their paint proof; the portrait status
  menu paint stands UNVERIFIED there. Still UNVERIFIED:
  everything the six lane entries above name, none of
  it re-proven by this gate, which proves the seams
  only; native-reference pixel pairs, GPU window paint
  and frame time, live QR pairing, Windows and macOS.
- Batch 33 bug bundle lane (branch
  `feat/gpui-bugbundle33` over batch 32 integration
  `cbb90e0`, bug center, report issue and bundle actions
  audited against the egui popup and the platform log).
  The bundle now carries the visible entries alone, the
  egui contract: report-all, copy-bundle and
  export-bundle bundle what the standing filter and query
  show, never the entries they hide, copy and export
  answer nothing over an empty visible set behind the
  disabled actions, the bundle header counts the visible
  set, an index naming no entry is skipped, and
  clear-all alone still empties the whole log. Before,
  the bundle packed the whole log, so a Fixed filter
  showing one issue of ten still copied, exported and
  reported all ten under a title counting the one. The
  painted list and the bundle actions read the one
  visible set from the log matching, so the set that
  paints is the set that bundles. Further real gaps
  closed in the same audit: the summary line paints the
  catalog wording and hides over an empty log, whose
  empty state carries the Report a bug action with no
  search, filter or bundle controls; the no-matches
  state names its caption and offers Show all, which
  clears query and filter; entry meta reads the relative
  day and clock instead of raw unix seconds, the message
  paints scrubbed, the severity chip cycles severity,
  rows offer Copy markdown, and the expanded detail
  names the fingerprint with the mark seen, reported,
  fixed or reopen and severity actions; search matches
  every word against message, kind, state and severity;
  closing by header, Escape, backdrop or rail toggle
  settles New entries to Seen; a reported crash
  dismissal no longer leaves the expansion on the next
  entry; the header wears the bug glyph on the accent
  disc and the search clear names itself. The platform
  log still records no origin, area or cause, so the
  egui subsystem group headers and developer origin
  chain have no data to paint and stand as the accepted
  limit, never invented. Three new tests lock the
  visible bundle under filter, query and both composing
  to empty, the close settling and severity cycle, and
  the word, state and severity search with the
  single-issue markdown. Gate on the lane boxes (rust
  large aarch64, https clone of `gpui` at `cbb90e0` plus
  the lane patch, patch sha256 identical local and box,
  system link libraries installed on the box, paused
  after): fmt `--all --check` clean, clippy `-p
  gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 898 gpui-app tests passed
  in the default configuration (895 before, 3 new; the
  visible-bundle step also measured 929 with
  `headless-shots`, 1 ignored capture). Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, the visible bundle, backdrop
  release and empty state live in a real window, live
  QR pairing, Windows and macOS.
- Batch 33 chat list lane (branch `feat/gpui-chatlist33`
  over batch 32 `cbb90e0`). The chat list header,
  search pill, filter chips, archived entry, rows, row
  menu, kebab, selection bar and new chat door were
  audited against the egui contracts and the native
  anatomy. Two gaps stood proven in code. First, a
  typing contact never showed on the row: the live
  typing event folded into the subtitle as the English
  literal `typing...`, no upsert carried it to the
  shell model, and the row painted the last message
  preview (or a standing draft) through it, where the
  egui row state replaces the snippet with the accent
  typing line ahead of the draft and drops the ticks.
  Typing now stands as its own fact on the chat, the
  subtitle keeps the presence line under it, the row
  and the conversation header paint the localized
  catalog line, typing and presence events upsert to
  the shell, and a typing mark past the egui
  six-second freshness window lifts locally so a lost
  stop event cannot type forever. The wire event names
  no participant, so a group row paints the plain
  typing line, never a guessed name. Second, the
  Archived entry counted every archived chat while the
  Archived destination excludes locked chats, so an
  archived chat in the locked folder inflated the
  entry count and could stand the entry over an empty
  destination; both archived counts now read the
  destination filter itself, the egui roster-count
  rule. New tests lock the typing precedence over
  draft and preview, the presence surviving under the
  typing mark, and the archived count matching the
  destination as a chat joins and leaves the locked
  folder; the i18n pins move to 2826 checked and 6826
  dotted for the typing key sites. Gate on the lane
  box (folk-chatlist33, fine-tahr-10105, rust large
  aarch64, https clone of `gpui` reset to the batch 32
  base, the lane patch sha256
  8499c40767e215791646839fed220753b63e273196828d9d58bcc4453eb63ba3
  identical local and box, system link libraries
  installed on the box, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 897 gpui-app tests passed in the
  default configuration and 930 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: the typing line reuses the snippet text paint
  in the accent ink. Still UNVERIFIED:
  native-reference pixel pairs for the list, the
  typing line and its expiry against a live linked
  account, GPU window paint and frame time, live QR
- Batch 33 labels lane (branch `feat/gpui-labels33` over
  batch 32 `cbb90e0`). Labels, starred, blocked and
  in-chat search audited against the egui contracts and
  the native anatomy; the destinations stand as coded.
  The one gap proven in code: in-chat stepping wrapped
  at both ends and both steppers answered whenever a
  match stood, where the egui strip clamps and rests
  the arrow at its end disabled. On the newest match,
  next jumped to the oldest instead of resting, and on
  the oldest, previous jumped to the newest. Stepping
  now clamps through the one step decision, each
  stepper answers only while a step would move, and
  the bar paints the resting arrow disabled, the egui
  rule. The renamed test locks both ends, the counter
  and the directional stepper answers. No new UI
  wording, so the i18n pins stand. Gate on the lane
  box (folk-labels33, sincere-sheepdog-89680, rust
  large aarch64, https clone of `gpui` reset to
  `cbb90e0` plus the lane patch, patch sha256
  dc8816709aee81e8b0c986a7ab76aa89e74a82add595d6c5ce7e4d10bd1ab3d5
  identical local and box, system link libraries plus
  libdbus-1-dev installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 895 gpui-app tests passed in the
  default configuration and 928 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: the bar paint change is which stepper rests
  disabled, proven by the state test, not a new
  surface. Still UNVERIFIED: native-reference pixel
  pairs for labels, starred, blocked and the in-chat
  bar, GPU window paint and frame time, the disabled
  stepper paint live in a real window, live QR
  pairing, Windows and macOS.
- Batch 33 labels lane (branch `feat/gpui-labels33` over
  `cbb90e0`). Chat rows now wear their label tags: up to
  two, in label-name order, leading the snippet line as
  20 pt tinted pills with the identity dot and the
  contrast-stepped ink core's `label_tag_color` rule
  gives, standing down while Select chats stands, and
  named in the row's accessible description. A label
  filters the chat list the egui way: the business
  labels row narrows the list over the All base instead
  of opening the search label page, the active label
  rides as the selected chip in the filter row and
  pressing it (or picking a built-in chip) clears back
  to All, the Archived entry stands down while it
  narrows, an empty result names the label with the
  view-all link, and deleting the filtering label
  clears the filter. The label editor follows the
  native rules it missed: a new label opens on palette
  index 5, the name caps at 100 characters in both
  editors, and the duplicate-name refusal folds Unicode
  case and resolves through the catalog in both locales
  instead of painting English in the Indonesian editor
  (the backend name rule folds the same way). Business
  label rows and swatches carry distinct accessible
  names. The i18n pins move to 2829 checked lookups and
  6834 dotted literal sites. Gate on the lane box
  (folk-labels33b, close-ladybug-02728, rust large
  aarch64, clone of the gpui branch at the base plus
  the lane patch, patch sha256
  c924bc1e9716c501c27e555fc1d7f93b9c4e0546031b962c4a51030cc86587d2
  identical local and box, system link libraries
  installed on the box, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`,
  896 gpui-app tests passed in the default
  configuration and 929 with `headless-shots` (0 failed
  in both; 1 ignored capture with the feature, 2
  ignored doc tests in both). Still UNVERIFIED:
  message label associations, tags and the message
  label picker (the port carries no message
  associations yet), the filter-row labels dropdown
  and the custom-list versus predefined-label split
  (the port label carries no predefined or list kind),
  the business surface's remaining English strings,
  native-reference pixel pairs for the tag pills and
  label chip, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 33 conversation lane (branch `feat/gpui-conv33`
  over batch 32 `cbb90e0`). The conversation surface
  (text, media, voice, poll, event and system bubbles,
  album, link preview) was audited against the egui
  contracts and the native anatomy. The one gap proven
  in code: a reply quoting a photo or video painted
  the quote card as text alone, where the egui quote
  block and the native card paint the quoted media as
  a thumbnail square as tall as the card at its right
  edge, a video poster under the play disc. The quote
  snapshot now carries the loaded original as
  `QuoteMedia` with the bytes the original itself
  holds, and the card paints the square cover-cropped,
  the tile ground standing while no pixels have landed
  so the geometry never depends on the fetch. A text
  quote, a deleted or view-once original and an
  original outside the loaded window carry no square,
  so sealed or stale pixels never ride the card; the
  excerpt alone paints until the archive row lands.
  One new test locks which originals carry the
  thumbnail. No new UI wording, so the i18n pins
  stand. Gate on the lane box (folk-conv33,
  devoted-earwig-77185, rust large aarch64, https
  clone of `gpui` reset to `cbb90e0` plus the lane
  patch with sha256
  1c90c3ac37f2e56de67c5c878ab54a0f71a8f2a9bb9e0aaadf992b5d15cd6827
  identical local and box, system link libraries and
  cmake installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 896 gpui-app tests passed in the
  default configuration and 929 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: the thumbnail paint stands on the same image
  path the media tiles already paint through. Still
  UNVERIFIED: native-reference pixel pairs for the
  quote card and its thumbnail square, GPU window
  paint and frame time, the thumbnail against a live
  linked account, live QR pairing, Windows and macOS.
- Batch 33 conversation lane, forwarded line (branch
  `feat/gpui-conv33` over batch 32 `cbb90e0`, beside
  the quote thumbnail entry above). The bubble kinds,
  reply and quote, reactions, ticks, timestamp, date
  divider, scroll anchor, selection mode, message
  menu, search in chat and the composer interplay
  were audited against the egui stream and the core
  contracts. The gap proven in code: the wire carries
  `forwarded` and `forwarding_score` on every live
  message and the egui bubble head paints the
  forwarded line from them, but the GPUI model dropped
  both fields at the adapter boundary, so no bubble
  ever stated that it arrived as a forward. The model
  now carries the pair whole, the live upsert, the
  archive search hit and the starred archive row file
  them, and the bubble head paints the line above the
  sender name and the quote: the forward glyph in the
  faintest tone, doubled and overlapping for the
  many-times variant at the backend threshold of
  five, then the catalog label in 12 pt oblique in
  the secondary tone, the egui head line whole. The
  demo forward joins the chain the same way, marked
  forwarded with one more hop when the original was
  itself a forward. Two new tests lock the label at
  and below the threshold with the demo chain, and
  the wire metadata landing on the message; the i18n
  pins move to 2826 checked and 6825 dotted for the
  two label lookups. The egui 30 minute time chip
  between distant messages was not ported: the native
  stream carries date dividers alone. Gate on the
  lane box (folk-conv33-fwd, caring-chigger-61988,
  rust large aarch64, https clone of `gpui` at
  `cbb90e0` plus the lane patch, the quote thumbnail
  change included, patch sha256
  25d5b2a2b1f210394d5a009484142364698873d72b79a96102a36380350e2be7
  identical local and box, system link libraries and
  cmake installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 898 gpui-app tests passed in the
  default configuration and 931 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: the line paints through the icon and text
  paths the bubble head already paints through. Still
  UNVERIFIED: native-reference pixel pairs for the
  forwarded line, GPU window paint and frame time,
  the line against a live linked account, live QR
  pairing, Windows and macOS, and the unread divider
  the egui stream paints above the first unread
  message, which this surface still does not carry.
- Batch 33 media lane (branch `feat/gpui-media33` over
  batch 32 `cbb90e0`). The dock gallery paints newest
  first in the native Media, Docs, Links tab order and
  a tap resolves by identity against the painted slice:
  a media tile opens its own message in the viewer, a
  link row opens its URL, a document row downloads, so
  another tab's rows or a deleted message cannot shift
  the tap onto a neighbour. The full gallery reads the
  same membership the dock counts read: deleted
  messages stand on no tab, a captioned photo or
  document stands on Links beside its own tab and
  counts on both (opening the link from Links and the
  viewer or download from its own tab, Copy link
  offered), view-once surfaces no link and selection
  forwarding keeps the item menu gating for view-once
  and channel scopes, which now reach the gallery and
  viewer props. Document rows name the file from its
  own field with the catalog fallback and paint no
  invented zero size; dock link and document rows name
  the preview or host and the file, localized. Two new
  tests lock tap identity and captioned-media
  membership; the i18n pins move to 2826 checked and
  6825 dotted for the two document fallback lookups.
  Gate on the lane box (folk-media33,
  exotic-sheepdog-88343, rust large aarch64, clone of
  the gpui branch at the base plus the lane patch,
  patch sha256
  be0d7260d68839598d66944ca85e5ec75ddce1d3616c42b5d7d1a126ef91faa0
  identical local and box, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without `headless-shots`,
  897 gpui-app tests passed in the default
  configuration and 930 with `headless-shots` (0 failed
  in both; 1 ignored capture with the feature, 2
  ignored doc tests in both). The test runs preceded a
  formatting-only correction to two test literals;
  fmt and both clippy configurations reran clean on
  the final patch. Still UNVERIFIED:
  native-reference pixel pairs for the gallery, viewer
  and dock media page, GPU window paint and frame
  time, gallery membership and download or save
  against a live linked account, live QR pairing,
- Batch 33 shell lane (branch `feat/gpui-shell33` over
  batch 32 `cbb90e0`). The single-pane conversation page
  no longer paints an invented 48 pt side back rail with
  a text chevron: the way back is the egui header
  anatomy, a 32 pt ChevronLeft icon button before the
  avatar in the conversation header, painted only in
  the single-pane modes (portrait included) and never
  beside the two-pane list, so the conversation keeps
  the full page width and the pane-width math no longer
  subtracts the rail. The chevron registers as the
  `shell-back` focus stop ahead of the conversation
  stop, paints its ring, and leaves with the
  conversation stops on every exit. Enter and Space now
  dispatch the standing nav stop (rail, bottom bar and
  profile avatar) and the header chevron, the same
  actions their clicks fire, only with no deferred
  layer over them and no field edit standing; the rail
  ring was dead before. Rail stops and the profile
  avatar answer hover with the plain label tooltip at
  the shared delay through the primitives tooltip view.
  The i18n pins move to 2826 checked and 6825 dotted
  for the two `common.back` sites. Rail order and
  filled or outline icons, drawer push wrap, portrait
  9:16 bottom bar, Escape peel, shortcut painted-surface
  guards and the centered toast audited against egui
  with no further gap found. Gate on the lane box
  (folk-shell33, rust large aarch64, clone of the gpui
  branch at the base plus the lane patch with sha256
  3fcb69aaa38a700c1f205d670f2b8cf133ab21ba463d7e360bc7cde2deb589a1
  identical local and box before this entry, system
  link libraries installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 897 gpui-app tests passed in the
  default configuration and 930 with `headless-shots`
  (0 failed in both). Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint and
  frame time, the header chevron, tooltip and keyboard
  dispatch live in a real window, live QR pairing,
  Windows and macOS.
- Batch 33 integration (all six lanes merged into `gpui`
  one by one, no cherry-picking: bug bundle, chat list,
  labels, conversation, media, shell; the labels branch
  also carried the in-chat search stepping clamp, merged
  once with it). The seam review named one real defect:
  the chat row spoken description had no order between
  the typing line and the label tags, so it now follows
  the painted snippet precedence, typing first, then the
  draft, then the tags ahead of the preview. The header
  back chevron paints and answers only in the single-pane
  modes, and the dock gallery tap resolves by identity
  into the chat-scoped viewer, both seams clean. The i18n
  pins settle at 2847 checked and 6862 dotted, the sum of
  the lane deltas over the batch 32 pins. Gate once on
  the integration box (folk-integration33,
  immense-finch-06515, rust large aarch64, clone reset to
  the remote `gpui` head `cbb90e0` plus the integration
  patch, patch sha256
  d992d7d444cad01a88fc544e8afe17cce09059c4b32d67303026094656f7adf6
  identical local and box, system link libraries and
  cmake installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 908 gpui-app tests passed in the
  default configuration and 941 with `headless-shots`
  (0 failed in both; 1 ignored capture with the feature,
  2 ignored doc tests in both). The capture run painted
  314 shots, every report line at `missing_tiles=0`.
  Still UNVERIFIED: everything the six lane entries above
  name, none of it re-proven by this gate, which proves
  the seams only; native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing, Windows
  and macOS.
- Batch 34 bug bundle lane (branch
  `feat/gpui-bugbundle34` over batch 33 integration
  `6604cbb`, bug center, report issue and crash audited
  again against the egui popup, the egui main and the
  core crash module; the origin, area and cause limit
  from batch 33 stands). The crash lifecycle was dead
  end to end: this binary installed no panic hook, so a
  panic wrote no report; the pending report from a
  previous run was never loaded, so the center listed
  worker crashes alone; and dismissing or reporting a
  crash entry recorded nothing on disk, so it would
  have returned on the next start. The egui main's
  panic hook now stands in this binary (contained
  capture, redacted report under the shared data dir's
  crashes folder, no raw payload on stderr), the live
  shell loads the unseen report once at construction
  (demo paints fixtures and reads no real log), the
  report rides its entry so Copy carries the full
  report text, Report opens the crash's own prefilled
  issue and the bundle fences the full text, and
  dismissing or reporting the entry records the
  dismissal on disk through the core marker. Clear-all
  still records no dismissal, so a cleared pending
  crash returns on the next start, the egui rule.
  Further real gaps closed in the same audit: Copy
  details on a plain entry copied the message alone
  where the report body also names version, OS and
  count, so Copy and Report now share the one report
  text; dismissing an entry above the expanded detail
  left the expansion naming the next entry (or
  collapsed it outright from the row's own dismiss),
  so the expansion now follows its entry through the
  shift; and the severity chip painted its raw warning
  and danger tones on their tints, illegible in the
  light scheme at caption size, where the egui chip
  steps the ink to the AA floor and stands critical
  solid on its on-color. Two new tests lock the
  expansion shift with the crash dismissal naming its
  report, and the light severity ink stepping; the
  bundle test now also fences the full crash text and
  the dedupe test the dismissal timestamp. Gate on the
  lane box (folk-bugbundle34, pure-moth-49660, rust
  large aarch64, https clone of `gpui` reset to
  `6604cbb` plus the lane patch, patch sha256
  f36817da986f726871c8e762012b4a4142af6142f2ac8051a55997546a5f0997
  identical local and box, system link libraries and
  cmake installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 910 gpui-app tests passed in the
  default configuration (908 before, 2 new) and 943
  with `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests). No capture run: the chip paint
  change is ink and fill values proven by the color
  test, not a new surface. Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint and
  frame time, a real panic writing its report and the
  next start listing and settling it live, live QR
  pairing, Windows and macOS.
- Batch 34 chat list lane (branch `feat/gpui-chatlist34`
  over batch 33 `6604cbb`). Folder filter chips, select
  mode bulk actions, hover chevron, draft preview,
  locked and starred doors and the new chat door were
  audited against the egui contracts with no further
  gap found. Three gaps stood proven in code. First,
  the mention badge never painted: the chat carried no
  mention count, the live adapter filed no mentioned-JID
  list, and the row painted the count pill alone where
  egui stacks the @ circle left of it. The count now
  stands on the chat capped at the unread tail, derives
  in the live adapter from the last unread incoming
  rows whose filed mention list names the account (the
  egui tail rule, refreshed on roster upsert, read
  change, own-profile landing and sync completion, and
  never guessed before the own addresses stand), and
  paints on the chat list, search, label and archived
  rows and the community group rows, whose shell mapping
  hardcoded zero before. The row label names the mention
  state through the new catalog key. Second, the
  Archived entry stood over Select chats, where the egui
  entry rule hides the navigation row while the mode
  stands. Third, a locked chat's unread leaked onto the
  rail badge in both the model and the live adapter,
  where the egui roster total excludes the folder. New
  tests lock the tail derivation across read changes,
  the circle riding the unread tail, the entry leaving
  under selection, and the locked badge exclusion; the
  i18n pins move to 2848 checked and 6865 dotted for the
  row mention key. Gate on the lane box
  (folk-chatlist34, allowing-iguana-71763, rust large
  aarch64, https clone of `gpui` reset to the batch 33
  base, the lane patch sha256
  4b70148c83588c62f673311ee42bfe25b19bffb5dc2aea137dc2c7e01d29aa1d
  identical local and box before this entry, system
  link libraries installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 910 gpui-app tests passed in the
  default configuration and 943 with `headless-shots`
  (0 failed in both; 1 ignored capture with the feature,
  2 ignored doc tests in both). No capture run: the
  circle reuses the badge paint at the pill height.
  Still UNVERIFIED: native-reference pixel pairs for
  the list and the mention circle, the badge derivation
  against a live linked account, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 34 labels lane (branch `feat/gpui-labels34` over
  batch 33 `6604cbb`). The three recorded label bounds
  close where the data already stands. Message label
  associations ride the port whole: the wire
  `MessageLabelChanged` files them in the live adapter,
  `SetMessageLabel` toggles optimistically with
  `LabelActionFailed` rollback, the demo applies at
  once, and the bubble paints the tag strip under its
  content (album cards union their items' tags), named
  in the bubble's accessible description. Per-message
  labeling still has no UI door, the egui settlement:
  the picker target stays unwired rather than inventing
  a menu row the native set does not carry. The port
  label now carries the wire classification
  (`predefined_id`, `list_type`) sync filed and edits
  never drop, so the filter row gains its chevron and
  the custom-lists dropdown: custom lists only by the
  egui `is_custom_list` rule, tagged-chat count hints,
  a hairline, and the new-list door opening the label
  editor (the created label files unclassified and
  lands in the dropdown; the egui lists intro and
  people-picker page is not ported). Business labels
  resolve in the shell locale: `BusinessProps` carries
  it, and the tools row, labels list, label rows and
  the editor (titles, counts, color names, save and
  delete, the validation refusal) paint through the
  catalog, three new keys in both tables. The i18n
  pins move to 2870 checked lookups, 6891 dotted
  literal sites, 1715 central keys and 470 GPUI-only.
  Gate on the lane box (folk-labels34,
  wondrous-treefrog-81662, rust large aarch64, https
  clone reset to `6604cbb` plus the lane patch, patch
  sha256
  d9e1f32c66b17a8d2d99999f82fad6a0d47145aee1460e381e00e2500db84913
  identical local and box before this entry, system link
  libraries and cmake installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 909 gpui-app tests
  passed in the default configuration and 942 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). Still UNVERIFIED: the store-backed initial
  label load (chat and message associations fill from
  sync replay only, the standing bound), the egui
  lists intro and create page behind the new-list
  door, the business surface's remaining English
  strings outside the labels pages, native-reference
  pixel pairs for the bubble strip and the dropdown,
  GPU window paint and frame time, live QR pairing,
  Windows and macOS.
- Batch 34 conversation lane (branch `feat/gpui-conv34`
  over batch 33 `6604cbb`). The unread divider the egui
  stream paints above the first unread message, named
  still missing in the batch 33 forwarded-line entry,
  now stands: the shell snapshots the unread count and
  its anchor when a chat opens, before opening marks it
  read (the initially open demo chat at construction,
  the egui rule), bound to that chat so a stale snapshot
  paints nothing elsewhere. The anchor walks back over
  incoming messages alone, own messages and official
  notices never consume the count, and the row lands
  above the anchor under any day chip or notice it
  opened with, breaking the sender run there; an anchor
  inside an album run stands the divider above the
  whole grid card instead of dropping it. The paint is
  the egui row whole: a 28 pt hairline across the
  stream with the system pill centred on it, the
  catalog unread label in the accent ink, reusing the
  badge label pair so no new wording stands and the
  i18n pins hold. The rest of the conversation surface
  (bubble kinds, album, quote, reactions, ticks, date
  chip, selection, message menu, in-chat search,
  composer interplay, pinned banner) was audited
  against the egui stream with no further real gap
  found; the egui 30 minute time chip stays unported,
  the native stream carries date dividers alone. Two
  new tests lock the anchor arithmetic with the row
  placement, run break and album case, and the shell
  snapshot surviving the badge clear and a rebuild
  while a read chat opens with none. Gate on the lane
  box (folk-conv34, settled-newt-14960, rust large
  aarch64, https clone at `6604cbb` plus the lane patch
  with sha256
  4577a3530da40b0a6390f4bf72aea03fc6aa77ba4f90321c02b1e2fe2c4d2c9e
  identical local and box before this entry, system
  link libraries and cmake installed on the box,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 909 gpui-app tests
  passed in the default configuration and 943 with
  `headless-shots` (0 failed in both; 1 ignored capture
  with the feature, 2 ignored doc tests in both). No
  capture run: the row paints through the system chip
  and hairline paths the stream already paints
  through. Still UNVERIFIED: native-reference pixel
  pairs for the divider, GPU window paint and frame
  time, the divider against a live linked account
  whose history window lands after the open snapshot,
  live QR pairing, Windows and macOS.
- Batch 34 media lane (branch `feat/gpui-media34` over
  batch 33 `6604cbb`). The viewer header now carries the
  egui top bar whole: star, download and forward share
  its gating (a view-once item carries none of them, a
  channel no star or forward, the star label flips with
  the item), and the overflow sheet stands under the
  header with message info on my own media outside a
  channel and delete for me under the item menu's
  delete rule, no button at all when no row applies.
  Stepping, jumping or hiding the chrome dismisses the
  sheet, and a pick revalidates against the standing
  item and its chat before the viewer closes onto the
  receipt panel over that conversation or the delete
  path, the egui order. A media save in flight now
  dispatches once: the gallery menu, viewer header and
  message menu share one funnel whose mark arms only
  after dispatch and retires on that download's own
  saved or failed event, the failure naming its message
  through the port instead of a bare action failure
  that also settled call and business state beside it.
  Caption, video transport and GIF badge, album grid
  and caption, and the starred tile disc audited
  against egui with no further gap found. One new test
  locks the overflow gating and sheet dismissal; the
  i18n pins move to 2851 checked and 6866 dotted for
  the overflow row and more-options sites. Gate on the
  lane box (folk-media34, poetic-crow-58553, rust large
  aarch64, clone of the gpui branch at the base plus
  the lane patch, patch sha256
  7a1385195a86769c87739b160d982c1bce5e3af91e0ffdb283fd38128f44cbec
  identical local and box before this entry, system
  link libraries installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 909 gpui-app tests passed in the
  default configuration and 942 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). Still
  UNVERIFIED: native-reference pixel pairs for the
  viewer header and overflow sheet, GPU window paint
  and frame time, the info and delete paths and save
  dedupe against a live linked account, status save
  dedupe (its settlement names no status), live QR
  pairing, Windows and macOS.
- Batch 34 shell lane (branch `feat/gpui-shell34` over
  batch 33 `6604cbb`). Escape on a drilled drawer
  sub-page now steps back to the drawer root first and
  only the root's Escape closes the drawer, the egui
  dock peel through the header back arrow's own path;
  it closed the whole drawer from any sub-page before.
  The toast card takes the egui notice anatomy: the
  message reads in the primary ink in every voice, an
  error marked by its danger info glyph alone, and a
  busy or error card carries its close button beside
  the single action while an info card carries none
  and dismisses itself; a busy card never expires, so
  the missing close left it standing until replaced.
  The toast action and close are registered focus
  stops after the drawer, ring painted, landing ends
  any field edit, and Enter and Space dispatch them
  only with no deferred layer over the card and no
  field edit standing; behind the gate the card
  registers nothing and answers nothing. Window resize
  breakpoints (804 single-pane, 1.75 portrait gate,
  550 drawer overlay threshold, list panel share and
  floors), search and settings drill Escape, the nav,
  header, panel, drawer, selection, settings, staged,
  connect, account and crash focus dispatch, the
  500 ms tooltip delay and the one-at-a-time toast
  queue with its 5 s, 10 s and never-expire TTLs
  audited against egui with no further gap found. The
  i18n pins move to 2849 checked and 6864 dotted for
  the two `common.close` sites. Gate on the lane box
  (folk-shell34, golden-vervet-32316, rust large
  aarch64, clone of the gpui branch at the base plus
  the lane patch with sha256
  0693322397e124cca55eedbe6851af306cba5995520fdaefae4d58f02b15658e
  identical local and box before this entry, system
  link libraries installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 908 gpui-app tests passed in the
  default configuration and 942 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, the drawer peel, toast close
  and keyboard dispatch live in a real window, the
  tooltip grace window across neighbouring rail stops
  (GPUI's built-in delay is set, its grace behaviour
  is unproven), the busy toast spinner (the card
  carries the accent dot, no spinner primitive
  stands), live QR pairing, Windows and macOS.
- Batch 34 integration (all six lanes merged into
  `gpui` one by one, no cherry-picking: bug bundle,
  chat list, labels, conversation, media, shell; the
  lane entries above stand rebuilt in that merge
  order, because the union merges interleaved their
  shared gate lines). The seam review named one real
  defect: a media download failure queued as an info
  notice, so it raised the info toast with no close
  and dismissed itself, where the egui settle speaks
  the error notice and the shell lane's error card
  carries its close. Queued notices now carry their
  toast kind and the failure queues as the error
  notice, locked by the toast dispatch test. The
  other seams stand clean: the bubble tag strip and
  its album union stamp onto message rows alone, so
  the unread divider row above its anchor or album
  carries no tags and breaks the run as before; the
  mention circle rides the unread tail on label
  filtered rows through the same row data, and the
  lists dropdown pick narrows over the All base; the
  crash report loads once in the live shell, demo
  reads no real log, and dismissing or reporting it
  settles on disk beside the toast stops. The i18n
  pins settle at 2877 checked and 6900 dotted, 1716
  central keys and 471 GPUI-only, the sum of the lane
  deltas over the batch 33 pins. Gate once on the
  integration box (folk-integration34,
  set-gannet-75796, rust large aarch64, https clone
  reset to the remote `gpui` head `6604cbb` plus the
  integration patch, patch sha256
  9357878df8ce3ac203e88ae77c37d8c47e363b67333f0072b7bc6784b972e507
  identical local and box, system link libraries and
  cmake installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 915 gpui-app tests passed in the
  default configuration and 950 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). The capture
  run painted 314 shots, every report line at
  `missing_tiles=0`. Still UNVERIFIED: everything the
  six lane entries above name, none of it re-proven
  by this gate, which proves the seams only;
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 35 bug bundle lane (branch
  `feat/gpui-bugbundle35` over batch 34 integration
  `98d2ff8`, the two remainders the batch 34 seam
  review left, audited against the egui bug center;
  the origin, area and cause limit from batch 33
  stands). Error entries were never recorded:
  `BugLog::log_error` had no production caller, and
  the failures the shell spoke raised the info toast,
  which dismisses itself unseen and carries no close,
  where the egui banner pass records every Error
  notice into the center. The shell toast seam now
  records every error toast as its bug entry with
  the egui derived severity (send, sync and call
  failures high, a refused, rate-limited or storage
  failure medium, the rest low, over the egui area
  and cause check order), info and busy toasts record
  nothing, and the synchronous failure sites raise
  the error voice instead of info: every `Err` arm
  that toasted its error, the bulk first error, the
  staged send and failure summaries, the cart and
  camera save failures, and the queued chat clear,
  chat delete, video fetch and voice fetch failures
  with the picture write errors, mirroring the media
  download settle. Issue management state did not
  survive a restart either: state, severity and the
  fixed version lived in memory alone, where egui
  persists them by fingerprint in `bug-issues.json`.
  The log now loads and saves that shared store in
  the same JSON shape, atomically and owner-only,
  the fingerprint byte for byte the egui identity so
  both shells key the same issue; the live shell
  attaches the store before the crash load, demo and
  tests never touch the real file, a saved state
  stands over the derived defaults on the next
  sighting, an error seen again after its fix
  reopens and persists the reopen while a crash
  entry keeps its saved state, and marking seen on
  close, cycling severity and moving state each
  persist, the egui rules. One new test locks the
  persistence across restarts with the store shape,
  its permissions and the severity ranking; the
  toast dispatch test now also locks the error entry
  landing in the center while the info toast records
  nothing. The dotted pin moves to 6901 for the
  issue store temp extension site. Gate on the lane
  box (folk-bugbundle35, sought-yak-12411, rust
  large aarch64, https clone of the lane branch at
  `68319d3`, lane patch sha256
  b9b699c24ce3076d8ae02476ba764ae9b280f7d3c7b33ce2ff5ca684fd9ecac6
  over the base, system link libraries and cmake
  installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 916 gpui-app tests passed in the
  default configuration (915 before, 1 new) and 951
  with `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). No capture run: no new surface stands, the
  error card is the batch 34 anatomy. Still
  UNVERIFIED: an error toast landing in the center
  and issue state surviving a restart live in a real
  window over the real data dir, the backend failure
  notices that still queue as info outside the
  `Err` and failed-event sites (community, group and
  channel action messages, the profile and business
  save settles), native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing,
  Windows and macOS.
- Batch 35 labels lane (branch `feat/gpui-labels35`
  over batch 34 `98d2ff8`). The three bounds the batch
  34 labels entry left close where the data already
  stands. The store-backed initial label load lands:
  the live adapter seeds definitions and chat and
  message associations from the archive tables the
  egui shell writes, orphan associations prune from
  memory and archive only when the definitions read
  stands, sync adoption writes through (a definition
  report keeps the standing classification it omits,
  an association report files its row, a deletion
  tombstones the id so a late labeled report is
  refused whole), and optimistic own writes never
  touch the archive, the egui discipline. The egui
  lists intro and create page port behind the
  new-list door: with no custom list standing the
  intro dialog paints first (the egui raster asset,
  its three rows, Continue), then the create page
  with the name field and emoji door, the includes
  roster picker over direct and group chats with
  archived and locked rows out, picked rows with
  remove, and a create pill that stamps the new list
  `list_type` 5 at color 5 through the port and tags
  the picked chats, a refused save keeping the page
  open with its refusal in the shell locale. Business
  strings outside the labels pages resolve in the
  shell locale wherever the catalog already carries
  the key: page titles, tools and catalog states,
  product and cart rows, order status and totals,
  profile fields and validation refusals, hours
  weekdays and modes, save and retry words; wording
  with no catalog key keeps its English source, no
  key invented for this lane. The i18n pins move to
  2976 checked lookups and 7010 dotted literal sites,
  the central key count standing. Gate on the lane
  box (folk-labels35, still-boa-48022, rust large
  aarch64, https clone reset to `98d2ff8` plus the
  lane patch, patch sha256
  d8a1e02afd5956a344e1f69e07abf535f2320efdfc4f5e48ad567fa48ac3d887
  identical local and box before this entry, system
  link libraries and cmake installed on the box,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 917 gpui-app tests
  passed in the default configuration and 952 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both), and `cargo check -p gpui-app --features
  archive` clean over the store binding. Still
  UNVERIFIED: native-reference pixel pairs for the
  intro dialog and create page, GPU window paint and
  frame time, live QR pairing and a real sync replay
  against an archived label set, the quick-reply
  archive load and write-through (outside this lane),
  business wording with no catalog key still painting
  its English source, Windows and macOS.
- Batch 35 conversation lane (branch
  `feat/gpui-conv35` over batch 34 `98d2ff8`): the
  conversation audit continued over edit window and
  history, delete-for-everyone timing, poll voting,
  contact cards, live location and sticker
  favorites, egui and core as the reference. Two
  real gaps closed. A shared contact card no longer
  flattens to a text bubble carrying only the name:
  the model gains the `Contact` kind and its
  standing (name and phone, the core kind whole),
  the live upsert and both send echoes (demo and
  wire) file it, and the bubble paints the egui
  card whole, avatar, name and number at the head
  over the Message and Add to contacts action rows
  divided by hairlines at the egui row height.
  Message (and the head) opens the picker and runs
  the same number lookup the new-chat flow uses, so
  checking, not-found and failure land visibly and
  a resolved number opens its chat; in demo a
  roster chat of that name opens directly and
  without one the picker stands on the not-found
  line, the egui landing whole. Add opens the
  new-contact form prefilled through the egui
  `split_international` port (longest dial code,
  shared-zone main country, locale fallback), so
  Save composes the card's number back instead of
  doubling the dial code. The card keeps no Copy or
  Edit row (it is not text), forwards with its
  standing, previews and quotes by name, searches
  under its own hit kind, and delete-for-everyone
  clears the standing with the body. An unsupported
  payload (a live location share above all, which
  the backend files as `Unsupported` in both
  shells) no longer paints as a participant text
  bubble quoting its label as the sender's words:
  the model gains the `Unsupported` kind, the row
  is the egui quiet centered system line carrying
  the not-supported notice with no sender header
  and no per-kind subtitle, it breaks sender runs
  like a notice, and the label stays in the body
  for preview and search. The audit's other four
  areas stand clean and unchanged: the edit window
  is the native fifteen minutes over own settled
  text with the edited mark beside the time (egui
  gates on settled alone and neither shell carries
  an edit history, only the edited flag); delete
  for everyone carries no age timer in either
  shell, mine or group admin only; poll voting
  stands whole from batch 28 with its pending
  settlement; sticker favorites stand as batch 27
  recorded them, local pack favorites in the
  picker and the synced filehash set adopted and
  persisted with no picker tile until the archive
  sticker seam lands. The i18n pins move to 2882 checked and
  6903 dotted for the new lookup sites. Gate once
  on the lane box (folk-conv35, intense-sponge-06030,
  rust large aarch64, https clone of the `gpui`
  branch reset to `98d2ff8` plus the lane patch,
  patch sha256
  61226f5495f71414dce8db46b641a1f0d37c99fb5345cea3edc92e9fcc86847c
  for the code patch, identical local and box
  after the box fmt pass and the i18n pin fix,
  system link libraries installed on the box,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 918 gpui-app tests
  passed in the default configuration and 953 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both; 3 net new tests). Still UNVERIFIED:
  the contact card and unsupported row painting in
  a real GPU window, the Message lookup and Add
  form against a real linked account (no QR scan
  in this lane), a live location share arriving
  from a real peer, native-reference pixel pairs,
  Windows and macOS.
- Batch 35 media lane (branch `feat/gpui-media35` over
  batch 34 `98d2ff8`). A status save now dedupes and
  settles by status: a save answered at the broadcast
  address routes to `StatusMediaSaved` /
  `StatusMediaDownloadFailed` named by status, the
  broadcast routing every other status answer takes,
  instead of minting a chat message id no mark could
  retire on, and the shell keeps the message
  downloads set's counterpart for statuses, armed
  only after dispatch and retired only on that
  status's own settlement. The camera dialog closes
  on a scrim click beside Cancel and Escape, the egui
  backdrop rule; its door, preview, take gating and
  staging audited against egui with no further gap.
  The document bubble is the egui card whole: the
  embedded preview banner over the file row, the
  honest size and page sub-line with the view-once
  state, and the received file's download chip
  through the one deduped save funnel, dim while its
  save stands in flight; the model carries the wire
  size and page count, and a sent document or audio
  echo states its file name and size with the caption
  as its body instead of the file name twice. A
  received voice note parks the same download chip
  where the speed pill stands during a session. The
  voice waveform resamples the whole wire waveform
  into the painted bars on the wire 0..=255 scale
  with the egui floor, where it painted the first
  bars alone on a 0..=100 reading that clamped most
  of a received note tall; a recorded echo's bytes
  now stand on the same wire scale. Playback speed
  audited against egui with no gap: the pill cycles
  1x, 1.5x, 2x per message, the shortcuts clamp, and
  a standing session takes the rate at once. One new
  test locks the document sub-line; the i18n pins
  move to 2884 checked and 6907 dotted for the card,
  chip and settlement sites. Gate on the lane box
  (folk-media35, accurate-mouse-16181, rust large
  aarch64, https clone of `gpui` reset to the batch
  34 base plus the lane patch, working tree identical
  local and box by per-file hash-object before this
  entry, system link libraries installed on the box,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 916 gpui-app tests
  passed in the default configuration and 951 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). Still UNVERIFIED: native-reference pixel
  pairs for the document card, chips and waveform,
  GPU window paint and frame time, the status save
  dedupe and document and voice chips against a live
  linked account, the camera scrim and dialog against
  a real device, live QR pairing, Windows and macOS.
- Batch 35 shell lane (branch `feat/gpui-shell35` over
  batch 34 `98d2ff8`), closing the shell lane's two
  named remainders. The busy toast carries the shared
  spinner now, not the accent dot: a canvas arc in the
  egui construction whole (16 pt in the 20 pt slot,
  radius size/2 - 1.5, three-quarter sweep, 2 pt
  stroke, 0.9 s turn), waking on the 50 ms repaint
  cadence while the card stands and animation is on,
  resting with animation off, the loop ending with
  the card it belongs to. The rail tooltip keeps the
  egui interaction contract across neighbouring stops
  instead of GPUI's built-in delay alone: the bubble
  waits for 500 ms of stillness (moving inside the
  stop restarts the clock), closes on leave, and a
  neighbour entered inside the 200 ms grace window
  shows its bubble at once; the bubble paints the
  shared tooltip surface deferred beside its stop.
  The rail order, markers, bottom bar, toast queue
  and TTLs, and the drawer peel audited against egui
  with no further gap found. One new test locks the
  spinner arc and clock; the tooltip test now locks
  the stillness restart and the grace handover. Gate
  on the lane box (folk-shell35,
  allowing-monitor-14258, rust large aarch64, https
  clone reset to the batch 34 head `98d2ff8` plus the
  lane patch with sha256
  29d519cf7b6c44d3b35cc7e77ea20391f86d4ad4281e2839d2f4d3e45d5d1c3e
  identical local and box before this entry, system
  link libraries installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 916 gpui-app tests passed in the
  default configuration and 951 with `headless-shots`
  (0 failed in both; 1 ignored capture with the
  feature, 2 ignored doc tests in both). Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, the spinner turn and tooltip
  grace live in a real window, live QR pairing,
  Windows and macOS.
- Batch 35 integration (the six lanes above plus the
  chat list lane, branch `feat/gpui-chatlist35` at
  `dcf60ca`, which carries no lane entry of its own:
  the mute duration dialog and archive undo doors
  stand whole, archive and unarchive toasts name
  their count through the new plural catalog rows,
  the unblock confirm reads through its title and
  body rows, and the header mute, pin, archive and
  report doors settle through the same row paths;
  its lane gate passed 951 tests with
  `headless-shots`). The lanes merged one by one in
  bug bundle, chat list, labels, conversation,
  media and shell order, the PARITY entries unioned
  in that order. The seam review named two real
  defects, both settled in the merge resolutions.
  The chat list row menu spoke every refusal as an
  info toast, so a genuine row failure lost the
  error voice and its bug center entry the bug
  bundle lane had just wired; only the pin limit
  keeps the info voice in the shell locale, the
  shortcut door's shape, and every other row
  failure raises the error toast again. The status
  save dispatch kept the info voice in the media
  lane's restructured settle, undoing the bug
  bundle lane's error voice for the same door; a
  refused dispatch now raises the error toast and
  records its entry, while an unavailable status
  still speaks as info. The other seams stand
  clean: the busy spinner anchors on the toast
  creation stamp beside the error recording, which
  info and busy toasts skip; the contact card and
  document card kinds stand apart in the row
  paint; the labels archive load and the bug issue
  store touch separate files; the lists create
  page and the mute dialog share no overlay state.
  One formatting fix stands apart: the business
  validation match takes the rustfmt shape the
  labels lane gate had not caught. The i18n pins
  settle at 2998 checked and 7041 dotted, 1720
  central keys and 475 GPUI-only, the sum of the
  lane deltas over the batch 34 pins. Gate once on the
  integration box (folk-integration35,
  darling-slug-98862, rust large aarch64, https
  clone reset to the remote `gpui` head `98d2ff8`
  plus the integration patch, patch sha256
  83006793742e56990a495e74ddcf0ba054dfe5e7c80e6765f42d911c5383de27
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after; the first run failed on the missing
  libdbus headers and the business formatting
  above, the rerun on the same box stands): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 923 gpui-app tests passed in
  the default configuration and 959 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). The capture run painted 314 shots, every
  report line at `missing_tiles=0`.
  Still UNVERIFIED: everything the lane entries
  above name, none of it re-proven by this gate,
  which proves the seams only; native-reference
  pixel pairs, GPU window paint and frame time,
  live QR pairing, Windows and macOS.
- Batch 36 bug bundle lane (branch
  `feat/gpui-bugbundle36` over batch 35 integration
  `a0425c0`, the remainder the batch 35 bug bundle
  entry left, audited against the egui notice
  sites). Backend failure settlements still queued
  as info outside the `Err` sites, so they dismissed
  themselves unseen and never landed in the bug
  center, where egui raises `Notice::error` for
  each. The community refusals (subgroup create,
  deactivate and exit, link and unlink, member
  remove and admin, invite fetch and reset, and
  the created community picture with no parent
  group), the group management refusals, and the
  channel picture, poll and post edit refusals now
  queue in the error voice; a settled join approval
  and a group success that carries its own words
  stay info, the egui rule, and the form failures
  that stand inline alone in egui (community,
  group and channel create, the invite preview,
  the channel info save, the profile editor) gain
  no toast. The business save settle spoke only
  inline where egui speaks the error notice beside
  the inline editor failure, and the business name
  refusal the same; both now queue the error
  notice too, and the profile failure outside its
  editor queues error instead of info. The same
  audit found the generic backend error, the call
  control failure, the pairing refusal and the
  account restriction notice still queued as info
  against their egui error sites; all four queue
  error now, while the logged out, report sent,
  missed call, saved to, group created and code
  expired notices stay info as egui keeps them.
  One new headless test locks the five settlement
  families queueing error and landing in the bug
  center while success words stay info and record
  nothing. Gate on the lane box (folk-bugbundle36,
  balanced-hawk-34898, rust large aarch64, https
  clone at the base plus the lane patch, patch
  sha256
  e6ce889c91c07b2e8440e6f9391023c81943f70de60c970f87d1eda875b02e3f
  identical local and box, system link libraries
  and cmake installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 923 gpui-app tests passed in
  the default configuration and 960 with
  `headless-shots` (959 before, 1 new; 0 failed in
  both, 1 ignored capture with the feature, 2
  ignored doc tests). No capture run: no new
  surface stands, the error card is the batch 34
  anatomy. Still UNVERIFIED: a backend failure
  settlement landing in the center live in a real
  window over a live session, native-reference
  pixel pairs, GPU window paint and frame time,
  live QR pairing, Windows and macOS.
- Batch 36 chat list lane (clear chat, delete chat,
  mark unread, remind, the chat lock door, audited
  against the egui shell and core): clear, delete and
  mark unread already stood whole (the row menu rows
  in native order, the keep-starred confirm, dispatch
  before apply with the busy notice retiring only on
  this shell's own report, the badge floored at one
  with rollback on failure), and no remind row stands
  in the measured native menu, the egui shell or the
  core command set, so none is invented; the row set
  is now pinned whole in the parity test. The real
  gap was the lock door: the folder unlock, once
  earned, stood for the whole session, and any door
  naming a locked chat (a notification click, a
  search hit, a stale row menu or selection pick)
  opened or acted on it around the gate. Opening a
  locked chat now routes through the folder gate
  whichever door named it, opening an ordinary chat
  or closing or backing out of the conversation
  re-locks the folder, the row menu and its picks
  (clear, delete, mark unread included) and the
  clear and delete confirms refuse a locked chat
  while the folder stands locked, and Select chats
  and every bulk plan exclude locked chats like
  channels. Gate once on the lane box
  (folk-chatlist36, sharing-ferret-12980, rust large
  aarch64, https clone reset to the batch 35 head
  `a0425c0` plus the lane patch with sha256
  5530e11ef090828885ff58193b50e567e2fd43a8733646a8c82524705af64023
  identical local and box before this entry, system
  link libraries installed on the box, paused
  after): fmt `--all --check` clean, clippy `-p
  gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 924 gpui-app tests passed
  in the default configuration and 960 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, the gate
  and re-lock live in a real window, live QR pairing,
  Windows and macOS.
- Batch 36 labels lane (branch `feat/gpui-labels36`
  over batch 35 `a0425c0`), closing the three bounds
  the batch 35 labels entry left. The quick-reply
  archive load and write-through land beside the
  label set's: the live adapter seeds the set from
  the archive table the egui shell writes (a reply
  sync already filed this session stands over the
  seed, a failed load seeds nothing rather than an
  emptied set), sync adoption writes through (an
  edit report files its row whole, a deletion report
  and the delete ack remove theirs), and optimistic
  own saves, their failure rollback and the delete
  dispatch never touch the archive, the egui
  discipline; the host attaches the store beside the
  label store on the same archive. Business wording
  with no catalog key resolves in the shell locale
  now: every painted business string (page titles,
  tools rows, catalog and editor, cart, orders,
  profile states, hours, away and greeting, quick
  replies, payments, validation refusals) goes
  through the catalog, egui keys where they carry
  the line and 96 new GPUI-only keys for the pages
  egui never sliced, English the standing paint and
  Indonesian authored in the catalogs' style; the
  quick-reply and item drafts answer validation
  keys the paint and the shell resolve, counted
  lines go through the plural rows, and the order
  detail summary counts in the shell locale. The
  shell lists flow gains its test harness: the
  intro door, the picker roster and the submit core
  stand as pure helpers the shell runs, locked by
  one test over the demo backend (intro until a
  custom list exists, archived and locked rows out
  of the roster, create stamps and tags the picks,
  a blank name no-ops, a taken name refuses in the
  shell locale). Two new tests; the i18n pins move
  to 3105 checked and 7352 dotted, 1816 central
  keys and 571 GPUI-only. Gate on the lane box
  (folk-labels36, ready-cod-52129, rust large
  aarch64, https clone reset to `a0425c0` plus the
  lane patch, patch sha256
  a06a22cb4921ce17541f14bfbfb2ca5129746d5e34f7cce555272d3b578a1243
  identical local and box by per-file hash-object
  before this entry,
  system link libraries, cmake and libdbus
  installed on the box, paused after): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 925 gpui-app tests passed in
  the default configuration and 961 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both), and `cargo check -p gpui-app --features
  archive` clean over the store binding. Still
  UNVERIFIED: native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing and
  a real sync replay against an archived quick
  reply set, the Indonesian business wording in a
  real window, Windows and macOS.
- Batch 36 conversation lane: the attach menu now
  disables Location, Contact and Event in a channel
  (the egui channel rule; media, documents, camera,
  audio and polls stay), wired through the menu
  paint, keyboard navigation, opening highlight and
  the pick guard, where the shell previously passed
  no disabled rows at all. Order messages paint as
  the egui order card (receipt disc, title, items,
  total and named status summary) instead of plain
  text: the model carries the order standing minus
  its token, the live upsert files it, and tapping
  the card asks the details fetch and opens the
  order details page. The event card audited whole
  against egui (when line, location, description,
  join link, tally, canceled state, RSVP row and
  guest stepper all stand with their actions), and
  payment messages stay the backend's parity-excluded
  typed placeholder, which the conversation paints
  as the unsupported system row, so neither needed a
  change. The i18n pins settle at 3000 checked and
  7043 dotted, the order card naming business.order
  at its title and button label. Gate on the lane
  box (folk-conv36, cunning-dolphin-33521, rust
  large aarch64, https clone reset to the batch 35
  head `a0425c0` plus the lane patch with sha256
  70e90a548c0a5d8bf9e164159fe7d62c952b3c2ff9f0f441ab3121ce3d5ee272
  identical local and box, system link libraries
  installed on the box, paused after): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, the full gpui-app test run
  passed 922 with the two i18n pin assertions
  failing on the new order card sites, and the
  targeted rerun after the pin update passed all
  19 i18n, channel attach and order tests. Still
  UNVERIFIED: native-reference pixel pairs, GPU
  window paint and frame time, the order card and
  channel attach menu live in a real window, live
  QR pairing, Windows and macOS.
- Batch 36 media lane (branch `feat/gpui-media36`
  over `a0425c0`): the audit against the egui editor,
  tray and view-once rows found the photo editor
  whole (crop with aspect presets and edge and corner
  drags, pen, text and sticker placement and drag,
  rotate with elements and crop turning, undo and
  redo, Delete, Ctrl+Z and Ctrl+Shift+Z) and the
  received view-once row sealed with no open action,
  fetch or bytes, the live rule. Two real gaps
  closed. The staged send carried a view-once flag
  verbatim, so a toggle armed on a lone photo rode
  an album that grew around it, and a flag on a GIF,
  document or audio file reached the wire; the settle
  seam now gates view-once to the single photo or
  video the toggle offers, the egui send rule, and
  the toggle dispatch answers only that same case.
  The staged album could not be reordered at all;
  Alt+Left and Alt+Right on a tile stop now move its
  staging id one place, the ring riding the tile,
  edges and non-tile stops answering nothing, so the
  send order and the caption's first file follow the
  arranged tray. Gate once on the media box
  (folk-media35, accurate-mouse-16181, rust large
  aarch64, https clone reset to `a0425c0` plus the
  lane patch, patch sha256
  0efaa12bd16291edcec3f69a1a5d2c066f1f49d7f2f50435069440c7495c6ddb
  identical local and box before this entry, paused
  after; an earlier run failed the i18n dotted
  literal guard on a new test file name and its
  allowance count, fixed in the patch above): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 926 gpui-app tests passed in the
  default configuration and 962 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing and a live view-once send, Windows and
  macOS.
- Batch 36 shell lane (branch `feat/gpui-shell36` over
  batch 35 `a0425c0`), auditing the settings drill and
  search, the account switcher, the lock screen and
  the update dialog against egui and core. Four real
  gaps closed. The lock gate hardcoded English while
  the egui gate reads the catalog, so an Indonesian
  shell met an English lock screen: title, prompt,
  error line, Unlock, the mode toggle, Cancel, the
  password field and its show and hide control, the
  foot note and the dial now speak the standing
  locale over catalog rows that already stood, the
  folder gate taking the egui prompt line in either
  mode. The account switcher hid Log out behind Exit
  demo while the egui menu paints both rows and its
  height counts both; the paint and the focus stops
  now stand independently. A settings root query of
  spaces alone hid the profile block while filtering
  nothing; the egui trim rule stands, so the block
  and every row show as with no query. The update
  dialog up-to-date body was a bare claim; it names
  the standing version under its line, the egui
  body whole. The drill parents, search filtering,
  switch decision, gate entry rules and update
  presentation audited with no further gap found.
  One new test locks the gate copy in both locales;
  the account focus test now locks both session rows
  together and the root search test locks the trim
  rule. The i18n pins move to 3013 checked and 7058
  dotted over the lock gate lookup sites. Gate on
  the lane box (folk-shell36, flexible-leopard-62704,
  rust large aarch64, https clone reset to the batch
  35 head `a0425c0` plus the lane patch with sha256
  67f76625bcd56d307895c65ad01f9d5a8854b6bb72327f0236d761abda9cbafd
  identical local and box before this entry, system
  link libraries installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 924 gpui-app tests
  passed in the default configuration and 960 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, the lock
  gate and update dialog live in a real window, live
  QR pairing, Windows and macOS.
- Batch 36 integration (the six lanes above merged
  one by one in bug bundle, chat list, labels,
  conversation, media and shell order, the PARITY
  entries unioned in that order, no cherry-pick).
  The seam review found no real defect to settle.
  The labels lists roster already excludes locked
  chats, so the picker never paints a title the
  chat list lane folder gate now guards at every
  door. The bug bundle error voice stands as the
  only notice change in the batch; no other lane
  queues a failure as info beside it. The
  conversation order card names the standing
  `business.order` catalog row beside the labels
  lane business rows, one definition in each
  locale and no duplicate key. The media view-once
  gate and the conversation channel attach rows
  touch separate seams, and the shell app lock
  locale stands apart from the chat folder gate,
  the shots driver taking both the order kind and
  the lock gate locale. The i18n pins settle at
  3122 checked and 7371 dotted, 1816 central keys
  and 571 GPUI-only, the sum of the lane deltas
  over the batch 35 pins. Gate once on the
  integration box (folk-integration36,
  divine-gecko-31886, rust large aarch64, https
  clone reset to the remote `gpui` head `a0425c0`
  plus the integration patch, patch sha256
  0c806fd0b321e4f57b6649bc1e7bfd2ba71fd4dde70709c4f776f38a5ba1887a
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 931 gpui-app
  tests passed in the default configuration and
  968 with `headless-shots` (0 failed in both; 1
  ignored capture with the feature, 2 ignored doc
  tests in both). The capture run painted 314
  shots, every report line at `missing_tiles=0`.
  Still UNVERIFIED: everything the lane entries
  above name, none of it re-proven by this gate,
  which proves the seams only; native-reference
  pixel pairs, GPU window paint and frame time,
  live QR pairing, Windows and macOS.
- Batch 37 bug bundle lane (branch
  `feat/gpui-bugbundle37` over batch 36 integration
  `ed15310`, the bug center export format, issue URL
  parameters and severity filter audited against the
  egui popup; the origin and source detail limit from
  batch 33 stands, the derived area and cause now
  stand). The exported and copied bundle was a thinner
  dialect of the egui bundle: a version line of its
  own, a kind row and raw first and last unix rows in
  the table, the scrubbed message alone in the fence,
  sections in flat newest-first order, and a
  no-errors line over an empty set. It now carries
  the egui format whole: the header alone over an
  empty set, sections grouped by group key in
  first-appearance order with newest first inside a
  group, the fingerprint, group, origin, severity,
  state and occurrences table, and the auditable core
  report fenced under it with the derived area as its
  context, the dedupe count and sighting window, the
  version and the session summary the shell names
  from its mode and connection state. The area and
  likely cause derive from the message text under the
  egui classifiers and check order, the same
  derivation the severity ranking already used, so
  nothing is invented and the origin row names the
  group key as it does for a bare egui entry. The
  single-issue Report opened a hand-rolled URL, a
  Bug report title over a version, OS and count body;
  it now opens the core report issue URL, title and
  body parameters only with no template, the title
  truncated at the core cap and the body the same
  report text Copy carries, while a previous run's
  crash keeps its templated issue and a worker crash
  body is the auditable report over its summary
  instead of the thinner hand-rolled text. The search
  filter matched the kind word the egui haystack
  never carries and missed the derived area and cause
  words it does, so filtering by media or storage
  found nothing when the message named neither; the
  haystack now stands as the egui one, message, group
  key, area, cause, state and severity, composing
  with the state filter as before. One new test locks
  the grouped export format with its fenced report,
  the issue URL parameters with the title cap and the
  crash template, and the severity, area and cause
  filter words. No new UI wording, so the i18n pins
  stand. Gate on the lane box (folk-bugbundle37,
  honest-salmon-40851, rust large aarch64, https
  clone reset to the batch 36 head `ed15310` plus the
  lane patch with sha256
  e4651536cf17bd48c032bb1785a6d02fe577bc6e76d22c42bf2c0a4a0b690b0f
  identical local and box before this entry, system
  link libraries installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 932 gpui-app tests passed in the
  default configuration (931 before, 1 new) and 969
  with `headless-shots` (968 before; 0 failed in
  both, 1 ignored capture with the feature, 2 ignored
  doc tests in both). No capture run: no new surface
  stands, the bug card is the batch 34 anatomy. Still
  UNVERIFIED: the exported bundle file and the
  prefilled issue opening live in a real window and
  browser, the group headers and developer origin
  chain the log records no origin to paint,
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 37 chat list lane (branch
  `feat/gpui-chatlist37` over the batch 36 head
  `ed15310`): the audit against the egui chat list
  found the starred door standing in the kebab, the
  locked folder gated at every door since batch 36,
  and the broadcast list pages wired end to end, but
  the new-chat picker missing the egui New community
  door: its action rows stood New group, New
  contact, New broadcast where the egui picker stands
  New group, New contact, New community. The picker
  now paints the New community row in the egui slot
  ahead of the broadcast row, the keyboard order
  mirrors the paint, and the door routes the egui
  way, closing the picker and landing on the
  Communities surface with its create page standing.
  The i18n pins move to 3123 checked and 7372 dotted
  over the one new community.new lookup site. Gate
  on the lane box (folk-chatlist36,
  sharing-ferret-12980, rust large aarch64, https
  clone reset to the branch head, paused after):
  fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean,
  932 gpui-app tests passed in the default
  configuration (0 failed). Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint
  and frame time, the picker and create page live
  in a real window, live QR pairing, Windows and
  macOS, and the headless-shots configuration.
- Batch 37 labels lane (branch `feat/gpui-labels37`
  over batch 36 `ed15310`), auditing the catalog item
  editor, the cart checkout and the order detail
  actions against egui, where the catalog and order
  dialog stand and the editor, cart and orders list
  follow the native pages. The editor offered an
  enabled Save and Delete over no contract command
  and refused only at the tap, where the cart and
  the order detail already state their reason up
  front; it now paints the catalog edit unavailable
  line, rests Save disabled and stands no Delete
  until a caller answers available, over one shared
  business action availability. An item standing
  only in a collection seeded a blank add form, and
  a sale item seeded its sale price as the price a
  save would rewrite; the editor now resolves flat
  list first, then collections, and seeds the
  regular price. A typed price only had to be
  non-empty and a stated link unchecked; both now
  refuse what cannot read as one number or one
  plain address, over two new catalog rows in each
  locale. The cart subtotal summed the priced lines
  beside an unpriced one, dressing a partial sum as
  the checkout total; it now states no subtotal
  until every line is priced in one currency, and
  the quantity plus rests disabled at the cap
  instead of tapping into silence. Decline beside a
  disabled Accept while an order update saves could
  still fire; both now rest together. The i18n pins
  settle at 3125 checked and 7385 dotted, 1818
  central keys and 573 GPUI-only. Gate on the lane
  box (folk-labels36, ready-cod-52129, rust large
  aarch64, https clone reset to the pushed branch
  head, paused after): fmt `--all --check` clean
  after its two diffs landed, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 929 gpui-app tests passed with
  the three i18n pin assertions failing on the new
  keys and sites, the targeted rerun after the pin
  update passed all 38 business and i18n tests, and
  the full `headless-shots` run passed 969 (0
  failed, 1 ignored capture, 2 ignored doc tests). Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint
  and frame time, the editor, cart and order detail
  live in a real window, live QR pairing, a real
  catalog edit, order placement and order update
  against a contract command that does not stand
  yet, Windows and macOS.
- Batch 37 conversation lane (branch
  `feat/gpui-conv37` over batch 36 integration
  `ed15310`), auditing the composer emoji, GIF and
  sticker picker, the mention roster and voice
  recording against egui. The mention popup was
  cosmetic: its candidates were the names of whoever
  had sent in the loaded messages, with no address or
  number line, a pick inserted `@<display name>`, and
  the send carried no mentioned JIDs at all, so a
  silent member could never be mentioned and a picked
  one was never notified. The roster now reads the
  fetched group member list (asked for on chat open,
  fetch-once in the adapter, the egui reconcile rule;
  the drawer was the only door that asked before),
  the account's own row stands out, a named member
  carries the number line, a member nobody named
  paints by number or mask instead of an empty label,
  and a landed roster reaches the popup on the render
  cadence without resetting its highlight. Filtering
  ranks prefix over contains over number-only and
  caps at eight, the arrows wrap, Escape dismisses
  for the exact draft, and an armed edit offers
  nobody, all the egui chooser rules. A pick inserts
  the `@<user>` span and records the pick; the send
  carries the egui send set (a span edited into a
  longer number or removed attaches nothing) through
  the port to the wire `SendText` mentions, the live
  echo paints it resolved at once, and a send a
  covering layer hands back restores its picks with
  the draft. The picker audit found the skin tone
  row repainting only itself: the toned glyph now
  paints and inserts under the egui eligible set.
  The sticker and GIF tabs and the voice recorder
  (hold, lock, pause, cancel, cap auto-send, chat
  switch cancel, peer recording state) audited whole
  with no change. Bounds left standing: the emoji
  catalog is still the shell's 24 smileys, every one
  marked recent, so the other categories paint their
  empty state and no pick is noted into a recents
  list the way egui persists `emoji-recents.json`.
  Six new tests. Gate once on the lane box
  (folk-conv36, cunning-dolphin-33521, rust large
  aarch64, https clone reset to `ed15310` plus the
  lane patch with sha256
  b580103e4421e91dbe2fd1792946bb316c6691e899ef7de37304542e9fa01916
  identical local and box before this entry, system
  link libraries installed on the box, paused
  after): fmt `--all --check` clean, clippy `-p
  gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 936 gpui-app tests
  passed in the default configuration and 974 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). Still UNVERIFIED: a live mention landing
  as a notification on the picked member's device,
  the mention popup and skin tone pick live in a
  real window, native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing,
  Windows and macOS.
- Batch 37 media lane (branch `feat/gpui-media37`
  over batch 36 `ed15310`), auditing the status
  composer, the status viewer reply and channel post
  media against egui. Three real gaps closed. A
  channel video post was folded into the image kind
  in the live adapter, so its stream tile painted as
  a plain photo with no duration, and voice and
  document posts dropped their duration and file
  name at the same seam; the port kind now carries
  video apart from image, the post record carries
  the duration and document name, and the shell
  states them on the tile and under it, the egui
  bubble. The status composer stage stayed live
  while a post was in flight, so the palette, font,
  emoji toggle, staged chip and audience pill
  mutated under the post; they now eat their taps
  while posting, the egui disabled stage, with
  sheets already open still answering. The viewer
  handed a reply and a heart on my own run to the
  caller; both are eaten in the state now, the egui
  guards. Existing tests lock all three: the
  channel post test grows video, voice and document
  posts with their standing, and the status guard
  tests grow the posting stage and the own-run
  reply and heart. Gate once on the media box
  (folk-media35, accurate-mouse-16181, rust large
  aarch64, https clone reset to `ed15310` plus the
  lane patch, patch sha256
  ae2dff1b4bcc8a6090bb2187edf03418be91583365a1018a62865ffa389f06b6
  identical local and box before this entry, paused
  after; an earlier run failed fmt on one test call,
  the dotted literal guard on a test file name and
  two post counts the new posts moved, all fixed in
  the patch above): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 930
  gpui-app tests passed in the default configuration
  with 1 failure in the scripted-status timing test
  `fake_backend_drives_the_adapter_end_to_end`,
  which passed in the earlier run and again alone
  after, and 968 passed with `headless-shots` (0
  failed; 1 ignored capture with the feature, 2
  ignored doc tests in both). Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint
  and frame time, live QR pairing, a live status
  post and reply, channel media against a real
  account, Windows and macOS.
- Batch 37 shell lane (branch `feat/gpui-shell37` over
  the batch 36 head `ed15310`): the calls page, the
  communities page and the channels drill audited
  against the egui panels. Calls stood at parity,
  including the wall-grid day labels at offset zero.
  One real defect settled: a channel row and a
  community header painted the default form forever
  because the shell passed no photo, while the egui
  `channel_row_photo` and `community_row_photos` read
  the linked roster chat picture (the channel chat,
  the announcement chat). The shell now resolves that
  picture through one helper, with a test pinning the
  linked, unlinked, missing and unlanded cases. Gate
  on the lane box (folk-shell36,
  flexible-leopard-62704, rust large aarch64, https
  clone reset to `ed15310` plus the lane patch with
  sha256
  f97770c317ce81c9997a8233bbe466a3adb71f56cc3627d8b16cc1753ae071fc
  identical local and box, paused after): fmt
  `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 932
  gpui-app tests passed (0 failed, 2 ignored doc
  tests). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 37 integration (the six lanes above merged
  one by one into the shell15 worktree in bug bundle,
  chat list, labels, conversation, media and shell
  order, the lane entries unioned in that order, no
  cherry-pick). The seam review found no real defect
  to settle. The conversation mention roster fetch on
  chat open and the chat list New community door land
  on separate surfaces, the picker route closing to
  the Communities create page while the roster ask
  rides the group chat open. The media channel post
  tile stating its duration and document name and
  the shell channel and community row photo read the
  same roster from different rows, the tile off the
  post record and the row picture off the linked
  chat, neither shadowing the other. The bug bundle
  session summary the shell names from its mode and
  connection state stands apart from the labels
  business action availability in the same file, and
  the live adapter seams stay separate, the
  conversation mention send set beside the media
  channel post kinds. The i18n pins settle at 3126
  checked and 7386 dotted, 1818 central keys and 573
  GPUI-only, the sum of the lane deltas over the
  batch 36 pins. Gate once on the integration box
  (folk-integration37, chief-swan-71626, rust large
  aarch64, https clone reset to the remote `gpui`
  head `ed15310` plus the integration patch, patch
  sha256
  ff48b0d0779e3eec5c86cc4f982699e19c335ff1e673bffd19d7d2fb004cdca4
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 940 gpui-app tests
  passed in the default configuration and 978 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). The capture run painted 314 shots, every
  report line at `missing_tiles=0`. Still
  UNVERIFIED: everything the lane entries above
  name, none of it re-proven by this gate, which
  proves the seams only; native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 38 bug bundle lane (branch
  `feat/gpui-bugbundle38` over batch 37 integration
  `1719f8c`, the bug center origin recording audited
  against the egui popup, closing the origin and
  source detail limit batches 33 and 37 left). The
  log recorded no origin at all, so the one failure
  whose raising site knows its exact origin in both
  shells, the bug bundle export write failure, landed
  as a bare entry under a guessed area with the write
  error only on stderr. The entry now carries the
  egui origin and detail fields: the export failure
  records `bug_center` / `export_bundle` / `write
  failed` with the write error as its cause chain and
  source detail under the egui message key, and the
  toast raises over that entry without recording a
  second bare one. Dedupe and the fingerprint key on
  the origin identity beside kind and message, so the
  same sentence raised bare and raised detailed
  stands as two entries and a detailed repeat folds
  into its own; the group key names the exact
  subsystem, the search haystack carries the origin
  words in their egui slot, the bundle table origin
  row and the fenced report carry the origin, its
  numbered cause chain and the detail, and the issue
  URL body carries the same report. The card meta
  line names subsystem, operation and kind ahead of
  the sighting window and the expanded developer
  detail paints the origin, chain and detail scrubbed
  under the fingerprint, the egui anatomy; a bare
  entry and a crash stand as before. No other site
  gained an invented origin: every other error toast
  records bare, as its egui notice does. One new test
  locks the detailed and bare entries apart, the
  fold, the group, fingerprint, search, bundle,
  report and issue URL origin. No new UI wording, so
  the i18n pins stand. Gate on the lane box
  (folk-bugbundle38, allowing-bedbug-39750, rust
  large aarch64, https clone reset to the batch 37
  head `1719f8c` plus the lane patch with sha256
  ea02fe8d1568683aef2d2df3c3d00f93185c3aae87db1126b168be1e9a43faaa
  identical local and box before this entry, system
  link libraries installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 941 gpui-app tests
  passed in the default configuration (940 before, 1
  new) and 979 with `headless-shots` (978 before; 0
  failed in both, 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: no new surface stands, the bug card is the
  batch 34 anatomy with the origin lines the egui
  card paints. Still UNVERIFIED: the export failure
  entry, its meta and developer detail painted live
  in a real window, the exported bundle file and the
  prefilled issue opening live in a real window and
  browser, the subsystem group headers, the bare
  entry area and likely cause meta words, native
  reference pixel pairs, GPU window paint and frame
  time, live QR pairing, Windows and macOS.
- Batch 38 labels lane (branch `feat/gpui-labels38`
  over batch 37 `1719f8c`), auditing the business
  catalog collection page against egui. The failed
  view's retry only re-asked the flat page, so a
  collections failure over a landed empty page left a
  dead retry and the failure standing; the retry now
  re-asks whichever legs stand owed, the egui rule.
  A catalog search only read the collection sections,
  so a flat-only match read as no results while it
  stood in the catalog; flat matches no section
  painted now stand below the sections, hidden ones
  still out of the browsing catalog. The scroll
  revision ignored the collections, so sections
  landing over a flat list of the same item count
  kept stale cached heights; the revision now carries
  both legs and the header name. Either leg in flight
  over standing content states its loading rows at
  the foot, an empty catalog under a search no longer
  stacks a second empty state, and an unpriced
  product's stock or hidden note opens its price line
  without a dangling separator. Three tests lock the
  retry plan, the search tail and the revision. Gate
  once on the lane box (folk-labels38,
  endless-salmon-74692, rust large aarch64, https
  clone reset to `1719f8c` plus the lane patch, patch
  sha256
  be5530e2eaf89191a943f11d167f3fa8f987a45ab2b7008a25db80bbfb236da8
  identical local and box before this entry, system
  link libraries installed on the box, paused after):
  fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 943
  gpui-app tests passed (0 failed, 2 ignored doc
  tests). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, a live catalog and collections fetch
  against a real business, Windows and macOS.
- Batch 38 conversation lane (branch
  `feat/gpui-conv38` over the batch 37 head
  `1719f8c`): the emoji catalog and the recent book
  audited against the egui picker. Two real defects
  settled. The shell offered a standing 24 glyphs all
  filed under Smileys & People and all marked recent,
  so seven categories painted their empty state and
  Recent was invented; the picker now carries the
  egui table whole, 349 glyphs over the eight
  categories with the egui English and Indonesian
  search keywords and the egui every-word match rule,
  and the About dialog, the expanded reaction grid
  (now scrolling at the egui 380 pt cap) and the
  status sheet read the same catalog. Recents were
  session fiction; the book now loads from and saves
  to `plugin-state/emoji-recents.json`, the file the
  egui shell shares, capped at 24, deduped,
  most-recent-first, written atomically owner-only,
  recorded on composer and status picks only, the
  egui `note_used` sites. The demo shell starts
  empty and never writes the shared file. The 24
  `emoji.name` lookup tables retire with the
  standing set; the i18n pins settle at 3078 checked
  and 7338 dotted, 1818 central keys and 573
  GPUI-only unchanged. Gate on the lane box
  (folk-conv38, rich-louse-38230, rust large
  aarch64, https clone reset to `1719f8c` plus the
  lane patch with sha256
  6a537fe5ab22a2f7bf22abfc92b7e6683c8dd91d592575d8e1923a35b44969f6
  identical local and box, system link libraries
  installed on the box, paused after): fmt
  `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 942 gpui-app tests
  passed in the default configuration (0 failed, 2
  ignored doc tests). Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint
  and frame time, a color emoji font behind the
  picker cells, live QR pairing, Windows and macOS.
- Batch 38 media lane (branch `feat/gpui-media38` over
  batch 37 `1719f8c`), auditing the status audience and
  privacy surfaces and the channel create page against
  the egui panels. Channel create stood at parity: the
  name guard, one create in flight, the draft and its
  picture preview kept on failure and on leaving, the
  pending picture abandoned on back and settled on the
  created channel. Two real status defects settled. A
  picker draft pick whose contact left the roster lost
  its chip, so the footer counted a pick no chip could
  take back and a confirm wrote it again unseen; every
  pick now chips, named from the roster or by the egui
  masked identifier. The composer privacy sheet dim
  painted the dismissal ground without answering it;
  a press on the dim now closes the sheet through the
  same action its X sends, and a press on the sheet
  itself stops there. Gate on the lane box
  (folk-media38, becoming-badger-39497, rust large
  aarch64, https clone reset to `1719f8c` plus the lane
  patch with sha256
  1d422525373033dc600f27b12bf913b4482184a0dda8546a485d9011ccc328e1
  identical local and box, system link libraries and
  cmake installed on the box, paused after): fmt
  `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 941
  gpui-app tests passed (0 failed, 2 ignored doc
  tests). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, a live status audience write against a real
  account, Windows and macOS.
- Batch 38 shell lane (branch `feat/gpui-shell38` over
  the batch 37 head `1719f8c`): the settings Privacy
  page and the Account security rows audited against
  the egui privacy page. The security rows stood at
  parity: security notifications state their reason
  with no switch, and two-step, change number, request
  account info and delete account answer with their
  specific unavailable lines. Three real defects
  settled. The online audience never folded
  `match_last_seen`, because the fold parsed the record
  through the audience vocabulary first and dropped the
  value whole, so the last seen page painted Everyone
  over a same-as-last-seen account. The Calls picker
  missed the egui calladd set's known contacts
  audience, and a fetched `known` folded into my
  contacts, so the row claimed a narrower audience
  than the account holds and no pick could write
  `known` back. The Privacy status row read the plain
  audience name where the egui row reads the list size
  ("7 contacts excluded", "Only share with 3
  contacts", "2 included"), and its picker missed the
  egui sublines and the Facebook and Instagram
  cross-post switches writing the standing record.
  The audience wire spellings now live on the audience
  vocabulary itself, the status count line is one
  shared wording, a standing exception audience reads
  its list size under the radios, the link previews
  row carries the egui Learn more door to the Help
  Center, and the ten `privacy.status_*` keys moved
  from the status module table into the central
  catalog (1828 central keys, 573 GPUI-only, the i18n
  pins at 3147 checked and 7398 dotted). Gate on the
  lane box (folk-shell38, vast-sole-88012, rust large
  aarch64, https clone reset to `1719f8c` plus the
  lane patch with sha256
  71c829b8c5855cd17d3c47970a7abe77d15da0c2d1a51f028b8f8e2e1d9174ec
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 941
  gpui-app tests passed (0 failed, 2 ignored doc
  tests). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, a live privacy write against a real
  account, Windows and macOS.
- Batch 38 integration (the six lanes above merged
  one by one into the shell15 worktree in bug bundle,
  chat list, labels, conversation, media and shell
  order, the lane entries unioned in that order, no
  cherry-pick). The chat list lane stands without its
  own entry: global search now matches word by word
  in any order with every word marked, locked and
  channel chats leave the chat hits, the message hits
  and the recent row under the folder rule, opening a
  global result remembers the term in recent
  searches, and only an http or https body reads as a
  link hit. The seam review settled one real defect
  the lane gate had left UNVERIFIED: the multi-word
  highlight merged adjacent matches into one run, so
  repeated matches of one word lost their own runs;
  only overlapping word matches merge now, and the
  lane formatting the gate flagged stands formatted.
  The other seams stood clean. The media lost-roster
  audience chips and privacy sheet dim and the shell
  privacy status count, sublines and cross-post
  switches read the same audience record from
  different pages, the ten status keys resolving from
  the central catalog the shell lane moved them to.
  The conversation emoji recents record a status pick
  only while its composer stands, beside the media
  dim closing that sheet. The bug bundle detailed
  export toast records its origin entry once while
  every other lane error toast stays bare, and the
  labels catalog search keeps its own phrase rule
  apart from the chat list word rule. The i18n pins
  settle at 3099 checked and 7350 dotted, 1828
  central keys and 573 GPUI-only, the sum of the lane
  deltas over the batch 37 pins. Gate on the
  integration box (folk-integration38,
  selected-kit-44016, rust large aarch64, https clone
  reset to the remote `gpui` head `1719f8c` plus the
  integration patch, patch sha256
  0a90230507e44e7415146087afb9157c83e97953ffe0a12b036fa2d79d974f42
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after; the first run caught the adjacent highlight
  merge and the lane formatting, the final tree
  re-gated on the same box): fmt `--all --check`
  clean, clippy `-p gpui-app --all-targets -D
  warnings` clean with and without `headless-shots`,
  950 gpui-app tests passed in the default
  configuration and 988 with `headless-shots` (0
  failed in both; 1 ignored capture with the feature,
  2 ignored doc tests in both). The capture run
  painted 314 shots, every report line at
  `missing_tiles=0`. Still UNVERIFIED: everything the
  lane entries above name, none of it re-proven by
  this gate, which proves the seams only;
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 39 bug bundle lane (session summary and
  diagnostics against the egui bug center). Two real
  defects stood. The session summary a report carries
  read the connection state alone, so linking claimed
  synced before the catch-up finished and a drop after
  a finished sync claimed not synced, where the egui
  summary reads its syncing and synced_once pair. The
  sync events now cross the port and feed that pair in
  a tracker: a connect arms the episode only until the
  first completion latches, progress and an interrupted
  drain hold it open without latching, app-state star
  arrivals restamp it, a long quiet ends it without
  latching, only a real completion latches synced, and
  the latch clears when the session ends so no account
  inherits another account's sync. A bare entry's meta
  line also dropped the derived area and likely cause
  the egui row names; it now reads area, likely cause
  and the sighting window in the shell locale, while
  an origin entry keeps its exact origin and a crash
  its crash word. Parity tests pin the summary words
  across connect, progress, interruption, completion,
  drop, quiet and session end, and the meta line for
  bare, origin and crash entries in both locales.
  The i18n pins move to 3130 checked and 7366 dotted
  over the area, cause and likely key sites, central
  and GPUI-only counts unchanged. Gate on the lane box
  (folk-bugbundle39, engaged-griffon-88632, rust large
  aarch64, https clone of the lane branch, system link
  libraries, cmake and libdbus installed on the box,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 952
  gpui-app tests passed, 0 failed, 2 ignored doc
  tests. Still UNVERIFIED: a live catch-up against a real
  account (the wire sync events feeding the tracker
  end to end), the chat-read app-state stamp (it has
  no port event of its own here), native-reference
  pixel pairs, GPU window paint and frame time, live
  QR pairing, Windows and macOS.
- Batch 39 chat list lane (branch
  `feat/gpui-chatlist39` over batch 38 `27fb822`),
  the jump landing left over from the chat list
  lane's global search, audited against the egui
  locate. Every jump only scrolled: a global or
  starred result, an in-chat search match, the dock
  starred entry, a view-once gallery item and the
  pinned banner all revealed their row with no
  highlight, and the quote card was not a jump
  target at all, so the landed bubble never singled
  itself out. One landing now serves them all: the
  row reveals and the accent wash paints over the
  bubble expanded by 3 at the bubble radius grown
  by 2, fading from alpha 70 across 1.8 seconds,
  resting steady at 40 with animation off and one
  wake at the span's end, the ui-kit motion law
  whole. The wash paints last over the selection
  wash, disc and ring, over the whole album card
  for a tile landing, over the notice and passcode
  cards, and over the full unsupported row, the
  egui rects. A quote tap travels to its original
  and a self-named target refuses outright; Select
  messages suppresses the quote jump with the other
  inner controls. A jump whose chat did not open
  (the gate, a locked folder) lands nowhere instead
  of revealing in the standing chat, a target the
  rows do not hold clears the standing wash and
  travels nowhere, and a chat switch or a vanished
  message clears it in the row refresh. Two tests
  lock the alpha law and every landing face. Gate
  once on the lane box (folk-chatlist39,
  awaited-stinkbug-35445, rust large aarch64, https
  clone reset to `27fb822` plus the lane patch with
  sha256
  9736858f32e2ed696da78fabfadd0099166fc9a3644a4937cc478e95095787b2
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on
  the box, paused after): fmt `--all --check`
  clean, clippy `-p gpui-app --all-targets -D
  warnings` clean with and without `headless-shots`,
  951 gpui-app tests passed in the default
  configuration (950 before, 1 new) and 990 with
  `headless-shots` (988 before, 2 new; 0 failed in
  both, 1 ignored capture with the feature, 2
  ignored doc tests in both). No capture run: the
  wash is a timed overlay no standing shot arms.
  Still UNVERIFIED: the wash and its fade painted
  live in a real window, a target outside the
  loaded rows (the egui archive paging has no GPUI
  counterpart yet), native-reference pixel pairs,
  GPU window paint and frame time, live QR pairing,
  Windows and macOS.
- Batch 39 media lane (branch `feat/gpui-media39` over
  batch 38 `27fb822`), auditing the channel info and
  admin surfaces against the egui channel dock. The
  admin form stood at parity: the follower-activity
  mute, the seeded edit delta, the picture change and
  removal, and the owner demote and transfer confirms.
  One real defect settled: the info page could never
  paint its facts. The live adapter dropped the
  `ChannelInfoFetched` payload tail (admin count and
  follower sample) and the metadata creation day, the
  shell passed no admin count, no followers and a
  media count of zero, opening the info page never
  asked for the fetch, and its media row opened the
  global gallery. The info record now files beside the
  metadata and survives list refreshes, the creation
  day rides the channel record and labels in the egui
  `fmt_day` words, the shell feeds the admin count,
  the follower sample and the roster chat media total
  to the page, opening info asks for the fetch the
  egui `open_channel_info` way, a demote or transfer
  refetches it, and the media row scopes the gallery
  to the channel chat. A live test pins the filed
  record and its survival across a refresh, and the
  i18n pins move to 3101 checked and 7352 dotted for
  the creation label sites. Gate on the lane box
  (folk-media38, becoming-badger-39497, rust large
  aarch64, https clone reset to `27fb822` plus the
  lane patch with sha256
  c24f49c9468d72068fb0a183845bd4aab8163905b69829e809fd8a8ce4d6064f
  identical local and box, paused after): fmt
  `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 951
  gpui-app tests passed (0 failed, 2 ignored doc
  tests). Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, a live channel info fetch against a real
  account, Windows and macOS.
- Batch 39 integration (the six lanes merged in
  order: bug bundle, chat list, labels, conversation,
  media, shell). The labels, conversation and shell
  lanes carried no lane entry, so theirs stands here.
  Labels: the own profile hours row names the egui
  schedule templates from the saved stated days
  (closed, always open, appointments only, selected
  hours, add hours when none stated) instead of
  counting draft days the editor pads closed, and the
  other profile open status reads in the shell locale.
  Conversation: the slash quick-reply chooser stands
  in the composer, the egui fragment, match and
  preview rules whole, Enter picking while it stands,
  Escape dismissing for that draft, and the shell
  feeding an empty set whenever the egui gate stands
  shut. Shell: notifications slice to the egui
  category pages, four category rows drilling into
  one-switch pages with the on and off state word,
  preview before sound before outgoing sound, and the
  master switch retired from the model, the planner
  gates and the persisted document, so the category
  switches are the whole gate. Seam review settled
  two real defects in the UNVERIFIED lanes: the shell
  anatomy probe named its own source file as a plain
  literal, which the dotted key inventory would have
  refused as a raw key, so it names the file through
  the same concat the probe already used for the
  retired keys; and the notification sound captions
  the gate formatter flagged stand formatted. The
  other seams stood clean: the bug bundle sync
  tracker and the shell category gates read different
  platform records, the chat list locate wash paints
  over bubbles the conversation chooser never opens,
  the labels hours templates and the media channel
  creation label name different catalog rows, and the
  media channel info record survives beside the bug
  bundle session summary. The i18n pins settle at
  3129 checked and 7371 dotted, 1829 central keys and
  574 GPUI-only, the sum of the lane deltas over the
  batch 38 pins, the shell lane retiring more
  statically named lookups than its state words add.
  Gate on the integration box (folk-integration39,
  correct-labrador-74455, rust large aarch64, https
  clone reset to the remote `gpui` head `27fb822`
  plus the integration patch, final patch sha256
  2c39edd3cd9a18b05c973f3c2f5a6ba4dd612a1959f55c3667205b3b52da6308
  identical local and box applied in stages, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first run caught the sound
  caption formatting and the lookup pin, the final
  tree re-gated on the same box): fmt `--all --check`
  clean, clippy `-p gpui-app --all-targets -D
  warnings` clean with and without `headless-shots`,
  958 gpui-app tests passed in the default
  configuration and 997 with `headless-shots` (0
  failed in both; 1 ignored capture with the feature,
  2 ignored doc tests in both). The capture run
  painted 314 shots, every report line at
  `missing_tiles=0`. Still UNVERIFIED: everything the
  lane entries above name, the labels business hours
  timezone reading and the conversation draft
  persistence across restart the lanes left, none of
  it re-proven by this gate, which proves the seams
  only; native-reference pixel pairs, GPU window
  paint and frame time, live QR pairing, Windows and
  macOS.
- Batch 40 bug bundle lane (diagnostics against the
  egui debug tracing). One real defect stood: the
  Advanced debug logging switch promised verbose local
  logs for bug reports, but the GPUI launch installed
  only a stderr subscriber and ignored `--debug`
  entirely, so no log file ever landed under the data
  dir for a report to attach. The egui launch rule now
  stands whole: `--debug` or the persisted choice
  writes scrubbed daily log files under `debug/`
  (home prefix and secrets redacted before disk, the
  in-app log ring beside the file, owner-only folder
  and files on Unix), WHATNEXT_LOG still wins the
  filter, and the startup prune keeps the seven newest
  daily files with its selection corrected to the
  appender name prefix, since the date is the file
  extension and an extension check selects nothing.
  Gate on the lane box (folk-bugbundle40,
  resolved-yak-57695, rust large aarch64, https clone
  of the lane branch, system link libraries, cmake
  and libdbus installed on the box, paused after):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean, 959 gpui-app
  tests passed, 0 failed, 2 ignored doc tests. Still
  UNVERIFIED: a live launch writing and rotating the
  file on a real account, the debug inspector, state
  dump, diagnostic bundle zip and dev protocol (debug
  and test builds only in egui, no GPUI surface yet),
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 40 chat list lane (branch
  `feat/gpui-chatlist40` over batch 39 `8d49932`),
  the archive paging behind a jump target outside
  the loaded rows, audited against the egui stream.
  Every landing only searched the rows standing: a
  global search hit, an old starred row or a quote
  original older than the session cache cleared the
  wash and travelled nowhere, where the egui stream
  pages the chat's whole archive in first and lands.
  The archive reads gain the history page
  (`messages_before` behind the same injected
  closure seam), and a locate whose row is missing
  pages the chat fully before it reveals: 200 rows
  a page strictly before the oldest cached
  (timestamp, id) boundary, pages filed oldest
  first so the same-minute order stands, a short
  page latching the chat paged to its start so a
  target the archive does not hold costs one
  latched check over the extended rows, and a
  failed page filing what earlier pages read,
  recording its reason and retrying on the next
  jump. Paged rows file with the archive seed
  whole: flags state the deleted, starred, pinned,
  opened and played standings, poll and event
  secrets register, and no notification rises and
  no archived chat unarchives. Two tests lock the
  two-page filing with its flags, silence and
  latch, and the failed page retry. Gate once on
  the lane box (folk-chatlist40,
  pleasant-muskox-11164, rust large aarch64, https
  clone reset to `8d49932` plus the lane patch with
  sha256
  3a568ee99e9de2c7c44903360f0d14b1f7f939c297b2ac84f47dce7087da4fda
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on
  the box, paused after): fmt `--all --check`
  clean, clippy `-p gpui-app --all-targets -D
  warnings` clean with and without `headless-shots`,
  960 gpui-app tests passed in the default
  configuration (958 before, 2 new) and 999 with
  `headless-shots` (997 before, 2 new; 0 failed in
  both, 1 ignored capture with the feature, 2
  ignored doc tests in both). No capture run:
  paging arms no standing shot. Still UNVERIFIED:
  a paged landing painted live in a real window
  against a real archive, the same-minute order of
  a target interned by search before paging, the
  page cost on a very large chat, native-reference
  pixel pairs, GPU window paint and frame time,
  live QR pairing, Windows and macOS.
- Batch 40 labels lane (branch `feat/gpui-labels40`
  over batch 39 `8d49932`), the business hours
  timezone reading the batch 39 integration left
  UNVERIFIED, audited against the egui `open_status`.
  One real defect settled: `business_now` read the
  model clock alone, so the open or closed status on
  the business panel and the info dock answered on
  the device zone for every profile, where the egui
  row reads the profile's own `hours_timezone` and
  falls back to the device zone only when the profile
  names none or an unknown one. The shell now hands
  the standing profile to `business_now`, and the
  model wall minutes cross back through the unix
  instant they name in the device zone before the
  profile zone reads them, so the device offset never
  counts twice and a zone ahead of the device moves
  the weekday with the clock across midnight. Two
  tests pin the crossing (Makassar and New York on
  standard and daylight time, the no-double-count
  reading on a Makassar device, the none and unknown
  fallbacks, and the Tuesday evening to Wednesday
  morning day move). Gate on the lane box
  (folk-labels38, endless-salmon-74692, rust large
  aarch64, https clone reset to `8d49932` plus the
  lane patch with sha256
  a2ca513202a28a5364865cbce366fc07810e7b3af04c8cfd8483ce9818ec30f2
  identical local and box before this entry, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 960
  gpui-app tests passed (958 before, 2 new; 0 failed,
  2 ignored doc tests). Still UNVERIFIED: a live
  business profile in another timezone against a
  real account, native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing,
  Windows and macOS.
- Batch 40 conversation lane (branch
  `feat/gpui-conv40`, base `8d49932`): the conversation
  draft persistence across restart the batch 39 lanes
  left now stands in the live adapter. Parked composer
  drafts persist in the slot settings document under
  the egui `drafts` key, keyed by the egui chat id
  (FNV-1a over the chat JID, pinned against the egui
  derivation in the test), so a document either shell
  wrote reads whole in the other. Every draft change
  rewrites the key merged over the standing document,
  so the local preferences, a newer build's keys and
  the `draft_comment_targets` beside them survive;
  whitespace-only drafts persist nothing and
  whitespace or malformed entries load as no draft,
  the egui writer and load rules. A restored draft
  whose chat the roster has not named yet stands in
  the document untouched by typing elsewhere and
  resolves into the port and the snapshot preview the
  moment its chat is interned. Sending and chat
  deletion take the draft out of the persisted set
  with them, restored copy included, and the relink
  teardown clears the ended account's drafts and
  comment targets while the device preferences stand.
  The i18n dotted pin moves to 7372 for the draft
  write's temporary document file site. Gate on the
  lane box (folk-conv40, native-koi-85143, rust large
  aarch64, https clone of the pushed branch at
  `4e79870`, system link libraries, cmake and libdbus
  installed on the box, paused after): fmt
  `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 959
  gpui-app tests passed (0 failed, 2 ignored doc
  tests), the new restart round-trip test among them.
  Still UNVERIFIED: a live restart against a real
  linked account (no QR scan in this lane), the demo
  backend's drafts (no settings document stands
  behind the demo), channel comment targets in the
  GPUI composer (the persisted key survives the merge
  and clears on relink, but no GPUI surface arms
  one), native-reference pixel pairs, GPU window
  paint and frame time, Windows and macOS.
- Batch 40 media lane (branch `feat/gpui-media40` over
  batch 39 `8d49932`), auditing the community admin
  surfaces against the egui community home. The admin
  anatomy stood at parity: the member list with its
  two hundred cap, the invite fetch, copy and reset,
  the Add group bar with the link picker and subgroup
  form, the managed group kebab with its unlink
  confirm, the member menu with promote, demote and
  the remove confirm, and deactivation behind its
  confirm. Four real defects settled. The member row
  painted the member label in place of the detail
  line and the shell fed no detail at all, so the
  number line the egui row paints under a resolved
  name never stood; the label now rides beside the
  name capped so it cannot drive the name out, the
  detail paints under it, the shell derives it by
  the egui `member_detail` rule (a phone-shaped or
  masked label and a LID row gain no number), and
  the row announces name, label, detail and the
  admin tag. The link candidate row linked on any
  tap where the egui row answers only on its Link
  pill, so a stray click could link a group; the
  pill alone takes the tap now, named for the
  candidate. The managed group kebab keyed its
  element identity off the a11y position, which
  archived rows restart at one, colliding with an
  active row kebab; it keys off the row identity.
  The invite link truncated where the egui label
  wraps whole. Three tests lock the detail rule,
  the label and detail lines, and the admin home
  item order and gating with unique kebab identity,
  and the i18n pins move to 3131 checked and 7373
  dotted for the member line and link pill sites.
  Gate on the lane box (folk-media38,
  becoming-badger-39497, rust large aarch64, https
  clone reset to `8d49932` plus the lane patch with
  sha256
  3477689d846e7267dc7fd2c763d2e3440ce30db69e1eacb92fe9ec9474312d77
  identical local and box before this entry, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 961
  gpui-app tests passed (958 before, 3 new; 0
  failed, 2 ignored doc tests). Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, a live community
  admin session against a real account, Windows and
  macOS.
- Batch 40 integration (the six lanes merged in
  order: bug bundle, chat list, labels, conversation,
  media, shell). The shell lane carried no lane
  entry, so theirs stands here. Shell: the chats
  settings page slices to the egui chat panel, titled
  Chat on its own catalog row, theme radios in the
  egui light, dark and system default order under
  their header, and the wallpaper, font size, backup
  and history rows with their pages retired, the
  wallpaper picker drilling under custom theme
  instead and one anatomy test locking the page.
  Seam review settled no real defect: the chat list
  archive paging files rows under the open chat
  while the conversation draft persistence resolves
  restored drafts by document key beside it, the
  labels business hours timezone reading and the
  media community member detail name different
  records, the bug bundle debug log file stands
  apart from the settings document the drafts merge
  over, and the shell chats slice retires settings
  pages the archive paging never opens. The i18n
  pins settle at 3049 checked and 7352 dotted, 1829
  central keys and 574 GPUI-only, the sum of the
  lane deltas over the batch 39 pins, the shell lane
  retiring far more statically named lookups than
  the media lane member lines add. Gate once on the
  integration box (folk-integration40,
  artistic-locust-96071, rust large aarch64, https
  clone reset to the remote `gpui` head `8d49932`
  plus the integration patch with sha256
  392e3ef8711654339985dbded88f622103317a2e74e885f5ed2935f77c697e86
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after; the first clippy invocation missed the
  argument separator and re-ran on the same box):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 968 gpui-app tests passed in the
  default configuration and 1007 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). The capture run painted 314 shots, every
  report line at `missing_tiles=0`. Still
  UNVERIFIED: everything the lane entries above
  name, none of it re-proven by this gate, which
  proves the seams only; native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 41 bug bundle lane (branch
  `feat/gpui-bugbundle41` over batch 40 integration
  `134d914`, the bug center grouped list audited
  against the egui popup, closing the group header
  limit batches 37 and 38 left). The center painted
  one flat newest-first list, so entries of one
  subsystem or derived area interleaved with the
  rest and no header named the run a card stood in,
  where the egui popup groups its visible set by
  group key. The visible set now stands as the egui
  one whole: `visible_groups` gathers the filtered,
  searched entries by group key in first-appearance
  order with newest first inside a group, the shell
  flattens those groups for the one sequence the
  center paints and its bundle actions carry, and
  the list paints the egui group header over each
  run, the localized area label for a derived group,
  the crash word for the crash group and the scrubbed
  subsystem name for a recorded origin, with the
  member count beside it. One new test locks the
  interleaved gathering, the subsystem group ahead
  of the derived areas, the query and state filter
  narrowing the groups with the set, and the header
  labels in both locales. The i18n checked pin moves
  to 3064 over the header label site, dotted
  unchanged. Gate on the lane box (folk-bugbundle41,
  devoted-snake-88697, rust large aarch64, https
  clone reset to the batch 40 head `134d914` plus
  the lane patch with sha256
  89fcde4fd26c3cc28af2f49e22a90286a2a3f80aa7d1a9b4d2250dc553be737e
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first runs caught the group
  order under the state filter and the checked pin,
  the final tree re-gated on the same box): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 969 gpui-app tests passed in the
  default configuration (968 before, 1 new) and 1008
  with `headless-shots` (1007 before; 0 failed in
  both, 1 ignored capture with the feature). No
  capture run: the standing bug center shot paints
  the empty log, which carries no group header.
  Still UNVERIFIED: the group headers painted live
  in a real window over a standing log, the debug
  inspector, state dump, diagnostic bundle zip and
  dev protocol (debug and test builds only in egui,
  no GPUI surface yet), native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 41 chat list lane (branch
  `feat/gpui-chatlist41` over batch 40 `134d914`), the
  community parent line audited against the egui chat
  list. A joined subgroup row painted as a plain group
  row: no community name above its title, no composite
  avatar, the timestamp on the title line and the badge
  stack on the snippet line, where the egui row stands
  three lines tall with the parent line, the timestamp
  on it, the badges risen to the title line and the
  community square behind the group circle. The row
  snapshot now resolves the parent from the model's
  communities (a group in a named community's joined
  subgroups, never the announcement group itself), the
  parent row stands at the egui 17 pt step over the
  plain row, and the list renders through GPUI's
  variable-height `list` synced to the row sequence's
  ids and parent flags, the guide's splice and
  remeasure rule through the shared VariableScroll.
  The Menu key anchors under the focused row's painted
  bottom, captured each frame, instead of an index
  times one height. Two tests lock the demo parent row
  with its height and the composite geometry. Gate
  once on the lane box (folk-chatlist41,
  workable-snake-43574, rust large aarch64, https clone
  reset to `134d914` plus the lane patch with sha256
  5a5bb48494b609895d0d82872881ce4a8b881b916ca96f892908229b41c15838
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 970 gpui-app
  tests passed in the default configuration (968
  before, 2 new) and 1009 with `headless-shots` (1007
  before, 2 new; 0 failed in both, 1 ignored capture
  with the feature, 2 ignored doc tests in both). The
  capture run painted 314 shots, every report line at
  `missing_tiles=0`. No i18n string changed, so the
  pins stand. Still UNVERIFIED: the parent row and
  composite painted live in a real window against a
  real community, the variable-height scroll and
  keyboard reveal over a long roster, native-reference
  pixel pairs, GPU window paint and frame time, live
  QR pairing, Windows and macOS.
- Batch 41 labels lane (branch `feat/gpui-labels41`
  over batch 40 `134d914`), the own business profile
  editor contact validation audited against the egui
  state. One real defect settled: the profile draft
  validated its email and websites through the
  link-opener rules (`email_target` and
  `website_target`), which only decide whether a
  remote profile's stated contact may open, so the
  editor saved addresses the egui editor refuses
  before anything is sent: a domain with a doubled or
  edge dot, a website host with no dot, and an empty
  host behind a stated scheme all dispatched in the
  profile delta. The egui editor rules (`valid_email`
  and `valid_website`) now stand whole beside the
  opener rules, the profile draft and the catalog
  item link validate through them, and a remote
  profile's stated contact still opens exactly as
  before. The standing profile and catalog editor
  tests lock the refused shapes, and the i18n dotted
  pin moves to 7355 for the three refusal key sites
  the tests name. Gate on the lane box
  (folk-labels38, endless-salmon-74692, rust large
  aarch64, https clone reset to `134d914` plus the
  lane patch, paused after): fmt `--all --check`
  clean, clippy `-p gpui-app --all-targets -D
  warnings` clean, 968 gpui-app tests passed (0
  failed, 2 ignored doc tests). Still UNVERIFIED: a
  live own business profile save against a real
  account, native-reference pixel pairs, GPU window
  paint and frame time, live QR pairing, Windows and
  macOS.
- Batch 41 conversation lane (branch
  `feat/gpui-conv41`, base `134d914`), auditing the
  conversation chrome against the egui pane. One real
  defect settled: a blocked direct chat painted as a
  normal conversation, because the blocked strip the
  egui `draw_blocked_strip` paints under the header
  had no GPUI counterpart, so nothing in the pane
  named the block or offered the way back (the header
  menu and settings doors stood, the strip did not).
  The strip now stands in the egui seat, after the
  selection bar and above the stream, on a blocked
  direct chat only: the panel-alt ground, the centred
  blocked note at 12 pt in the secondary ink, and the
  secondary Unblock pill beside it. Its Unblock is
  the egui direct toggle with no confirm, guarded to
  the open chat the strip names, so a stale click
  after a switch unblocks nothing else, and a refusal
  toasts its reason. The composer, history and stream
  stand as they did, the egui rule. Two tests lock
  the gate across kinds and the open-chat-only
  unblock, and the i18n pins move to 3051 checked
  and 7354 dotted for the note and unblock sites.
  Gate on the lane box (folk-conv41, nice-newt-02748,
  rust large aarch64, https clone reset to `134d914`
  plus the lane patch with sha256
  282fb2b85dc66ac932782aae97ee2de2a8d954f12aa6984710aba45cf519de27
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 969
  gpui-app tests passed in the default configuration
  (968 before, 1 new) and 1009 with `headless-shots`
  (1007 before, 2 new; 0 failed in both, 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). No capture run: no standing shot opens a
  blocked chat. Still UNVERIFIED: the strip painted
  live in a real window, a live unblock against a
  real account, the drop overlay hover and the
  unknown-business safety card the same audit found
  missing (both need surfaces this lane did not
  build), native-reference pixel pairs, GPU window
  paint and frame time, live QR pairing, Windows
  and macOS.
- Batch 41 media lane (branch `feat/gpui-media41` over
  batch 40 `134d914`), auditing the gallery, viewer and
  download states against the egui gallery and viewer.
  The gallery delete doors stood unsafe beside the egui
  ones. The item menu Delete deleted for me on the tap
  itself, where the egui gallery opens the delete forms
  dialog (everyone for mine or a group admin, for-me
  outside channels) as the confirmation step; it opens
  that dialog now, bound to the item's own chat, and
  the pick revalidates against the bound chat, its
  channel kind and the admin record instead of
  whichever chat stands open behind the global
  gallery, the for-me form revalidated beside the
  everyone form. The selection Delete fired on one tap
  over the whole pick, read no channel gate, and a
  refusal or an all-ineligible pick settled in silence;
  it arms on the first tap with the bar naming the
  delete-for-me confirmation, the conversation
  selection rule, any change to the pick disarms it,
  the armed tap deletes only the items the item menu
  gate allows read against each item's own chat, and a
  refusal toasts as an error beside the deleted count.
  The selection bar paints Forward and Delete only
  while something is picked. The viewer overflow
  delete-for-me keeps its direct named form and now
  toasts a refusal instead of settling silently, and
  one `delete_eligible` gate backs the item menu, the
  viewer overflow and the selection delete. The i18n
  pins move to 3051 checked and 7354 dotted for the
  armed bar confirmation and the media unavailable
  toast sites. Gate on the lane box (folk-media38,
  becoming-badger-39497, rust large aarch64, https
  clone reset to `134d914` plus the lane patch with
  sha256
  ef0cf9bfc894fe5667fd5848973457d78cf8e5043f5605a370c6932768dd8620
  identical local and box before this entry, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 968 gpui-app tests
  passed in the default configuration and 1008 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both), the new gallery delete forms and armed
  selection test among the headless set. Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, live QR pairing, live media
  bytes and a live delete against a real account,
  Windows and macOS.
- Batch 41 shell lane (branch `feat/gpui-shell41` over
  batch 40 `134d914`), auditing the settings shell
  against the egui settings pages. Chats,
  notifications and privacy stood at parity; the
  Help page did not. It painted one flat list mixing
  both owners' doors, its About row fired the update
  check instead of opening anything, the app facts
  (version, license, creator, built with, the
  unofficial note) stood nowhere, and a terms row
  and a contact row duplicated doors the egui page
  does not carry. The page now slices to the egui
  anatomy whole: the identity block over an index of
  About (the version as its value), the whatNext
  project and WhatsApp help, each drilling inside
  Help and back to the index. About carries the
  facts and then the Updates group with the check,
  automatic checks, autostart and tray switches, so
  the update dot on the Help root row lands on the
  action it points at. The project sub-page carries
  the repository, releases and the bug report under
  the contact title; the WhatsApp sub-page carries
  the owner note, Help Center and Privacy Policy
  with their addresses as values, and the terms and
  contact actions retire. One anatomy test locks the
  index order, the drill and back step, the row
  order and the retired doors, and the i18n pins
  move to 3055 checked and 7358 dotted for the fact
  and project lookup sites over the retired terms
  and unofficial note sites. Gate on the lane box
  (folk-shell41, aware-quail-48816, rust large
  aarch64, https clone reset to `134d914` plus the
  lane patch with sha256
  fa670341f06c2c76922a75a34bb29e2da39874a93f6ad6981c0090f561f3a4be
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean, 969 gpui-app tests passed (968 before, 1
  new; 0 failed, 2 ignored doc tests). Still
  UNVERIFIED: native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing, the
  external Help doors opening in a real browser,
  Windows and macOS.
- Batch 41 integration (the six lanes merged in
  order: bug bundle, chat list, labels, conversation,
  media, shell). Seam review settled no real defect:
  the bug bundle flatten order feeds the one bug
  center sequence while the chat list Menu key anchors
  under the focused row's painted bottom in the
  variable-height list, a different surface; the
  conversation blocked strip Unblock answers only for
  the open chat beside the gallery delete forms bound
  to each item's own chat, and the armed gallery
  selection delete disarms on any pick change without
  touching the chat list or conversation selection;
  the shell Help index actions retire the terms and
  contact doors the other lanes never open. The i18n
  pins settle at 3074 checked and 7365 dotted, 1829
  central keys and 574 GPUI-only, the sum of the
  lane deltas over the batch 40 pins (bug bundle
  +15 checked, labels +3 dotted, conversation and
  media +2 each, shell +6 each, chat list none, no
  catalog row added). Gate once on the integration
  box (folk-integration41, deciding-pika-74951, rust
  large aarch64, https clone reset to the remote
  `gpui` head `134d914` plus the integration patch
  with sha256
  1401cf1f1db58d26cfd41441501e81cdb983b12f2338104251265a713d21b921
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 973 gpui-app tests
  passed in the default configuration and 1014 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). The capture run painted 314 shots, every
  report line at `missing_tiles=0`. Still
  UNVERIFIED: everything the lane entries above
  name, none of it re-proven by this gate, which
  proves the seams only; native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 42 bug bundle lane (branch
  `feat/gpui-bugbundle42` over batch 41 integration
  `56e2961`, the diagnostics flags batches 40 and 41
  left unbuilt audited against the egui debug surface).
  The smallest real slice stood on the backend already
  here, so it landed whole: `--state-dump <path>` and
  `--diagnostic-bundle` now parse at launch and the
  shell consumes them on its first frame, the egui
  `consume_pending_dev_actions` rule, debug and test
  builds only and inert in release like the egui stubs.
  The dump is schema 1 counts and mode only over the
  facts this shell holds (screen, theme, layout, live
  and fake mode, link status by name, chat, unread,
  selected, loaded-row, notice and log-ring counts,
  the surface list), owner-only on Unix, with no git
  or target stamp invented for a crate with no build
  script minting them. The bundle is the shared
  `core::debug::build_bundle` zip at the egui path
  under `debug/`: the daily log files by their
  appender name prefix (an extension check selects
  none of them), the in-app log ring as the timeline,
  the state summary, build info and the latest crash
  report, written owner-only through a renamed temp
  file, bodies never included because this shell
  keeps no body-bearing trace ring to opt in. A dump
  or bundle failure and a landed bundle toast in the
  egui wording. Three tests lock the flag spellings,
  the counts-only dump shape and the bundle members
  over a daily log, an unrelated file and a crash,
  owner-only. The i18n dotted pin moves to 7369 for
  the four filename literal sites in the new module,
  checked pin and catalog counts unchanged. Gate on
  the lane box (folk-bugbundle42, shining-gull-96856,
  rust large aarch64, https clone reset to `56e2961`
  plus the lane patch with sha256
  dbd5e89495ab783990ffb6bc537b0494bb64e33809a390d46cfd1cfa23f5f674
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first runs caught the module
  inventory and the dotted filename allowance, the
  final tree re-gated on the same box): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 976 gpui-app tests passed in the
  default configuration (973 before, 3 new) and 1017
  with `headless-shots` (1014 before; 0 failed in
  both, 1 ignored capture with the feature, 2 ignored
  doc tests in both). No capture run: no painted
  surface stands, the flags answer on the first frame
  and settle as a toast. Still UNVERIFIED: the flags
  consumed live in a real window over a real account,
  the debug inspector and dev protocol (debug and
  test builds only in egui, no GPUI surface yet),
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 42 chat list lane (branch
  `feat/gpui-chatlist42` over batch 41 `56e2961`), the
  standing search query audited against the egui chat
  list. A narrowed list painted its rows plain: nothing
  on a row said why it matched, where the egui row marks
  the query's matches in the accent ink on the title and
  on the preview (`paint_highlighted`), case-folded and
  word by word in text order. The query now rides into
  the row paint beside the snapshot and both lines paint
  through one styled run with accent highlights only, no
  wash and no weight step, unlike the global search
  page; the typing and draft lines and the community
  parent line stay unmarked, the egui rule, and the
  parent div truncates the run as one line so a match
  cut off by the ellipsis does not paint. One test locks
  the marked ranges on the title and the preview, the
  resting and no-match rows, and a demo query surfacing
  its row by the preview. Gate once on the lane box
  (folk-chatlist41, workable-snake-43574, rust large
  aarch64, https clone reset to `56e2961` plus the lane
  patch with sha256
  9848a9ee8f1fef5969a36deb7549d9659a4e7bcf40a57d2ba47143f3440dd73a
  identical local and box before this entry, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 974 gpui-app tests
  passed in the default configuration (973 before, 1
  new) and 1015 with `headless-shots` (1014 before, 1
  new; 0 failed in both, 1 ignored capture with the
  feature, 2 ignored doc tests in both). The capture
  run painted 314 shots, every report line at
  `missing_tiles=0`. No i18n string changed, so the pins stand at 3074
  checked and 7365 dotted. Still UNVERIFIED: the marked
  row painted live in a real window (no standing shot
  carries a chat list query), the variable-height
  scroll and keyboard reveal over a long roster,
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 42 labels lane (branch `feat/gpui-labels42`
  over batch 41 `56e2961`), the own business profile
  editor overflow seeding audited against the egui
  form. One real defect settled: the profile draft
  seeded every website and category the profile
  carries, so a profile over the native caps painted
  a third website box and a fourth category chip
  whose edits the save delta silently dropped (the
  delta caps at two websites and three categories
  and re-appends the profile extras, so editing the
  third box or removing the fourth chip saved
  nothing and said nothing), where the egui form
  seeds only the shown boxes and chips and keeps the
  extras server-side. The draft now seeds at most
  `MAX_WEBSITES` websites and `MAX_CATEGORIES`
  categories, the shell delta reads the same category
  cap instead of its own literal, and one test locks
  the capped seeding. No i18n string changed, so the
  pins stand at 3074 checked and 7365 dotted. Gate
  on the lane box (folk-labels38,
  endless-salmon-74692, rust large aarch64, https
  clone reset to `56e2961` plus the lane patch with
  sha256
  af82b5aac809de2d65135db5d75a2a1fd6439c19e832a7d9144ddc3539d1f58f
  identical local and box before this entry, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean, 974
  gpui-app tests passed (973 before, 1 new; 0
  failed, 2 ignored doc tests). Still UNVERIFIED: a
  live own business profile carrying overflow
  websites or categories against a real account,
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 42 conversation lane (branch
  `feat/gpui-conv42`, base `56e2961`), auditing the
  conversation chrome against the egui pane. The
  drop surface stood half built: dropping files on
  the open chat staged them, but nothing painted
  while files hovered, and a channel the account
  cannot post to staged drops the egui
  `handle_drop` refuses. The overlay now stands in
  the egui anatomy whole over the conversation
  column: the accent wash at alpha 36, the accent
  border inset 12 pt at the small radius, and the
  centred drop hint at 20 pt in the primary ink,
  painted through the root group drag-over style
  so the trigger is files hovering anywhere in the
  window, the egui frame-input read, and at rest
  every rung is transparent. The gate is the egui
  `channel_composer_blocked` rule read from the
  channel record filed under the open chat: a
  follower, guest or not-yet-landed channel paints
  no overlay and takes no drop, an admin or owner
  channel and every other kind keep both. The
  unknown-business safety card from the same audit
  still waits: it reads the saved-contact forms
  the GPUI port does not carry yet, so painting it
  now would guess the saved standing. One test
  locks the gate across kinds and roles and the
  wash alpha, and the i18n pins move to 3075
  checked and 7366 dotted for the hint site. Gate
  on the lane box (folk-conv42, large-turtle-73827,
  rust large aarch64, https clone reset to
  `56e2961` plus the lane patch with sha256
  9f12c1a1af6839fa0c742b721fbcc748c827a648695ccef5d6f73f4d6aa20f73
  identical local and box before this entry,
  system link libraries, cmake and libdbus
  installed on the box, paused after): fmt
  `--all --check` clean on the final patch,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 974
  gpui-app tests passed in the default
  configuration (973 before, 1 new) and 1015 with
  `headless-shots` (1014 before, 1 new; 0 failed
  in both, 1 ignored capture with the feature, 2
  ignored doc tests in both). No capture run: no
  standing shot hovers files over the window.
  Still UNVERIFIED: the overlay painted live
  under a real OS file drag, the overlay under an
  overlay drawer (the egui wash covers the drawer
  zone, the column wash stops at the drawer), a
  live drop into a real account, the
  unknown-business safety card above,
  native-reference pixel pairs, GPU window paint
  and frame time, live QR pairing, Windows and
  macOS.
- Batch 42 media lane (branch `feat/gpui-media42` over
  batch 41 `56e2961`), auditing the gallery, viewer and
  download gates against the egui gallery menu. The
  channel standing was read off the gallery scope, so a
  channel post standing in the global gallery painted
  the outside-channel rows whole: its item menu and the
  viewer header offered Forward and Star, its Delete row
  painted for another member's post, and the selection
  forward carried it into the picker, where the egui
  menu gates every row against the message's own chat
  (channels carry no forward, star or delete-for-me,
  view-once is never forwarded or downloaded). The
  standing now rides the item itself, mapped from its
  own chat in the shell and the capture fixture alike,
  and one gate per action (`forward_eligible`,
  `star_eligible`, `download_eligible`,
  `delete_eligible`) backs the item menu rows, the
  viewer header and overflow, the selection forward and
  delete, and the item pick revalidation, so no door
  offers or fires what another hides. A selection with
  nothing forwardable in it and a gated pick whose item
  left or turned ineligible toast the media unavailable
  line instead of settling in silence, the selection
  delete's rule. The scope-wide channel flag on the
  gallery and viewer props retires with its last reader.
  One new test locks the gates and menu rows for a
  channel post, a view-once item and plain media; no
  i18n string changed, so the pins stand at 3074 checked
  and 7365 dotted. Gate on the lane box (folk-media38,
  becoming-badger-39497, rust large aarch64, https clone
  reset to `56e2961` plus the lane patch with sha256
  258d298ee63d257c2171399264bc38b1a919dbe60e5b13c5c08712eb4f10928b
  identical local and box before this entry, paused
  after; the first run caught three standing menu tests
  still naming the retired scope argument, fixed in the
  patch above): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with and
  without `headless-shots`, 974 gpui-app tests passed in
  the default configuration (973 before, 1 new) and 1015
  with `headless-shots` (1014 before, 1 new; 0 failed in
  both, 1 ignored capture with the feature, 2 ignored
  doc tests in both). No capture run: no standing shot
  opens a channel item in the global gallery. Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, live QR pairing, a live channel
  post in the global gallery against a real account,
  Windows and macOS.
- Batch 42 shell lane (branch `feat/gpui-shell42` over
  batch 41 `56e2961`), auditing the settings root panel
  and the Advanced order against the egui panel. The
  root carried Account, Storage and data, Custom theme
  and App lock rows the egui panel does not carry, split
  under a whatNext section label, with Advanced after
  Help instead of between Keyboard shortcuts and Help,
  and Advanced put Custom theme and App lock at its end
  where the egui page opens with them. The root now
  slices to the egui anatomy whole: one flat list in
  the egui order, Profile, Privacy, Chats,
  Notifications, Keyboard shortcuts, Advanced and Help
  and feedback, no section label, the Profile row
  opening the editor as the egui row does. Every
  retired door stays reachable at its page: Account
  drills from the foot of Privacy, Storage and data
  from the foot of Chats, and Custom theme and App
  lock from the head of Advanced, with the back step
  of each landing on the page that opened it, so the
  whatNext settings stay separate inside Advanced and
  no feature is dropped. Advanced now reads in the
  egui order whole: intro, Custom theme, App lock,
  language, renderer, render scale, frame rate,
  behavior, media quality and cache size. One anatomy
  test locks the root order, the retired root doors,
  the drill homes and the Advanced order, and the
  i18n pins move to 3078 checked and 7363 dotted for
  the Account and Storage door label sites over the
  retired root entry key literals. Gate on the lane
  box (folk-shell42, moral-monkfish-69358, rust large
  aarch64, https clone reset to `56e2961` plus the
  lane patch with sha256
  67868f3669ad2e0199c0635c1830ade3f1fa7bdc39b04f853497cda6428b4f5a
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean, 974 gpui-app tests passed (973 before, 1
  new; 0 failed, 2 ignored doc tests). Still
  UNVERIFIED: native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing, the
  Account and Storage doors against a real linked
  account, Windows and macOS.
- Batch 42 integration (the six lanes merged in
  order: bug bundle, chat list, labels, conversation,
  media, shell). Seam review settled one real defect:
  the bug bundle lane landed its diagnostics functions
  between the session summary doc and its function, so
  the doc now stands back on `bug_session_summary`.
  The rest stood clean: the first-frame diagnostics
  consume toasts beside the root drop group and the
  settings root slice without touching either, the
  chat list highlight marks the title and preview
  while the community parent line stays unmarked, and
  the gallery gates read the item's own channel
  standing for forward, star and delete while the
  conversation drop gate reads the open channel's
  post role, so an admin channel takes drops and
  still forwards nothing from its gallery. The i18n
  pins settle at 3079 checked and 7368 dotted, 1829
  central keys and 574 GPUI-only, the sum of the
  lane deltas over the batch 41 pins (bug bundle +4
  dotted, conversation +1 each, shell +4 checked and
  -2 dotted, the rest none, no catalog row added).
  Gate once on the integration box
  (folk-integration42, teaching-mammal-28813, rust
  large aarch64, https clone reset to the remote
  `gpui` head `56e2961` plus the integration patch
  with sha256
  c90e5c0a8bc11d3bf660f6401a8514d2441fa4e44176e3d477733fcaa8918b57
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 981 gpui-app tests
  passed in the default configuration and 1022 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). The capture run painted 314 shots, every
  report line at `missing_tiles=0`. Still
  UNVERIFIED: everything the lane entries above
  name, none of it re-proven by this gate, which
  proves the seams only; native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 43 bug bundle lane (branch
  `feat/gpui-bugbundle43` over batch 42 integration
  `d0f15b3`, the dev protocol batch 42 left unbuilt
  audited against the egui debug surface). The
  smallest real slice stood on the backend already
  here, so it landed whole: `--dev-protocol` now
  parses at launch, implies debug in the flag parse
  and in the structured-logging switch, and the
  shell polls `<data dir>/dev-protocol/request.json`
  at the egui 250 ms cadence, debug and test builds
  only and inert in release like the egui stubs.
  The channel answers the egui contract: response
  through a renamed temp file owner-only, request
  consumed, ids deduplicated, bad JSON answered
  under an empty id. State, surfaces, navigate,
  select_chat, search, archive, send_text,
  assert_state and export_bundle answer for real
  over the standing shell: navigate names are the
  surfaces list itself, landed through the same
  doors a tap uses and verified before answering,
  the archived, starred and labels pages on the
  search destination and the bug center as its
  overlay; search counts bodies over the loaded
  snapshot and returns the count alone; archive
  and send_text keep the egui demo-or-fake gate,
  send_text fake-live only, refused by name on a
  real linked account; behind the app lock every
  action refuses, counts included. The state dump
  gains the `dev_protocol` field it can now name
  truthfully and its surfaces list is the navigate
  vocabulary. Screenshot refuses by name: the
  pinned GPUI stack documents no live-window
  capture path, and no fixture render stands in
  for the window. Two tests lock the channel
  (answer, dedupe, consume, owner-only, bad JSON,
  error shape) and the shell actions (navigate
  landings and refusals, select, search, assert,
  demo archive closing the open pane, demo send
  and screenshot refusals, the lock refusal). No
  i18n string changed, so the pins stand at 3079
  checked and 7368 dotted, 1829 central keys and
  574 GPUI-only. Gate on the lane box
  (folk-bugbundle43, cheerful-shepherd-97395, rust
  large aarch64, https clone reset to `d0f15b3`
  plus the lane patch with sha256
  f00c2ce919bcaf31668516f68ba94773338954606b71f608cd804dffbfcde317
  identical local and box before this entry,
  system link libraries, cmake and libdbus
  installed on the box, paused after; the first
  runs caught the missing system libraries and a
  moved search page, the final tree re-gated on
  the same box): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 982
  gpui-app tests passed in the default
  configuration (981 before, 1 new) and 1024 with
  `headless-shots` (1022 before, 2 new; 0 failed
  in both, 1 ignored capture with the feature, 2
  ignored doc tests in both). No capture run: no
  painted surface stands, the channel answers
  files. Still UNVERIFIED: the channel polled
  live in a real window over a real account, the
  debug inspector (debug and test builds only in
  egui, no GPUI surface yet), the screenshot
  action above, native-reference pixel pairs, GPU
  window paint and frame time, live QR pairing,
  Windows and macOS.
- Batch 43 chat list lane (branch `feat/gpui-chatlist43`
  over batch 42 `d0f15b3`), the verified badge row and
  the community composite glyph audited against the egui
  chat list. The row painted no verified badge at all:
  the port model carried no verified fact and the live
  adapter dropped the envelope's asserted tier, where
  the egui row badges a direct chat only on the top
  tier, a channel on its server flag, and the Meta AI
  bot from its address. `Chat` now carries `verified`
  from those sources whole: the adapter files the
  certified name and asserted tier from each message
  envelope into the egui books (a name alone never
  badges, a later lower tier retracts, the tier folds
  across the saved-contact address forms with the lower
  tier winning a disagreement), a channel record badges
  its archived row, and the row paints the 14 pt WDS
  check disc in the badge fill 6 pt past the title ink,
  the title truncating into the width left, the egui
  row geometry. The demo Meta AI fixture badges through
  the same flag. The other recorded candidates stand
  blocked or settled: named group typing has no
  participant in the `TypingReceived` contract, so the
  name cannot be stated honestly, and the media preview
  label is text in the egui row, not a glyph, so no
  glyph stands owed. The community composite glyph
  stood offset up and left to clear the group circle,
  the egui construction; the owner overrode that offset
  on 12 Dec 2026, so the glyph now stands centered in
  its square exactly, origin `(side - glyph) / 2` on
  both axes at 0.46 of the side, whatever the circle
  overlaps. Pixel proof at the same 2880 by 1800 shell
  framing: before, the square stood at x183-275,
  y550-642 (center 229, 596) and the visible blue glyph
  at x192-230, y569-591 (center 211, 580, offset -18,
  -16 px); after, the square stands at the same bbox
  and the centered glyph is mostly covered by the
  circle, only a blue sliver at x208-214, y591-606
  showing, so the center stands proven by the geometry
  test (origin plus half the glyph size is half the
  side), not by the visible bbox the overlap cuts.
  Two new tests lock the tier rule end to end (name
  alone, low tier, top tier across a roster refresh,
  retraction, bot, archived channel, group member
  assertion badging only the direct row) and the glyph
  center; the row snapshot test locks the demo badge
  to the bot row. No i18n string changed, so the pins
  stand at 3079 checked and 7368 dotted. Gate on the
  lane box (folk-chatlist43, leading-feline-45753, rust
  large aarch64, https clone reset to `d0f15b3` plus
  the lane patch with sha256
  c4040c497610449c1959a2999de34b7b6c65642a8edba905f07a224753bed100
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 983 gpui-app tests
  passed in the default configuration (981 before, 2
  new) and 1024 with `headless-shots` (1022 before, 2
  new; 0 failed in both, 1 ignored capture with the
  feature, 2 ignored doc tests in both; the first full
  run caught the new tier test reading the channel row
  from the All filter that excludes channels, fixed to
  the Archived destination and re-proven targeted).
  The capture run painted 314 shots, every report line
  at `missing_tiles=0`. Still UNVERIFIED: the badge
  painted live in a real window over a real verified
  business, an assertion arriving under an address form
  the saved-contact book does not know, the
  conversation header badge (the model fact now stands
  for that lane), named group typing above,
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 43 labels lane (branch `feat/gpui-labels43`
  over batch 42 `d0f15b3`), the away and greeting
  message pages audited against the no-contract
  settlement the cart, order detail and catalog item
  editor already carry. They were the last business
  pages with no contract command that still painted
  as working: an enabled Save that refused only at
  the tap, and recipient list choices that settled
  in `apply` before the shell could answer, so the
  shell unavailable arm never ran and no picker ever
  stood behind Everyone except or Only send to. The
  pages now carry the shared business action
  availability: the automatic messages unavailable
  reason paints up front in the notice card, Save
  rests disabled until a caller answers available,
  and a list recipients pick hands back unsettled
  for the caller's picker, so the standing choice
  moves only once a picker confirms it and the shell
  names the unavailable reason at the tap meanwhile.
  The standing tests lock the save gate across
  availability and in-flight saves and the unsettled
  list picks beside the settled plain choices. The
  i18n pins move to 3080 checked and 7369 dotted for
  the shell availability lookup site, 1829 central
  keys and 574 GPUI-only unchanged. Gate on the lane
  box (folk-labels38, endless-salmon-74692, rust
  large aarch64, https clone reset to `d0f15b3` plus
  the lane patch with sha256
  28e134c5bdf7aeb5c396ed5cb4505d5828cf323b38b064d17cf3156e536d1634
  identical local and box before this entry, paused
  after): fmt `--all --check` clean after its one
  diff landed, clippy `-p gpui-app --all-targets -D
  warnings` clean with and without `headless-shots`,
  979 gpui-app tests passed in the default
  configuration with the two i18n pin assertions
  failing on the new lookup site, and the targeted
  rerun after the pin update passed all 42 business
  and i18n tests. Still UNVERIFIED: native-reference
  pixel pairs, GPU window paint and frame time, the
  away and greeting pages live in a real window, a
  real automatic message save and recipient picker
  against a contract command that does not stand
  yet, live QR pairing, Windows and macOS.
- Batch 43 conversation lane (branch
  `feat/gpui-conv43`, base `d0f15b3`), the
  unknown-business safety card batches 41 and 42 left
  waiting on a saved-contact port. The plumbing stood
  closer than the ledger feared: the live adapter
  already holds the identity book's saved-contacts
  report whole, canonical keys plus every alt form
  naming its person, so no mock and no new wire were
  needed. The standing now rides the chat itself
  (`Chat::saved`, stamped at construction and
  restamped whole when a report lands, read under the
  chat's own form or its canonical form, the egui
  read), the demo dataset labels its named direct
  partners saved except the demo business chat, the
  fake backend's saved-set rule, and the card stands
  in the egui seat at the top of the composer stack
  in the egui anatomy whole: the incoming-bubble
  ground at the panel radius, the 15 pt line, and the
  Block and Continue outline pills at 36 pt with
  their 18 pt marks, stacking under a 240 pt text
  floor on narrow panes. The trigger is the egui gate
  whole, direct, unsaved, unblocked, not dismissed
  and no outgoing in the loaded window, and only a
  Loaded business profile stands it; a candidate arms
  the fetch on chat open and after a drain rebuild,
  the port latching fetch and failure, so an unproven
  business never paints. Block is the direct toggle
  with no confirm and Continue latches the session
  dismissal, both guarded to the chat the card still
  stands over, and the dismissal set clears with the
  account. Three tests lock the gate across kinds
  and standings, the saved standing under either
  address form across a replacing report, and the
  card standing, dismissing and blocking only for
  its own chat. The i18n pins move to 3082 checked
  and 7371 dotted for the card line and pill sites.
  Gate on the lane box (folk-conv43,
  evolved-bobcat-36923, rust large aarch64, https
  clone reset to `d0f15b3` plus the lane patch with
  sha256
  4f387e92a232a271c57b8fc3c00bc820d851548f8c10c9e7ee6536ffc4c90a2c
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first runs caught fmt
  wraps and an unused mut the card shadow retired,
  the final tree re-gated whole on the same box):
  fmt `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 983 gpui-app tests passed in the
  default configuration (981 before, 2 new) and 1025
  with `headless-shots` (1022 before, 3 new; 0
  failed in both, 1 ignored capture with the
  feature, 2 ignored doc tests in both). No capture
  run: no standing shot opens an unknown business
  without a reply. Still UNVERIFIED: the card
  painted live in a real window over a real unknown
  business, a live Block from the card against a
  real account, keyboard focus on the pills (the
  blocked strip's standing gap, no focus stop
  registers for either), native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 43 media lane (branch `feat/gpui-media43` over
  batch 42 `d0f15b3`), auditing the gallery, viewer,
  download, channel, community and status surfaces
  against the egui panels. The status receipt gate,
  viewer run, channel row and header menus, community
  join guard and gallery gates stood at parity. One
  real defect family settled in the channel
  confirmations: the block and unblock titles filled
  the channel name into the placeholder-free row
  labels, so the name dropped and the sheet painted
  the confirm label twice ("Block channel" over
  "Block channel"), and the post deletion title
  painted its label twice the same way. The titles
  now name their target in the catalog's own words:
  the named block and unblock rows the contact block
  confirmation reads, and the delete message question
  over the delete label, in both locales. The
  standing confirmation test grows the three titles
  and labels in English and Indonesian; no i18n
  string changed and the lookup sites swap keys one
  for one, so the pins stand at 3079 checked and
  7368 dotted. Gate on the lane box (folk-media43,
  united-spaniel-32490, rust large aarch64, https
  clone reset to `d0f15b3` plus the lane patch with
  sha256
  061efaec154f2a907278cba6f0882729e9a6e0962a9c94f18cc09d35c5325dad
  identical local and box before this entry, system
  link libraries and cmake installed on the box,
  paused after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 981 gpui-app tests
  passed in the default configuration and 1022 with
  `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). No capture run: no standing shot opens a
  channel block confirmation. Still UNVERIFIED:
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, a live channel block
  or post deletion against a real account, Windows
  and macOS.
- Batch 43 shell lane (branch `feat/gpui-shell43` over
  batch 42 `d0f15b3`), auditing the settings shell and
  navigation against the egui panel. Privacy, Chats and
  Notifications stood at parity; the Keyboard shortcuts
  destination did not. The root row drilled into a
  shortcuts page the egui panel does not carry, where
  the egui row opens the modal dialog directly, and the
  dialog the kebab opened painted one column of single
  chord chips under an X close at 560 pt, with no Calls
  heading and labels from a shell table that named
  several chords differently from the egui table. The
  row now opens the dialog itself, the page and its
  duplicate shortcut table retire, and the dialog
  slices to the egui anatomy whole in the settings
  module: the card capped at 880 by 640 inside the
  window margins, label and key-cap rows in two
  columns at a 720 pt body and one below it, dealt
  row-major, the Calls rows under their own heading,
  one chip per chord part stacking under long labels,
  and one green OK pill at the bottom right as the
  dialog's one focus stop. The rows render from the
  platform registry the bindings answer, with the egui
  label keys, so the dialog cannot promise a chord the
  app does not honor; the shell label table retires
  with the page table. The standing shot paints the
  dialog at the desktop framing instead of the retired
  page at panel width. The root anatomy and dialog
  geometry tests lock the row actions, the card cap,
  the column rule and the chip stacking, and the i18n
  pins move to 3026 checked and 7315 dotted for the
  53 duplicate and page key sites retiring over the
  dialog title, Calls and OK sites. Gate on the lane
  box (folk-shell43, faithful-oyster-92054, rust large
  aarch64, https clone reset to `d0f15b3` plus the lane
  patch with sha256
  d227e4e3f457c17009ef5d532f82e2b6ffa4d7e8b576938182b5d01f36ca514b
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first capture run caught the
  standing shot list still naming the retired page
  slug, fixed in the patch above and the capture
  re-run on the same box): fmt `--all --check` clean,
  clippy `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 981 gpui-app
  tests passed in the default configuration and 1022
  with `headless-shots` (0 failed in both; 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). The capture run painted 314 shots, every
  report line at `missing_tiles=0`, the shortcuts
  dialog in both schemes and both locales among them.
  Still
  UNVERIFIED: native-reference pixel pairs, GPU
  window paint and frame time, the dialog under a
  real window resize, live QR pairing, Windows and
  macOS.
- Batch 43 integration (the six lanes merged in
  order: bug bundle, chat list, labels, conversation,
  media, shell). Seam review settled no real defect:
  the dev-protocol poll timer, the safety card arm
  and answer paths, the automatic-message
  availability construction and the shortcuts dialog
  stand beside each other in the shell without
  touching, the verified stamp the chat list lane
  files from the envelope tier and the saved stamp
  the conversation lane reads for its safety card
  ride the same chat record from separate books (a
  certified name never marks a chat saved, a saved
  contact never badges), and the live adapter folds
  the tier across the saved-contact address forms
  while the saved set replaces whole, so neither
  stamp retracts the other. The community glyph
  center the owner ordered on 12 Dec 2026 stands
  unregressed through the merges: before, the
  visible blue glyph sat at center 211, 580 against
  its square at center 229, 596, offset -18, -16 px;
  after, the glyph origin is `(side - glyph) / 2`
  on both axes, so origin plus half the glyph size
  is half the side and the glyph center is the
  square center by geometry, the circle overlap
  cutting only the visible sliver. The i18n pins
  settle at 3030 checked and 7319 dotted, 1829
  central keys and 574 GPUI-only, the sum of the
  lane deltas over the batch 42 pins (labels +1
  each, conversation +3 each, shell -53 each, the
  rest none, no catalog row added). Gate once on
  the integration box (folk-integration43,
  firm-penguin-29920, rust large aarch64, https
  clone reset to `d0f15b3` plus the integration
  patch with sha256
  fb800329d95cc57a748d9f4823bbb106209bc65634f502e3fb96a62c8c7e2d02
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 986 gpui-app
  tests passed in the default configuration and
  1029 with `headless-shots` (0 failed in both; 1
  ignored capture with the feature, 2 ignored doc
  tests in both). The capture run painted 314
  shots, every report line at `missing_tiles=0`.
  Still UNVERIFIED: everything the lane entries
  above name, none of it re-proven by this gate,
  which proves the seams only; native-reference
  pixel pairs, GPU window paint and frame time,
  live QR pairing, Windows and macOS.
- Batch 44 bug bundle lane (branch
  `feat/gpui-bugbundle44` over batch 43 integration
  `724dada`, the debug inspector batches 40 to 43 left
  unbuilt audited against the egui debug surface). The
  smallest real slice stood on the data already here,
  so it landed whole: while `--debug` stands on a debug
  or test build the shell paints the egui debug banner
  in flow over the body at its 30 pt, dot, wording and
  doors, pushing the body down instead of covering it,
  and the Inspector door opens the inspector screen
  under the banner and under every deferred overlay,
  Escape peeling it last. The screen names the
  connection (demo, or live with its status) and lists
  the live log ring the launch tracing already feeds,
  newest first under the egui honest count, capped at
  a hundred lines in the egui line shape, behind the
  five egui severity choices; an empty match says so.
  The banner export answers the one-click rule the
  launch flag already answers, no dialog and no
  bodies, with the egui toast wording. The dev
  protocol gains the `debug` navigate name the egui
  catalog carries, turning debug mode on with it, the
  state dump names the inspector screen while it
  stands, and landing another surface leaves it. A
  release build paints neither banner nor inspector
  whatever the flag says, the egui stub rule, and the
  persisted Advanced logging choice alone stands no
  banner. One new test locks the log lines (filter,
  cap, honest heading, empty state, severity labels);
  the dev-protocol shell test now also lands the
  inspector, reads its screen name and leaves it. No
  i18n string changed, so the pins stand at 3030
  checked and 7319 dotted, 1829 central keys and 574
  GPUI-only. Gate on the lane box (folk-bugbundle44,
  stirring-bullfrog-76559, rust large aarch64, https
  clone reset to `724dada` plus the lane patch with
  sha256
  ee1a50a369972f1e331040ae46a5ce0c7efe81c01637e7e0351f1754e1de127f
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first runs caught the
  formatting and the missing system libraries, the
  final tree re-gated on the same box): fmt `--all
  --check` clean, clippy `-p gpui-app --all-targets
  -D warnings` clean with and without
  `headless-shots`, 987 gpui-app tests passed in the
  default configuration (986 before, 1 new) and 1030
  with `headless-shots` (1029 before, 1 new; 0 failed
  in both, 1 ignored capture with the feature, 2
  ignored doc tests in both). No capture run: the
  banner and inspector stand only under `--debug`,
  which no standing shot arms. Still UNVERIFIED: the
  banner and inspector painted live in a real window
  over a real account, the trace sections, reveal
  bodies toggle, motion line, log substring filter,
  performance overlay and export dialog (this shell
  keeps no trace ring, bodies or animation counter
  to feed them), the screenshot dev action,
  native-reference pixel pairs, GPU window paint and
  frame time, live QR pairing, Windows and macOS.
- Batch 44 chat list lane (branch
  `feat/gpui-chatlist44` over batch 43 `724dada`),
  the self chat row audited against the egui chat
  list. The row painted the self chat as an ordinary
  contact: the stored title alone and a person
  initial in a tint pair, where the egui row paints
  the own name with the localized "(You)" suffix
  and the silhouette in the neutral gray pair, and
  an archived channel row likewise wore a person
  initial instead of the channel glyph. `Chat` now
  carries `own` from the egui address rule whole:
  the live adapter stamps a direct chat addressed
  to the account itself under either form, phone
  JID or LID with the device part ignored, at
  roster upsert, at the message seat and at the
  message-yourself filing, and restamps every filed
  row when the own-profile read-back lands, so a
  roster filed before it gains the standing and an
  account change retracts it. Nothing is guessed
  from a display name before the read-back, so a
  contact saved under the account's own name never
  becomes the self chat. The row title is the known
  profile name plus the suffix, the stored title
  plus the suffix when no name stands, and the
  settings placeholder "You" never doubles into
  "You (You)"; the stored chat is never renamed.
  The avatar dispatch now reads the egui order
  whole in the row and in `AvatarKind::for_chat`:
  Meta AI, group, channel, own, person, a delivered
  photo still winning over every default form, so
  the conversation header avatar follows the same
  dispatch while its title stays that lane's. The
  community composite glyph center the owner
  ordered on 12 Dec 2026 is untouched. Two new
  tests lock the stamp end to end (no read-back no
  guess, phone and LID forms restamp, same-name
  contact stays a contact, device seat stamps,
  account change retracts) and the row title in
  both locales over the profile name, placeholder
  and number bases; the avatar dispatch test grows
  the channel and own kinds. The i18n pins move to
  3031 checked and 7320 dotted for the suffix title
  site, no catalog row added. Gate on the lane box
  (folk-chatlist44, helpful-mako-00131, rust large
  aarch64, https clone reset to `724dada` plus the
  lane patch with sha256
  e6700481f5cbf1b5e5bc99bd7097bf7969bb63921ffcd3191f58318f7284cd5e
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first test run failed to
  link on the missing xcb and xkbcommon-x11
  libraries, installed before the rerun): fmt
  `--all --check` clean after its two diffs landed,
  clippy `-p gpui-app --all-targets -D warnings`
  clean with and without `headless-shots`, 988
  gpui-app tests passed in the default
  configuration (986 before, 2 new) and 1031 with
  `headless-shots` (1029 before, 2 new; 0 failed in
  both, 1 ignored capture with the feature, 2
  ignored doc tests in both). The capture run
  painted 314 shots, every report line at
  `missing_tiles=0`. Still
  UNVERIFIED: the self row painted live in a real
  window over a real account, the row before the
  own-profile read-back lands (the egui name-match
  fallback has no honest GPUI input yet, the
  profile name standing as a placeholder until the
  read-back), the conversation header and dock
  "(You)" title above, native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 44 labels lane (branch `feat/gpui-labels44`
  over batch 43 `724dada`), the own business profile
  categories audited against the egui editor. The
  kept chips could only leave: the draft claimed the
  protocol offers no category directory to a linked
  device, so nothing could join, and an empty draft
  painted "No more categories to add" whether or not
  a directory stood behind it, where the egui editor
  fetches the directory and offers its remaining
  categories as outlined chips under the kept filled
  chips, three at most. The directory the port
  already fetches now rides the props with its
  loading, failed and landed standings: under the
  cap the offered names paint as outlined chips a
  tap adds to the draft (kept names leave the row, a
  repeated directory name offers once, the fourth
  refuses), an unlanded directory paints its loading
  rows or its failure with the retry the shell
  re-asks through the port, and the empty line
  paints only once a landed directory has nothing
  left to offer. The save delta already mapped a
  kept name to its directory id and re-appended the
  over-cap extras, so an added category saves
  through the standing path unchanged. One test
  locks the offered row, the cap, the remove and
  re-offer, and the retry handing back to the
  caller. The i18n pins move to 3031 checked and
  7320 dotted for the retry lookup site, 1829
  central keys and 574 GPUI-only unchanged. Gate on
  the lane box (folk-labels38,
  endless-salmon-74692, rust large aarch64, https
  clone reset to `724dada` plus the lane patch with
  sha256
  5457fc3e4f8edda6ad7909a390d7f80dc58aeff8abd716b12587a234552d3d9a
  identical local and box before this entry, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 987 gpui-app tests
  passed in the default configuration (986 before,
  1 new) and 1030 with `headless-shots` (1029
  before, 1 new; 0 failed in both, 1 ignored
  capture with the feature, 2 ignored doc tests in
  both). No capture run: no standing shot opens the
  own profile editor over a landed directory. Still
  UNVERIFIED: native-reference pixel pairs, GPU
  window paint and frame time, adding a category
  live in a real window against a real account, a
  directory carrying two categories under one name
  (the offered row names it once and the delta
  takes the first id), live QR pairing, Windows
  and macOS.
- Batch 44 conversation lane (branch
  `feat/gpui-conv44`, base `724dada`), auditing the
  conversation header, composer and stream against
  the egui pane. The safety card and blocked strip
  stood at parity but for their standing keyboard
  focus gap; the header did not. The chat list has
  badged a verified name since batch 43 from the
  chat record's own standing, and the egui header
  badges from that same book, but the GPUI header
  title painted the name alone, so a verified
  business, channel or the Meta AI bot lost its
  badge the moment its conversation opened. The
  badge now stands beside the header title in the
  egui seat whole: a 16 pt seat 4 pt past the title
  ink, the WDS verified glyph at 15 pt in the badge
  fill, gated on the chat record's verified standing
  alone, so a certified business name never badges
  and retracting the standing takes it down. The
  identity column takes the width the actions leave
  and the title and presence lines truncate into it,
  the egui ellipsize rule, so a long name never
  paints through the badge or the action buttons.
  One test locks the gate across kinds and standings
  and the demo bot's badge. No i18n lookup site
  changed, so the pins stand at 3030 checked and
  7319 dotted, recounted by the pin tests in the
  gate below. Gate on the lane box (folk-conv44,
  helped-parakeet-02806, rust large aarch64, https
  clone reset to `724dada` plus the lane patch with
  sha256
  2481d9b26305889aad01e39f2b8dad8510aaec00cfffc2aa21b272cc6c8a0014
  identical local and box before this entry, system
  link libraries, cmake, libdbus and libudev
  installed on the box, paused after; the first runs
  caught two fmt wraps and the missing libudev, the
  final tree re-gated whole on the same box): fmt
  `--all --check` clean, clippy `-p gpui-app
  --all-targets -D warnings` clean with and without
  `headless-shots`, 987 gpui-app tests passed in the
  default configuration (986 before, 1 new) and 1030
  with `headless-shots` (1029 before, 1 new; 0
  failed in both, 1 ignored capture with the
  feature, 2 ignored doc tests in both). The capture
  run painted 314 shots, every report line
  at `missing_tiles=0`, and the latex-math shot,
  which opens the demo Meta AI chat, carries the
  badge in its header: badge-fill pixels
  (33, 192, 99) at x 270 to 294, y 35 to 60 in the
  dark desktop PNG at twice logical size, beside
  the title ink. Still UNVERIFIED: the badge over a
  live verified business or channel in a real
  window, keyboard focus on the blocked strip and
  safety card pills (no focus stop registers for
  either, the standing gap), native-reference pixel
  pairs, GPU window paint and frame time, live QR
  pairing, Windows and macOS.
- Batch 44 media lane (branch `feat/gpui-media44` over
  batch 43 `724dada`), auditing the gallery, viewer,
  download, channel, community and status surfaces
  against the egui panels. The status receipt gate,
  viewer run, channel row and header menus, community
  join guard and gallery gates stood at parity. One
  real defect family settled in the gallery item menu
  picks: Show in chat merely opened the item's chat
  wherever the stream last stood, where the egui
  gallery locate scrolls to the message and highlights
  it, so the pick now lands through the same jump
  every locate surface uses, revealed with the locate
  wash, a locked chat still meeting its gate first.
  A Show in chat or Copy link pick whose item left, or
  whose link went with it, settled in silence; both
  now toast the media unavailable line, the gated
  rows' rule. One new headless test locks the landing
  on the item's own message and the stale and linkless
  pick toasts; no i18n string changed, so the pins
  stand at 3030 checked and 7319 dotted. Gate on the
  lane box (folk-media44, top-sheepdog-84995, rust
  large aarch64, https clone reset to `724dada` plus
  the lane patch with sha256
  df847b58d0c5b598bfaafd9dccf9c55d40e0c48fdacdc3d108f3f55286a5a203
  identical local and box before this entry, system
  link libraries, cmake and libdbus installed on the
  box, paused after; the first runs caught the missing
  system libraries, the final tree re-gated whole on
  the same box): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 986 gpui-app tests
  passed in the default configuration and 1030 with
  `headless-shots` (1029 before, 1 new; 0 failed in
  both, 1 ignored capture with the feature, 2 ignored
  doc tests in both). No capture run: no standing shot
  picks Show in chat from the gallery item menu. Still
  UNVERIFIED: native-reference pixel pairs, GPU window
  paint and frame time, live QR pairing, the landing
  over a real account's long history, Windows and
  macOS.
- Batch 44 shell lane (branch `feat/gpui-shell44` over
  batch 43 integration `724dada`), auditing the settings
  shell and navigation against the egui panel. Privacy,
  Chats, Notifications, Advanced and the rail stood at
  parity; the Theme destination did not. The Chats theme
  row drilled into a theme page the egui panel does not
  carry, where the egui row opens the native theme
  chooser dialog directly, and a radio tap on the page
  committed and persisted at once, with no staged pick
  to discard. The row now opens the dialog itself, the
  page and its route retire, and the dialog slices to
  the egui anatomy whole in the settings module: the
  card at 272 pt of content inside the 24 pt frame,
  yielding on a narrow window, the title over Light,
  Dark and System default radios in the native order,
  and Cancel as the quiet outline beside the accent OK
  pill. The pick stages in the dialog, the egui
  `theme_dialog_pick`: a radio or an arrow key stages
  it, Cancel, Escape and a backdrop press discard it
  whole, and only OK commits through the standing
  settings sync, an unchanged pick persisting nothing.
  The trap walks the three radios, Cancel and OK,
  starting on the staged radio, and the dialog stands
  modal against the shortcut chords. The theme door
  lands on the Chats page its row lives on with the
  dialog open, so no surface routes to a theme page.
  The standing shot paints the dialog at the desktop
  framing instead of the retired page at panel width.
  The chats anatomy test locks the row action, the
  unsettled dialog ask and the card width, a headless
  shell test locks the staged pick across Cancel and
  OK and the door landing, and the i18n pins move to
  3032 checked and 7321 dotted for the dialog title,
  Cancel and OK label sites over the retired page
  title key site. Gate on the lane box (folk-shell43,
  faithful-oyster-92054, rust large aarch64, https
  clone reset to `724dada` plus the lane patch with
  sha256 27817afb181f4a878916acd230061ee2a47d7167d892c65d6323bd32fff8602e identical local and box before this
  entry, system link libraries, cmake and libdbus
  already on the box, paused after; the first runs
  caught fmt wraps, a stray anatomy assert and the
  pin move, the final tree re-gated whole on the same
  box): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 986 gpui-app tests
  passed in the default configuration and 1030 with
  `headless-shots` (1029 before, 1 new; 0 failed in
  both, 1 ignored capture with the feature, 2 ignored
  doc tests in both). The capture run painted 314
  shots, every report line at `missing_tiles=0`, the
  theme dialog in both schemes and both locales among
  them. Still UNVERIFIED: native-reference pixel
  pairs, GPU window paint and frame time, the dialog
  under a real window resize, live QR pairing, Windows
  and macOS.
- Batch 44 integration (the six lanes merged in
  order: bug bundle, chat list, labels, conversation,
  media, shell). One real seam defect settled in the
  parity ledger itself: the shell merge interleaved
  the media and shell entries where their gate lines
  read alike, truncating the media entry mid-sentence
  and standing its tail inside the shell entry; both
  entries stand whole again in merge order, 333 lines
  the sum of the six lane entries, no duplicate. The
  code seams stand clean: the debug banner and
  inspector, the theme chooser dialog, the category
  directory and the gallery show-in-chat locate stand
  beside each other in the shell without touching,
  the dialog and every deferred overlay peeling
  Escape before the inspector body screen, the own
  stamp the chat list lane files from the own
  addresses and the verified stamp the conversation
  header badges from ride the same chat record from
  separate books (a self chat never badges from its
  own standing, a verified chat never wears the own
  avatar), and the avatar dispatch order (Meta AI,
  group, channel, own, person) reads the same in the
  row and the header facade. The community glyph
  center the owner ordered on 12 Dec 2026 stands
  unregressed: no lane touched the rail, and the
  glyph origin stays `(side - glyph) / 2` on both
  axes. The i18n pins settle at 3034 checked and
  7323 dotted, 1829 central keys and 574 GPUI-only,
  the sum of the lane deltas over the batch 43 pins
  (chat list +1 each, labels +1 each, shell +2 each,
  the rest none, no catalog row added). Gate once on
  the integration box (folk-integration44,
  talented-treefrog-01772, rust large aarch64, https
  clone reset to `724dada` plus the integration
  patch with sha256
  9aa79aa9828ad0c5c5787ab59fb7d0ac2948360c16fb87163f2db06e81502e87
  identical local and box, system link libraries,
  cmake and libdbus installed on the box, paused
  after): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean
  with and without `headless-shots`, 991 gpui-app
  tests passed in the default configuration and
  1036 with `headless-shots` (0 failed in both; 1
  ignored capture with the feature, 2 ignored doc
  tests in both). The capture run painted 314
  shots, every report line at `missing_tiles=0`.
  Still UNVERIFIED: everything the lane entries
  above name, none of it re-proven by this gate,
  which proves the seams only; native-reference
  pixel pairs, GPU window paint and frame time,
  live QR pairing, Windows and macOS.
- Batch 45 conversation lane (branch
  `feat/gpui-conv45`, base `9147cbf`), the two
  candidates batches 43 and 44 left standing, both
  settled whole. The blocked strip and safety card
  pills were pointer-only: no focus stop registered
  for the Unblock, Block or Continue pill, so a
  keyboard user could read the strip and card but
  never answer them. The three pills now carry the
  selection-bar focus pattern whole: stable stop ids
  the elements stamp, registry entries only while
  the strip or card paints over the open chat (and
  only while the conversation pane itself paints),
  tabbing after the stream stop and any selection
  picks and before the composer, the focus ring on
  the pill under the ring, and Enter or Space
  answering through the same guarded dispatch the
  pointer makes, so a stale ring after a chat switch
  still answers nothing and a pill never fires
  behind an overlay or out of a text field. The self
  chat title the chat list lane landed in batch 44
  stopped at the row: the conversation header and
  the info dock painted the stored title alone, so
  the "(You)" suffix dropped the moment the self
  chat opened. The row title rule is now the one
  shared `display_title`, the egui
  `display_chat_title` over `self_chat_title`, and
  the header identity (paint and accessible name),
  the dock identity block in both the standing and
  virtualized roots, and the dock block and report
  row names all read it with the own profile name
  the shell hands both surfaces; the stored chat is
  never renamed and the placeholder default still
  never doubles. The dock identity avatar also takes
  the shared `AvatarKind::for_chat` dispatch the row
  and header already read (Meta AI, group, channel,
  own, person) instead of its group-or-person pair,
  so a self, channel or bot dock wears its own form.
  Two new tests lock the pill stop mapping and the
  registry walk (painted order before the composer,
  no stop without the strip or card, no stop while
  the pane does not paint); the shared title rule
  stays locked by the batch 44 row test it moved
  from. The i18n pins move to 3037 checked and 7326
  dotted for the three pill registry label sites, no
  catalog row added. Gate on the lane box
  (folk-conv45, improved-raven-56021, rust large
  aarch64, https clone reset to `9147cbf` plus the
  lane patch with sha256
  51ff0e12b8d9d09f20bea401d9fe3a32a557d7a66622d3e1928564e7754a5a3f
  identical local and box before this entry, system
  link libraries, cmake, libdbus and libudev
  installed on the box, paused after; the first runs
  caught fmt wraps and the missing fontconfig
  libraries, the final tree re-gated whole on the
  same box): fmt `--all --check` clean, clippy
  `-p gpui-app --all-targets -D warnings` clean with
  and without `headless-shots`, 993 gpui-app tests
  passed in the default configuration (991 before,
  2 new) and 1038 with `headless-shots` (1036
  before, 2 new; 0 failed in both, 1 ignored capture
  with the feature, 2 ignored doc tests in both).
  No capture run: no standing shot opens a blocked
  chat, the safety card or the self chat. Still
  UNVERIFIED: the pills and the self title painted
  live in a real window over a real account, a live
  keyboard Unblock, Block or Continue against a real
  blocked or unknown-business chat, the self title
  before the own-profile read-back lands (the egui
  name-match fallback still has no honest GPUI
  input), native-reference pixel pairs, GPU window
  paint and frame time, live QR pairing, Windows
  and macOS.
