# Credits & third-party works

whatNext is an original, independently developed project
(MIT License) built on the work of many open-source maintainers.
Thank you, to everyone named here, and to the hundreds of
dependency maintainers not named individually: this project
exists because you shared yours.

## Creator

- **Created by t3z4**, [github.com/t3z4](https://github.com/t3z4)

## Icons

The interface icons are Material Symbols Rounded, Google's icon
typeface (Apache License 2.0), subset to the glyphs whatNext
uses and drawn as text from the bundled font. See
`packaging/material-icons.py` for how the subset is built.

## Fonts

- **Roboto** (Regular, Medium, SemiBold, Bold), the UI typeface,
  SIL Open Font License 1.1.
- **Inter** 4.1 (subsets: Regular, Medium, SemiBold, Bold), the
  fallback face, SIL Open Font License 1.1.
- **Liberation Sans** Bold and Italic for markdown, and
  **Noto Sans Arabic** and **Noto Sans Hebrew** as script
  fallbacks, SIL Open Font License 1.1.

See `crates/ui-kit/assets/fonts/NOTICE.md` for the full font
notices.

## Inspiration

- [ZapZap](https://github.com/rafatosta/zapzap), the WhatsApp
  desktop client for Linux that inspired whatNext.

## Libraries (selection)

- [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust),
  the WhatsApp protocol implementation whatNext's live mode is
  built on (see its repository for its license).
- SQLite, public domain; via `rusqlite` (bundled).
- egui / eframe, MIT OR Apache-2.0.
- Tokio, MIT.
- reqwest / rustls, MIT OR Apache-2.0.
- The `keyring`, `directories`, `open`, `tracing`, `zip`,
  `image`, `qrcode`, `serde`, and `proptest` crates, their
  respective MIT/Apache-2.0 licenses.

## Theming

whatNext bundles no third-party palettes. Its dark and light
themes are design tokens in the app, following the native
WhatsApp surface values.

A generated THIRD-PARTY-LICENSES file (e.g. via `cargo about`)
is not yet produced; this hand-maintained list is the current
record. If you believe any credit here is incomplete or
incorrect, please open an issue.
