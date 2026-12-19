# GPUI rewrite

GPUI rewrite of the WhatNext interface. This crate (`gpui-app`,
binary `whatnext-gpui`) is a workspace member but not a default
member: plain `cargo build` still builds the shipping app
(binary `whatnext`), and the GPUI app builds explicitly with
`-p gpui-app`. WhatNext is the display name; `whatnext` and
`whatnext-gpui` are the build and asset names. The GPUI app is
not shipped yet and does not replace the shipping app until
parity is proven in PARITY.md. The release path, the manual
rehearsal workflow, and the egui replacement checklist live
in RELEASE.md.

Modules: shell entity, chat list, conversation with Meta AI
typeset math, composer with IME
emoji mentions formatting and bidi, virtual lists, primitives
(menu, dialog, combobox, slider, toast, tooltip, popover), status,
channels, communities, calls, deep settings, custom theme, app
lock, location, media and pickers, photo editor, search,
business, connect QR and passkey, diagnostics, desktop tray
and notifications, platform state machines, backend port
with a live adapter over the real backend contract, English
and Indonesian strings, accessibility facade, parity harness.

Native measurements throughout: 64 pt rail, 440 pt chat list,
drawer pushes the conversation on desktop, single pane with a
bottom bar only at true 9:16, WDS light and dark tokens.

Run the data benchmark without a display:

```sh
cargo run --release -p gpui-app -- --bench
```

The egui side of the same 10,000 row fixture (build, search,
snapshot clone, mixed chrome flatten, and real headless egui
frames over a `ScrollArea::show_rows` chat list) runs as:

```sh
cargo run --release -p app --example bench_10k
```

Neither side claims a GPU frame time: the egui frame covers
CPU layout and paint shapes, the GPUI numbers are window
query and clone derivations, and PARITY.md records both with
that asymmetry named.

Run the window. The default launch is the live shell over
the backend adapter; demo data is never what a plain launch
paints:

```sh
cargo run --release -p gpui-app
cargo run --release -p gpui-app --features whatsapp
```

Without the `whatsapp` feature, a live launch refuses on
the failed-start panel with the reason: this build carries
no real WhatsApp session, and no fake session or demo data
stands in for a linked account. With the feature, the real
session spawns on a separate `gpui` account slot with its
encrypted archive attached (search, the roster and favorite
seed a restart stands on, and the chat and message
write-through that keeps it current), and `whatsapp` turns
the `archive` feature on with it. The shell starts on the
connect screen and moves to the chat list once linked. The
connect screen paints the pairing QR matrix from the live
payload the shell syncs through the backend port, next to
the phone pairing code and passkey paths. Live QR pairing
against a real account stands proven in PARITY.md, with a
193 chat roster, receipts on the wire, and the archive
restart seed recorded there; the pair code and passkey
paths still stand UNVERIFIED live (item 86).

The demo shell is opt-in, for shots and surface work:

```sh
cargo run --release -p gpui-app -- --demo
```

The flag is the only spelling: no environment variable
opens the demo, and the live pairing screen carries no
demo entry. `--live` stays accepted as the explicit
spelling of the default. A build without the `whatsapp`
feature refuses the live start on the failed-start panel
instead of standing a fake session in for the account.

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

Gate:

```sh
cargo test -p gpui-app
cargo clippy -p gpui-app --all-targets -- -D warnings
cargo fmt -p gpui-app -- --check
```

Headless parity screenshots run with no GPU.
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

That writes 310 PNGs: the shell in light and dark on desktop
and mobile, the shell menu, reply, poll, event, message info,
select, chat row menu and select chats states in both schemes,
98 module surfaces in light and dark (including the Meta AI math
and album link bubbles, the advanced settings page, the status
viewer and composer, channel view, info and admin settings,
community home and create, the call dialpad and the call
link create, join and send dialogs, starred, labels, blocked
and archived, the profile, wallpaper and custom theme
settings pages, the lock dial, the staged tray, the poll and
event picker sheets, the video transport over a labelled
fixture player, voice and rich kind bubbles, the drawer
starred, media links and docs, notifications, disappearing,
encryption, chat lock and group management sub-pages, the
business catalog, product, cart, orders, quick replies,
labels, payments, profile and hours pages, every toast
state, and the emoji, sticker, GIF, contacts, forward and
camera pickers), and 49 of those surfaces again in
Indonesian in both schemes where a catalog table backs the
surface. Fixture-backed shots say
so at their seed; none paints fixture data as a live account.
Native-reference anatomy pairs stand behind the 94 checked
items in PARITY.md (94/110 at batch 154); unpaired surfaces
and desktop, light, and GPU variants stay open gaps there
and in OWNER-CAPTURE.md. The CPU raster does not prove
GPU compositing (device pixels are 2x the logical size; the test window scale
factor is fixed at 2.0), with scene and pixel statistics per
shot in `shots-report.txt`. Approximations and the measured
run live in PARITY.md. GPU compositing proof still needs a
real GPU window.

The live adapter (`src/live.rs`) implements the backend port
over the real `backend` contract (core and backend are path
dependencies, backend with default features off so the protocol
stack stays out of the default build). The archive reads
(global search, jump to date, the starred rows, and the
roster and favorite seed) and writes (chat rows, messages,
delivery rungs, and favorite flags) bind to the real store
behind the opt-in `archive` feature; without it the reads
cover the session cache and the search pages label that
narrower scope:

```sh
cargo test -p gpui-app --features archive
```

Open proof items live in PARITY.md, and FINAL-AUDIT.md is
the final audit protocol: the backend to frontend map, the
skeptical parallel audit, the anatomy gate, the no mock
rule, performance and platform phases, and the closing
evidence for each of the sixteen open items (18, 30, 35,
43, 58, 65, 83, 86, 90, 91, 92, 96, 97, 101, 109 and
110). OWNER-CAPTURE.md lists the native frames the owner
still has to capture for the unpaired surfaces and open
variants, and DEVICE-TEST.md is the owner device checklist
(Windows first, then Fedora) for the proofs no worker box
can stand: GPU cadence, IME, microphone, tray, live call
media, and live profile photos, each row mapped to the
parity item it opens. The shell renders from a boxed
backend port (live by default, demo behind `--demo`) and
exposes a public scheme setter for light shell shots. The
PARITY.md verdict table summarises the ledger log and the
named lanes in it. Checked parity stands at 94/110 on
anatomy plus backing for the checked core; that does not
claim a real GPU window, a desktop or light pair, or a
linked account path where the item does not name one.
Later hardening entries marked UNVERIFIED in the ledger
keep that label until their named proof lands.
