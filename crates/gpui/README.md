# GPUI rewrite

Full GPUI rewrite of the whatNext interface on branch `gpui`, built
in batches of 10 to 20 commits. This crate (`gpui-app`, binary
`whatNext-gpui`) is a workspace member but not a default member:
plain `cargo build` still builds the shipping egui app, and the
GPUI app builds explicitly with `-p gpui-app`. Not shipped yet.
PR #624 stays draft until parity is proven.

Modules: shell entity, chat list, conversation, composer with IME
emoji mentions formatting and bidi, virtual lists, primitives
(menu, dialog, combobox, slider, toast, tooltip, popover), status,
channels, communities, calls, deep settings, custom theme, app
lock, location, media and pickers, search, business, connect QR
and passkey, platform state machines, backend port with a live adapter
over the real backend contract, English and Indonesian
strings, accessibility facade, parity harness.

Native measurements throughout: 64 pt rail, 440 pt chat list,
drawer pushes the conversation on desktop, single pane with a
bottom bar only at true 9:16, WDS light and dark tokens.

Run the data benchmark without a display:

```sh
cargo run --release -p gpui-app -- --bench
```

Run the window. The default launch is the live shell over
the backend adapter; demo data is never what a plain launch
paints:

```sh
cargo run --release -p gpui-app
cargo run --release -p gpui-app --features whatsapp
```

Without the `whatsapp` feature, the live shell runs the
deterministic `FakeBackend` through the live adapter and
says so in the log; it is not a linked account. With the
feature, the real session spawns on a separate `gpui`
account slot with its encrypted archive attached for
search, and `whatsapp` turns the `archive` feature on with
it. The shell starts on the connect screen and moves to
the chat list once linked. The connect screen paints the
pairing QR matrix from the live payload the shell syncs
through the backend port, next to the phone pairing code
and passkey paths; a live QR scan against a real account
is still UNVERIFIED, so no pairing is proven yet (see
PARITY.md).

The demo shell is opt-in, for shots and surface work:

```sh
cargo run --release -p gpui-app -- --demo
```

`WHATNEXT_GPUI_DEMO=1` spells the same choice, and `--live`
stays accepted as the explicit spelling of the default.

Measure presented frame cadence in a real window with the
opt-in probe. It keeps requesting animation frames for the
requested span, prints `frame_probe_*` lines (frames, fps,
interval median, p95, p99, max, viewport) and exits:

```sh
WHATNEXT_GPUI_FRAME_PROBE_SECS=10 cargo run --release -p gpui-app -- --demo
```

The interval is render-start to render-start, so it covers
element build, layout, paint, scene encoding, GPU submission
and the wait for the next display tick. It does not name the
adapter that painted the window: record the host adapter
beside the numbers before calling a run GPU proof, because a
software adapter (llvmpipe, swrast) produces honest cadence
numbers that prove nothing about a GPU.

Gate on a worker box, never the coordinator VM:

```sh
cargo test -p gpui-app
cargo clippy -p gpui-app --all-targets -- -D warnings
cargo fmt -p gpui-app -- --check
```

Headless parity screenshots run on a worker box with no GPU.
The pinned GPUI stack ships no Linux headless renderer
(`current_headless_renderer` is macOS-only, the Linux headless
window draws nothing, and Xvfb paints black), so `src/shots.rs`
implements the public `PlatformHeadlessRenderer` seam on the
CPU and captures every surface through `HeadlessAppContext`
with the real Cosmic text system:

```sh
WHATNEXT_SHOTS_DIR=evidence/gpui \
  cargo test -p gpui-app \
  --features headless-shots capture_core_surface_shots \
  -- --ignored --nocapture
```

That writes 138 PNGs: the shell in light and dark on desktop
and mobile, the message menu, reply bar and the poll and
event cards over the shell conversation in both schemes on
desktop and in the mobile portrait framing, the message info
panel and select-messages over the shell conversation, the
chat row menu and select-chats over the shell list, 43 module
surfaces in light and dark (chat list, conversation, settings
root and the account, privacy, chats, notifications, storage,
shortcuts, help, theme and app-lock sub-pages, status,
channels, communities, calls, new chat, search, media gallery
and viewer, business, connect, info drawer root, media
sub-page and group root, drawer-push composition, the 1:1
call stage and the group call grid, composer emoji picker and
attach menu, a primitives sheet, the account switcher, the
update dialog in its up-to-date state, the deep location
picker over its empty state, the About dialog, and the bug
center), and the ten deep settings pages plus connect, the
About dialog, the bug center and the info drawer root, media
sub-page and group root again in Indonesian in both schemes.
The video transport seek pair stands unshot because the demo
model carries no video item and inventing one would paint
fixture data as if it were real. Device pixels are 2x the
logical size (the test window scale factor is fixed at 2.0),
with scene and pixel statistics per
shot in `shots-report.txt`. The capture runs as a plain debug
build with no overflow workaround; the new chat section
header id that panicked in batch 8 folds with wrapping
arithmetic since batch 9 (see PARITY.md). Approximations
and the measured run live in PARITY.md. GPU compositing proof still needs a
real GPU window.

The live adapter (`src/live.rs`) implements the backend port
over the real `backend` contract (core and backend are path
dependencies, backend with default features off so the protocol
stack stays out of the default build). Archive search binds to
the real store behind the opt-in `archive` feature:

```sh
cargo test -p gpui-app --features archive
```

Open proof items live in PARITY.md: screenshot pairs per surface
and frame time on a real GPU window. The shell renders from a
boxed backend port (live by default, demo behind `--demo`) and
exposes a public scheme setter for light shell shots. The
PARITY.md verdict table (batch 29, refreshed by the batch 30
ratchet lane) records the deep surfaces as coded and covered
by the worker-box gate, with no surface yet proven 1:1
against native WhatsApp: that still needs the native
screenshot pair at the same framing, a real GPU window, and
a linked account for every live wire path.
