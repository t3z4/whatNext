# Technical reference

A map for readers and contributors. Deeper documents are
linked per topic; this document stays accurate to the code
in this repository.

## Architecture

whatNext is a native Rust desktop client. The interface is
drawn with egui; the WhatsApp protocol is handled by the
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust)
library, pinned to a reviewed revision. Data flows one way
in each direction: protocol events become app events, app
commands become protocol calls, and chats and messages are
written through to a local encrypted archive that loads at
start. See [docs/ARCHITECTURE.md](ARCHITECTURE.md).
Interface motion is spring-based and morphs from each
surface's anchor; the contract is
[docs/MOTION.md](MOTION.md). Keyboard focus, measured
contrast, hit targets and the remaining gaps are in
[docs/ACCESSIBILITY.md](ACCESSIBILITY.md).

## Workspace layout

| Crate | Responsibility |
| --- | --- |
| `crates/app` | The desktop binary: screens, settings, live session wiring, demo data |
| `crates/backend` | The backend trait and event/command protocol, the whatsapp-rust implementation, and a deterministic fake backend for tests and demos |
| `crates/core` | Pure logic with no GUI: model, theme tokens, credentials, crash reports, update logic |
| `crates/store` | The local chat archive: SQLite with versioned migrations |
| `crates/ui-kit` | Pure drawing: widgets, icons, fonts, theme helpers |
| `crates/camera` | Camera capture for video calls, one module per platform |
| `crates/features` | Compiled-in feature crates (stickers) |
| `crates/macos-url` | macOS delivery of clicked `whatNext://` links to the running app |

[MODULES.md](../MODULES.md) maps the modules inside each
crate and the test command that covers each one.

## Platforms

| Platform | Package |
| --- | --- |
| Windows (x86_64) | `whatNext-Setup.exe` installer |
| macOS (Apple silicon) | `whatNext-macos-arm64.dmg` and bare binary `whatNext-macos-arm64` |
| Debian / Ubuntu (x86_64) | `whatnext_<version>_amd64.deb` (lowercase package name: `whatnext`) |
| Fedora / RPM distributions (x86_64) | `whatNext-linux-x86_64.rpm`, or the one-line install script |
| Any Linux (x86_64) | `whatNext-linux-x86_64.AppImage` and bare binary `whatNext-linux-x86_64` |
| Arch Linux | `PKGBUILD` in `packaging/arch/` (not a release asset yet) |

Install steps per platform are in
[docs/INSTALL.md](INSTALL.md). Release assets are
listed with checksums and a signature in `SHA256SUMS` and
`SHA256SUMS.sig` on every release.

## Settings, themes, and languages

WhatsApp settings (profile, privacy, chats, notifications,
business information) live in Settings and follow the
WhatsApp layout. Settings for whatNext itself (renderer,
render scale, frame rate cap, animations, media quality,
cache size, debug logging, and an optional app lock code
that gates the window at launch, a casual-access gate on
this device rather than encryption) live in their own
Advanced section, separate from the WhatsApp settings.
The render scale (75 to 150 percent) applies live as the
zoom factor over the display scaling and the small-mode
density step, so layout breakpoints, dialogs, menus and
bubbles all see the window at the chosen scale: raising
it on a fixed window moves the shell toward single-pane
like narrowing the window, and floating surfaces clamp
inside the point width that remains.
An opt-in Custom Theme (accent colors, gradient, corner
radius) also lives there and is off by default. Multiple
accounts can be stored on one device and switched from
the profile menu, and a demo session with sample data can
be opened from the link screen without pairing (also
available offline as `-- --demo`). While content syncs,
surfaces show the native loading spinner. Colors and
corner radii come from central theme tokens in
`crates/core/src/theme.rs`, with dark and light schemes.
Font sizes, radii and fixed fills on migrated surfaces
come from the token homes in `crates/ui-kit/src/tokens.rs`
and `crates/app/src/tokens.rs`, never as literals at call
sites; `scripts/check-tokens.py` fences the migrated set
against regressions.
Interface text is localized through the locale files
described in [docs/I18N.md](I18N.md); English and
Indonesian are included, both complete.

## Diagnostics

Errors surface in the bug center popup with their exact
origin (subsystem, operation, kind, and cause chain), and
repeated identical errors group into one entry with a
count. Issue text shown in the popup is scrubbed the same way, and
copied or reported details are redacted: no phone numbers,
chat identifiers, message contents, or contact names. A
privacy note under the bundle actions says so in the popup. Debug builds add a local inspector and structured
logs; release builds keep those inert.

## Protocol integration

How the whatsapp-rust integration follows the library's
documented guidance, and where it deliberately differs, is
recorded in [docs/WHATSAPP-RUST.md](WHATSAPP-RUST.md).
Per-feature status is in
[docs/FEATURE-MATRIX.md](FEATURE-MATRIX.md).

## Build from source

Clone the repo, install the per-OS system packages listed
in [CONTRIBUTING.md](../CONTRIBUTING.md), then:

```sh
cargo run -p app              # live mode, link with QR or pairing code
cargo run -p app -- --demo    # offline demo with sample data
cargo test --workspace        # full test suite
```

## Credits

whatNext is inspired by
[ZapZap](https://github.com/rafatosta/zapzap), the WhatsApp
desktop client for Linux, and is powered by
[whatsapp-rust](https://github.com/oxidezap/whatsapp-rust).
Thank you to both projects and their maintainers. The full
credit list is in [CREDITS.md](../CREDITS.md).

## Disclaimer

whatNext is an unofficial client. It is not affiliated with, endorsed by, or sponsored by WhatsApp LLC or Meta Platforms, Inc. "WhatsApp" is a trademark of its respective owner.
