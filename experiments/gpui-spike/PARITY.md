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
