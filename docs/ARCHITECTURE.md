# whatNext, Architecture

This document describes the system **as it actually exists**: a native
Rust WhatsApp client with a real backend (whatsapp-rust, pinned), an
app-owned archive, native features instead of a plugin system,
and an opt-in demo mode (live mode is the
default). Where something is not implemented, this document says so.
Per-feature status lives in `docs/FEATURE-MATRIX.md`.

## Workspace layout

```
.
├─ crates/
│  ├─ core/       Pure logic, no GUI: model, theme tokens,
│  │              credentials (key pools), crash reports,
│  │              rich-message reducers, update logic,
│  │              debug redaction.
│  ├─ backend/    The Backend trait plus the event and command
│  │              protocol, WhatsappBackend (whatsapp-rust,
│  │              pinned), a deterministic FakeBackend, QR
│  │              matrix encoding, audio, and the
│  │              panic-containing supervisor.
│  ├─ store/      The app's own chat archive: rusqlite (bundled
│  │              SQLite), PRAGMA user_version migrations.
│  ├─ camera/     Camera capture for video calls, one module
│  │              per platform behind a single Camera API.
│  ├─ ui-kit/     Pure drawing: widgets, icons, fonts, and
│  │              theme helpers. Never sees app state or the
│  │              backend.
│  ├─ macos-url/  macOS delivery of clicked whatNext:// links
│  │              to the running app (Apple Events).
│  ├─ features/   One crate per native feature (stickers).
│  │              Compiled in, always present;
│  │              there is no plugin system.
│  └─ app/        The egui binary (bin name: whatNext). Screens,
│                  live session wiring, demo data. Conversation,
│                  rich-message surfaces, the attach flow
│                  (attach.rs, including clipboard paste) and
│                  the voice recorder (recorder.rs) are split
│                  into modules; Settings is a root category
│                  list that opens one sub page per category
│                  (settings/, one module per category).
└─ docs/          This file, the feature matrix, the i18n guide
```

Data flow (live mode):

```
phone ⇄ whatsapp-rust ⇄ WhatsappBackend ──events──► app ──► archive (store)
                              ▲                  commands│      ▲ write-through
                              └────── supervisor thread ◄┘      │
                                                  UI state ◄──────┘ load-on-start
```

## Layering rules

- **Core never depends on the app, egui, or the backend.** Pure
  logic, fully tested headlessly.
- **The backend speaks whatNext types only.** No whatsapp-rust
  type crosses into the app; mapping lives in
  `backend::whatsapp`. The trait + FakeBackend let tests and
  screenshots exercise live mode without a phone.
- **Features are native crates, not plugins.** A feature's logic
  lives in its own crate under `crates/features/`; the app crate
  wires it into the UI and the live session. The features are
  built in and always available, and there are no feature
  switches in Settings.
  There is deliberately **no bulk-send capability** anywhere.
- **Themes are two fixed schemes, not picked by color.** The
  Dark and Light schemes are fixed token tables
  (`Tokens::native_dark` and `Tokens::native_light` in
  `crates/core/src/theme.rs`); `ThemeId` is exactly Dark, Light,
  or Auto (follow the OS). There are no named presets, no
  user-selectable seed or accent, and no custom theme file: a
  scheme's accent is part of its fixed palette. The retired
  `--seed` flag is accepted and ignored.

## Backend & supervisor

`spawn_backend(factory, config, wake)` runs the backend on its
own thread (Tokio runtime inside WhatsappBackend). The
supervisor contains worker panics: a panic becomes
`Event::Crashed` and the worker is restarted from saved state
under a bounded budget (three restarts, backoff 100 ms / 400 ms /
1.6 s; a run that stayed up for a minute resets the budget).
Exhausting the budget surfaces a persistent error state instead
of a zombie UI. The app never dies because the backend did.
The UI frame has its own `catch_unwind` boundary: a painting
panic degrades that frame with a notice, up to a budget of
three contained panics per session, after which the crash
surfaces honestly instead of painting over broken state.
State files are replaced atomically (sibling temp file, fsync,
rename), so a crash mid-save never leaves a torn file behind.

Session state is the library's `SqliteStore` under
`<data dir>/accounts/<account>/`, protocol state only. The
**archive** (chats/messages/flags)
is the app's own SQLite (`store`), written through
on every upsert and loaded at start.

### Encryption at rest

