# GPUI rewrite plan

Branch `gpui` only. Backend, core, and store stay. The egui app crate
is replaced surface by surface behind the same state contracts, so no
surface ships until it passes the adopted anatomy gate against the
native reference (see FINAL-AUDIT.md phase 3) with its backing proven.

## Order

State at batch 154 (the batch log in `PARITY.md` is the record;
checked parity stands at 94/110 on anatomy plus backing, and the
sixteen open items and their closing evidence stand in
`FINAL-AUDIT.md`):

1. Shell: coded (rail 64, chat list 440, conversation, drawer
   push layout, mobile single pane at true 9:16, light and dark
   WDS tokens), headless-shot proven.
2. Composer: coded (multiline editing, selection, clipboard,
   undo, grapheme, emoji, mentions, formatting, IME marked
   text, RTL and bidi, locale labels). Device IME behaviour
   stays UNVERIFIED.
3. Virtualization: conversation and chat list virtualize, and
   the fixed height secondary lists and the mixed chrome lists
   (status feed, communities, business pages, media gallery,
   drawer member root) virtualize past forty rows, and the
   standing paint below that line keys its scroll on the
   same list identity (drawer chat and sub-page, community,
   gallery scope, tab or query, business page and browsed
   business chat, label), so another list opens at the top
   at any count; 10,000 row bench numbers for
   both the GPUI and egui sides stand in `PARITY.md` with the
   headless limits named.
4. Primitives: coded (menu, dialog, combobox, slider, tooltip,
   toast, context menu, popover) with keyboard and focus
   behaviour; menu containers stamp their role and the corner
   radius slider drags for real.
5. Surfaces: coded deep modules (status, channels, communities,
   calls, settings split between WhatsApp native and WhatNext
   own pages including the Advanced page, custom theme, app
   lock, location picker, media gallery and viewer, search).
   No generic stand-in remains.
6. Platform: coded (tray, notifications, camera, video, drag
   and drop, file picker, update flow); per-platform proof on
   Windows and macOS is still owed.
7. Proof: anatomy pairs stand behind the 94 checked items and
   live QR pairing is proven in the ledger (193 chat roster,
   receipts on the wire, archive restart seed). Still owed:
   frame time, memory, startup, idle CPU, and scroll proof on a
   real GPU window, the device sitting in `DEVICE-TEST.md`, the
   remaining native frames in `OWNER-CAPTURE.md`, and the
   contract and asset gaps named in `FINAL-AUDIT.md`.

## Rules

- Slicing is 1:1 WhatsApp native. GPUI styling reads like Tailwind,
  so padding, margin, gap, radius, and color sit on the element and
  stay exact.
- No fake data, no placeholder as final, critical states complete.
- Docs change in the same commit as behaviour.
- Nothing merges to staging or main without an explicit order.
