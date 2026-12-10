# GPUI spike

Vertical slice for the GPUI migration evaluation. Not wired into the
workspace build and not shipped.

One screen at native WhatsApp measurements: 64 pt rail, 440 pt chat
list, variable bubbles, composer, overflow menu, light and dark.
Chat data is 10,000 generated rows; only the visible window renders.

Run the data benchmark without a display:

```sh
cargo run --release -- --bench
```

Run the window:

```sh
cargo run --release
```
