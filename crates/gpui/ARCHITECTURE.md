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
  the archive reads (global search, jump to date, starred
  rows, the history page) as injected closures (a real store behind the
  `archive` feature; without them the reads cover the
  session cache and the shell labels that scope, and a
  failed archive read paints a failed state, never no
  results). Surfaces never name wire types.
- `composer` pure text state: selection, undo, IME marked text,
  mentions, formatting, bidi. Platform glue implements
  `EntityInputHandler` in one small adapter.
- `virtual` variable height window math, prefix sums, anchoring,
  plus the shared scroll handles and the forty row line past
  which lists build only the visible window: the fixed height
  secondary lists (channels, calls, new chat, search) and the
  gallery grid chunks through `uniform_list`, the chat list
  pattern, and the mixed chrome bodies (status feed,
  communities, business pages, gallery document and link
  rows, the drawer group root) flattened into owned row
  thunks through the variable height `list`, section chrome
  flattened into the window where it belongs to the body
  while My Status and the communities overview New
  community row stand pinned above it. Scroll states key
  on list identity at any count, so another chat or
  drawer sub-page, community, gallery scope, tab or
  query, business page or browsed business (keyed by
  its chat, never its display name), or label opens at
  the top and same-length content changes remeasure.
  At or below forty rows the standing paint, chrome
  scrolling with the rows, stays exact on a keyed
  standing handle instead of a static element id.
- `primitives` facade components: menu, dialog, combobox, slider,
  toast, tooltip, popover, switch. Surfaces never hand-roll these.
- `surfaces` the secondary-surface routing table only: each
  surface names its deep home, and the shell paints that deep
  module. No generic stand-in page remains.
- `latex` typeset math in Meta AI text bodies, the egui module
  ported: delimiter segmentation with the currency guard,
  latex-rust raster cached per formula, word flow on shared
  baselines, raw-source fallback, copy on the raw body.
- `diagnostics` the launch diagnostics: the one-shot
  `--state-dump` and `--diagnostic-bundle` (counts-only
  state JSON and the shared core bundle zip) and the
  `--dev-protocol` file channel the shell polls at the
  egui cadence, debug and test builds only, inert in
  release like the egui stubs.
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
