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
  window, backend wiring to core/store, removing dead-code allowance.
- Batch 5 (11 commits): shell deep wiring, icons/a11y/i18n in lists,
  surfaces unified on theme, search, calls. Gate: 264 tests.
- Batch 6 (11 commits): status, channels, communities, new chat
  deep surfaces, shell routes them with text fields. Gate: 345
  tests, clippy clean after one question-mark fix.
- Screenshot attempt: release binary under Xvfb on the worker box
  paints black (no GPU paint headless). Screenshot parity still
  needs a real GPU window or the headless GPUI test renderer.
- Batch 7 (in progress): crate moved from experiments/gpui-spike to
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