Both databases are encrypted with SQLCipher under one random
32-byte key: the archive directly, and the library session store
through the connection init hook the library provides for
keying. The key is generated on first run and held primarily in
an owner-only `db.key` file in the data directory; the OS
keyring (Secret Service, Keychain, or Credential Manager) is a
mirror and a recovery source, never the only copy, so a linked
session survives any keyring failure mode. The file protects a
database copied on its own but not a copy of the whole
directory. Databases written
by older plaintext builds are converted in place on first open.
Permissions stay enforced as a second layer: on Unix the data
directory is set to 0700 and the database and secrets files to
0600 at startup. Credentials (API keys) are **not** in either
database; they live in the OS keyring / 0600 secrets file.
Moving to a new machine means moving the key too: export it from
the old machine's keyring, or the databases cannot be opened.

## Rich messages

Polls (create + vote own/demo; voting on others' polls works
when the poll was created or received this session, because
the creation secret travels with the creation message; older
polls answer with an honest error),
reactions, quotes, edits/revokes (local state; live send paths
limited by the library), link previews (rendered only from
the preview the sender's client attached; never fetched, so
a planted link cannot leak the recipient's address or
timing), location/contact cards, and
carousel **rendering** (receive-only; the pinned library has
no public send construction) are mapped in the backend and
rendered natively. The support table in
`docs/FEATURE-MATRIX.md` is the source of truth and matches
the code.

## Identity flags (verified, Meta AI)

The chat model carries `verified` and `meta_ai` flags, and in live
mode both are keyed on the chat's address, never on its title: a
chat on the `@bot` server flags, and so does the assistant's
classic phone-number address (`13135550002@s.whatsapp.net`), which
native clients treat as the same Meta AI contact as the bot
address. A flagged chat renders with the AI avatar treatment and
the verified badge while behaving as a normal DM; no "AI" chip is
drawn next to its name, because the reference client shows none.
A contact merely named "Meta AI" on a person address never flags.
The backend resolves the assistant's display name from the same
address mapping (a name the owner saved for the address still
wins), files the assistant's streamed rich-response replies as
ordinary messages in both of its chats, and sends addressed to
the classic chat go out to the bot chat the server's directory
offers this account, the conversion native clients make on the
outgoing path.

## Privacy wiring

Read receipts are **sent only after real engagement** (scrolling
to the bottom, focusing or typing in the composer, or sending),
and only when the Privacy toggle allows them; typing
indicators likewise are only sent when enabled, and turning
them off retracts a composing state already sent. Privacy values
the library exposes (last seen, online, profile, status,
group-add, read receipts) are fetched on connect and set via
`set_privacy_setting`. The fetch also carries categories the
Privacy page has no row for (who can add the account to calls,
who can message it, defense mode); those are kept in the app's
state map rather than discarded, but they are edited on the
phone, and the UI shows no fake control for them. The
account-wide default disappearing timer has no fetch at all:
the server pushes changes made on other devices as a sync
notification, and the app adopts those (server wins), the same
rule as the read-receipts toggle.

Presence announcements are the library's session behavior, not
an app setting: the client announces `available` automatically
on connect and reconnect (the library's `PresencePolicy`
default), the same posture as WhatsApp Web. Who can *see* that
presence is the account's Online privacy setting above. The
library also offers a manual policy under which the host app
owns every presence transition; whatNext does not take that
over, because going manual without owning the transitions
would silently change when contacts see the account online.

## Network egress and proxies

