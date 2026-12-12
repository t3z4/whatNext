# GPUI rewrite plan

Branch `gpui` only. Backend, core, and store stay. The egui app crate
is replaced surface by surface behind the same state contracts, so no
surface ships until it matches the native reference at pixel level.

## Order

State at batch 30 (the batch log in `PARITY.md` is the record;
nothing below is a 1:1 verdict, which still needs the native
screenshot pair and a real GPU window per surface):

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
   calls, settings split between WhatsApp native and whatNext
   own pages including the Advanced page, custom theme, app
   lock, location picker, media gallery and viewer, search).
   No generic stand-in remains.
6. Platform: coded (tray, notifications, camera, video, drag
   and drop, file picker, update flow); per-platform proof on
   Windows and macOS is still owed.
7. Proof: 314 headless shots stand in the ledger with no
   native pair yet; frame time, memory, startup, idle CPU, and
   scroll benchmarks on a real GPU window against the egui
   build are still owed, as is live QR pairing.

## Rules

- Slicing is 1:1 WhatsApp native. GPUI styling reads like Tailwind,
  so padding, margin, gap, radius, and color sit on the element and
  stay exact.
- No fake data, no placeholder as final, critical states complete.
- Docs change in the same commit as behaviour.
- Nothing merges to staging or main without an explicit order.
