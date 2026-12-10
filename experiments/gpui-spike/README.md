# GPUI rewrite

Full GPUI rewrite of the whatNext interface on branch `gpui`, built
in batches of 10 to 20 commits. Not wired into the workspace build
and not shipped yet. PR #624 stays draft until parity is proven.

Modules: shell entity, chat list, conversation, composer with IME
emoji mentions formatting and bidi, virtual lists, primitives
(menu, dialog, combobox, slider, toast, tooltip, popover), status,
channels, communities, calls, deep settings, custom theme, app
lock, location, media and pickers, search, business, connect QR
and passkey, platform state machines, backend port, English and
Indonesian strings, accessibility facade, parity harness.

Native measurements throughout: 64 pt rail, 440 pt chat list,
drawer pushes the conversation on desktop, single pane with a
bottom bar only at true 9:16, WDS light and dark tokens.

Run the data benchmark without a display:

```sh
cargo run --release -- --bench
```

Run the window:

```sh
cargo run --release
```

Gate on a worker box, never the coordinator VM:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Open proof items live in PARITY.md: screenshot pairs per surface,
frame time on a real GPU window, and backend wiring to core/store.
Headless Xvfb on the worker box paints black, so screenshot parity
needs a GPU window or the headless GPUI test renderer.
