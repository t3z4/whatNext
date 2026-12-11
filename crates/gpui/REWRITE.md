# GPUI rewrite plan

Branch `gpui` only. Backend, core, and store stay. The egui app crate
is replaced surface by surface behind the same state contracts, so no
surface ships until it matches the native reference at pixel level.

## Order

1. Shell: rail 64, chat list 440, conversation, drawer push layout,
   mobile single pane at true 9:16, light and dark WDS tokens.
2. Composer: multiline editing, selection, clipboard, undo, grapheme,
   emoji, mentions, formatting, IME marked text, RTL and bidi,
   accessibility text runs. This is the highest risk surface.
3. Virtualization: 10,000 chats and variable height bubbles with
   media, replies, reactions, and scroll anchoring.
4. Primitives: menu, dialog, combobox, slider, tooltip, toast,
   context menu, popover, each with keyboard and focus behaviour.
5. Surfaces: status, channels, communities, calls, settings split
   between WhatsApp native and whatNext own pages, custom theme,
   app lock, location picker, media gallery and viewer, search.
6. Platform: tray, notifications, camera, video, drag and drop,
   file picker, update flow, verified per platform.
7. Proof: screenshot parity pairs per surface, frame time, memory,
   startup, idle CPU, and scroll benchmarks against the egui build.
   Batch 30 proof stands at 314 headless shots with no native
   pair yet, the fixed height secondary lists and the mixed
   chrome lists (status feed, communities, business pages,
   media gallery, drawer member root) virtualized past forty
   rows, and 10,000 row bench numbers for both the GPUI and
   egui sides recorded in PARITY.md with the headless limits
   named; native-reference pairs and GPU frame time stand
   open.

## Rules

- Slicing is 1:1 WhatsApp native. GPUI styling reads like Tailwind,
  so padding, margin, gap, radius, and color sit on the element and
  stay exact.
- No fake data, no placeholder as final, critical states complete.
- Docs change in the same commit as behaviour.
- Nothing merges to staging or main without an explicit order.
