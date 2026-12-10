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
  paints black (no GPU paint headless). Screenshot parity still
  needs a real GPU window or the headless GPUI test renderer.
- Batch 7 (in progress): crate moved from experiments/gpui-spike to
  crates/gpui as workspace member `gpui-app` (not a default member,
  binary `whatNext-gpui`, workspace version and metadata). The crate
  restates the safety lints instead of inheriting the workspace
  table until its giant render functions ratchet under the clippy
  thresholds; that ratchet is tracked here as open work.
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
  (the shell still renders DemoBackend; swapping it to
  LiveBackend is the next lane). Settings fields that are local
  app preference (theme, notifications, enter to send, keep
  archived, notification preview) have no wire command and stay
  in the adapter cache for the shell to persist.
