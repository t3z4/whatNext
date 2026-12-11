# GPUI rewrite architecture

Professional idiomatic Rust. No spaghetti. Official GPUI docs first:
docs.rs/gpui-ce. Entities own long-lived state, views render fresh
element trees, elements are thrown away after paint, `cx.notify()`
after mutation. Actions and key bindings for commands, focus handles
for keyboard dispatch, `uniform_list` for equal rows, `list` for
varying rows, `anchored` and `deferred` for popovers and overlays.

## Modules

- `theme` WDS tokens, spacing, radius, typography. No raw colors
  outside this module.
- `model` deterministic demo state and transitions, and the
  snapshot types every surface renders.
- `backend` the port contract surfaces talk to, plus the demo
  implementation over the model.
- `live` the live port implementation: drains real backend
  events into a snapshot cache, interns wire identities to port
  ids, translates mutations into wire commands, and takes
  archive search as an injected closure (a real store behind
  the `archive` feature). Surfaces never name wire types.
- `composer` pure text state: selection, undo, IME marked text,
  mentions, formatting, bidi. Platform glue implements
  `EntityInputHandler` in one small adapter.
- `virtual` variable height window math, prefix sums, anchoring.
- `primitives` facade components: menu, dialog, combobox, slider,
  toast, tooltip, popover, switch. Surfaces never hand-roll these.
- `surfaces` the secondary-surface routing table only: each
  surface names its deep home, and the shell paints that deep
  module. No generic stand-in page remains.
- `shell` the shell entity: navigation, theme, selection,
  overlay state. `main` is the thin entry point over it. No
  business logic in render.

## Rules

- Small modules, clear names, no giant functions.
- State transitions are pure and unit tested.
- Render reads state, handlers mutate then notify. Nothing else.
- Clippy and rustfmt clean on every batch, gate on Upstash.
- Batch method: 10 to 20 commits queue, pause, merge into `gpui`,
  continue. Repeat until the parity ledger is fully checked.
