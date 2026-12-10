# GPUI parity ledger

Method: batches of 10 to 20 commits queue on branch `gpui`, pause,
merge the batch into `gpui`, then continue. No stop until every
surface below is rewritten, verified, and screenshot matched.
Main and staging are never touched. PR #624 stays draft.

## Surfaces

- [ ] Shell rail 64, chat list 440, drawer push, mobile 9:16
- [ ] Chat list search, filters, archive, row menu, kebab, new chat
- [ ] Conversation bubbles text media album voice poll event system
- [ ] Composer multiline IME emoji mentions formatting recording
- [ ] Attach menu, emoji sticker gif picker, doc preview, location
- [ ] Contact group channel community info dock and subpages
- [ ] Status list, viewer, text status, status composer sheets
- [ ] Channels followed owned, directory, channel admin
- [ ] Communities list, create, join, community view
- [ ] Calls list, dialpad, favorites, link join send, call overlay
- [ ] Settings profile privacy chats notifications appearance help
- [ ] Custom theme, app lock rotary PIN, advanced, shortcuts, about
- [ ] Search in chat, global search, starred, labels, blocked
- [ ] Media gallery viewer, profile gallery, business catalog hours
- [ ] Connect QR passkey account menu, crash, bug center, update
- [ ] Tray, notifications, deep link, autostart, desktop install

## Primitives

- [ ] Menu, context menu, popover, dialog, combobox, slider
- [ ] Toast, tooltip, switch, checkbox, radio, text field
- [ ] Virtual list variable height, scroll anchor, overscan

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
  timezone offset for clock labels (live labels read UTC),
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