Besides the WhatsApp connection itself, the app makes one
other kind of HTTP request: update checks and downloads
(ureq). The update traffic honors the standard proxy
environment variables (`ALL_PROXY`, `HTTPS_PROXY`,
`HTTP_PROXY`, `NO_PROXY`, ureq's default), while the
WhatsApp connection always connects directly. There is no
in-app proxy or Tor setting, so an environment proxy does
not cover the WhatsApp connection.

## Crash safety

- A global panic hook (installed first in `main`, once)
  writes a structured, redacted crash report (JSON) to
  `<data dir>/crashes/`, never message bodies, credentials, or
  phone numbers; home paths are reduced to `~`. The report
  carries the panicking thread's name and a subsystem
  attribution (`ui`, `backend`, `store`, `core`, `media`, or
  `unknown`) derived from the thread name and panic
  location, so a report names the subsystem that died
  before anyone reads the backtrace; reports written before
  those fields existed still parse. The hook body itself
  runs contained, so a failure while capturing cannot abort
  the process or lose the original panic, and the default
  hook is not chained because it would print the raw,
  unredacted payload to stderr. There is no crash banner or
  crash details modal, the native behavior: the bug center
  (below) is the sole crash surface, listing the pending
  report on the next start, and dismissing or reporting it
  there records the dismissal so it does not return. The
  issue flow uses one repo constant
  (`core::crash::GITHUB_REPO` = `t3z4/whatNext`, the official
  public repo) and the `open` crate with a clipboard fallback.
- The workspace keeps `panic = "unwind"` (never `abort`) so
  all of the above can work.
- Subsystem panic boundaries (`core::crash::guard_subsystem`)
  contain a panic to the subsystem that raised it and hand
  the caller a scrubbed summary to surface: the backend
  supervisor (restart once, then a visible failure), the
  feature guard (a notice, the feature stays available),
  media decode (hostile or corrupt bytes degrade to the
  failed-fetch state), and the renderer frame (a notice and
  a fresh frame; three consecutive panicking frames stop
  the retry and draw a fallback surface with a manual
  retry, so a deterministic draw panic cannot spin).
  Containment is not transactional: state mutated before a
  panic stays mutated, so each boundary guards work whose
  partial effects are safe to keep or drop. What no
  boundary can contain, stated plainly: a panic in the
  panic hook's own fallback line, an abort from a foreign
  library, and memory exhaustion are process-fatal, and a
  contained frame may still leave the surface that panicked
  broken until the underlying bug is fixed.
- Recoverable live-path failures are values, not panics. A
  workspace inventory of `unwrap` / `expect` / `panic!` /
  `unreachable!` outside tests classifies every remaining
  site as one of: build-time only (`crates/app/build.rs`),
  test, fake-backend, replay, or example code, an invariant
  checked immediately above the call (a memo just stored, a
  queue just checked non-empty, a bundled table entry), or
  an in-memory encode that cannot fail. The sites that
  could fail on user input, files, the network, or a
  poisoned lock degrade instead: poisoned locale, tray, and
  credential locks recover their (still valid) value, a
  backend command that reaches dispatch unclaimed or
  misrouted becomes a visible `BackendEvent::Error` for
  that one action, a lock code whose OS randomness fails
  is an inline create error with no code stored, and a
  backend worker thread the OS refuses to spawn reports
  through the event channel. New live-path code follows
  the same rule (CONTRIBUTING.md section 6).

## Self-update integrity

The updater (`core::update` for the logic, `app::update` for
the worker) downloads only over HTTPS, and only from
github.com, api.github.com, or a githubusercontent.com host;
any other host in a release payload is rejected. Downloads are
streamed with a size cap (the release's declared asset size,
with a fixed fallback) and the checksum file is size-capped
too. The SHA-256 check against the release's SHA256SUMS is
mandatory and runs before anything is swapped; a mismatch
aborts with the old binary intact. The checksum file itself is
authenticated separately: every release carries an Ed25519
signature over SHA256SUMS (SHA256SUMS.sig), and the app pins
the release signing public key and refuses a release whose
signature does not verify, so a substituted checksum file
cannot bless a substituted binary.
The Linux release ships an AppImage asset
(`whatNext-linux-x86_64.AppImage`, packed by
`scripts/ci/package-appimage.sh`); install steps are in
`docs/INSTALL.md`. On Linux, an AppImage path from the environment is
only treated as the install target when it exists, is a
file, and proves it is this app's own AppImage: an ELF
carrying the AppImage type-2 marker, or the running
executable itself. Anything else falls back to the
executable path, so a stale or hostile variable cannot
decide which file an update overwrites. The downloaded
binary itself is verified by size and SHA-256 against
the signed SHA256SUMS (above), never by an identity
check.

## Errors

`core` and `store` errors are hand-rolled enums with human
Display text (no error-framework dependency). The updater's
failures are a typed kind plus a human message
end to end, and at the app's
display boundary, backend error strings are mapped to short
human sentences (the raw text goes to the log, never verbatim
into a banner). Free-form strings remain only where they cross
the backend event boundary, whose ~70-variant protocol event
surface is the next typing target.

The bug center (`app::bug_center`) is where user-facing errors
are collected instead of vanishing with their banner: the
banner pass records every Error notice once, keyed by its
creation instant, into a session log capped at 50 entries, and
the rail's bug entry opens it as a popup over the current
screen. Repeated identical failures dedupe into one entry
with a count and first/last seen. A notice raised with an
exact origin (`Notice::error_detailed`) carries subsystem,
operation, kind and cause chain (`core::error_report::
ErrorOrigin`) into the entry and its auditable report; bare
notices derive a coarse area and likely cause from the
message text, labelled as derived. Copy details and Report
on GitHub compose through the shared report, which opens a
prefilled issue URL and sends nothing by itself, and never
carries phone numbers, chat identifiers, message contents or
contact names. The pending crash report from a previous run
is listed in the popup too, read once off disk through
`core::crash::unseen_report`; dismissing or reporting it
records the dismissal on disk (`core::crash::mark_seen`) so
it does not return. Clearing the whole list is not a crash
dismissal: the crash entry returns next start. Each entry
is managed as an issue: a stable fingerprint (hash of kind,
message and origin identity), a state (new, seen, reported,
fixed in a version) and a severity (derived at capture,
adjustable from its severity chip or the developer detail), persisted by
fingerprint in `bug-issues.json` under the data dir. A
recurrence after a fix reopens the issue. Opening the popup
clears the rail dot but keeps issues new while it is open, so
the summary and the New filter stay honest; closing marks
them seen. The popup groups
issues by subsystem, searches them, filters by state, and
reports one issue or the whole visible set in one tap as
GitHub-ready markdown, or exports the set as a diagnostic
bundle in a `bug-reports` folder under the data dir; the bundle carries the same
scrubbed reports, never identifiers.

## Local persistence

JSON state files (settings, feature settings, credentials)
are written
atomically: temp file in the same directory, sync, rename. A
state file that exists but does not parse is quarantined to a
`.corrupt-<timestamp>` sibling with a log line, instead of
being silently replaced by defaults. Flag changes on
stored messages (star, pin, revoke) use a targeted store
update that touches only the flags column; rebuilding a stored
row from the UI model is banned (it corrupted rows in the
past).

## First run

whatNext starts from a clean slate. It does not
import data, keyring entries, or settings from any earlier
product: the data directory, the `whatNext-credentials`
keyring service, and the store key service are new, and
credential environment overrides use only the
`WHATNEXT_CRED_<SLOT>` names. An existing user links
their account again on first run.

## Debug mode

`--debug` (off by default) adds `tracing` spans to rotating
logs under `<data dir>/debug/` in every build. The pinned
DEBUG banner, the inspector screen (with a live log viewer:
structured tracing records, filterable by severity and
module/text; capped sections and the log list state how many
of the matching entries they show, and the bundle dialog
states the timeline entry and body counts before export) and
the live performance overlay (F9 or the
banner button: frame-time graph against the 16.7 ms budget,
FPS, p95, resident memory, archive size, backend event
rate, queued events; unmeasurable values read "n/a")
compile into debug and test builds only, like the demo
portrait fixtures and the profiling harness: the release
binary carries none of that development surface. Redaction
(`core::debug`) runs at the
trace choke point and again at bundle export; trace summaries
carry counts and event kinds only, never names, group titles,
saved-media paths, or message bodies (bodies reach a bundle
only through the export dialog's explicit opt-in). Gate
decisions are provably identical with debug on or off.

## Verification

Gates: the CONTRIBUTING.md section 4 sequence (`cargo fmt
--all -- --check`, `cargo check --workspace --all-targets`,
`cargo clippy --workspace --all-targets --all-features -- -D
warnings`, the workspace tests, and the standalone backend and
store checks), on Linux locally; Windows/macOS are covered by the
CI matrix (build + test). Release builds are the Build
workflow's job, not a PR gate leg. The test leg runs through
`scripts/test-app.sh`, which chunks the app suite into
fresh-process runs and classifies every failure against the
recorded baseline; see docs/TESTING.md for the method. The workspace also cross-checks for
`x86_64-pc-windows-gnu` from a Linux host (`cargo check
--workspace --target x86_64-pc-windows-gnu`, see the Windows
section of CONTRIBUTING.md); that GNU cross-check is compile-only
and does not replace the MSVC release build. See CONTRIBUTING.md.

Feature support status: see `docs/FEATURE-MATRIX.md`.
