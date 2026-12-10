# Platform-backed features: the passkey pattern

How a platform-backed ceremony feature is built in whatNext:
a feature where the protocol library stops at a boundary and
the app itself must run an OS or hardware ceremony (here, a
WebAuthn passkey check during device linking), then hand the
ceremony's result back across the backend contract.

The reference slice is the passkey link gate (SHORTCAKE_PASSKEY),
as it landed in WP-12. This document codifies that slice layer
by layer, with the real files, so the next ceremony-class
feature (for example an OS credential import) starts from a
written shape instead of a blank page. It describes the tree as
it is; it is a companion to `docs/FEATURE-DEV.md`, whose
general vertical slice (contract, real backend, fake backend,
app adoption, UI, locales, tests, matrix, demo) this pattern
specializes. Where the two disagree about the general slice,
`docs/FEATURE-DEV.md` wins; where a ceremony detail is only
stated here, this document is the record.

## The shape at a glance

| Layer | Passkey instance |
|---|---|
| Protocol boundary | the `whatsapp-rust` passkey module, behind the backend's `whatsapp` feature in `crates/backend/Cargo.toml` |
| Contract | `crates/backend/src/contract/commands.rs`, `crates/backend/src/contract/events.rs` |
| Real backend | `crates/backend/src/whatsapp/session/dispatch_passkey.rs`, `crates/backend/src/whatsapp/translate/mod.rs` |
| Ceremony seam | `crates/passkey/src/lib.rs` (traits, request parsing, assertion assembly, failure vocabulary; extracted from the egui app in batch 28 so both shells drive one ceremony, `crates/app/src/passkey.rs` is the egui shim) |
| Platform adapter | `crates/passkey/src/engine.rs` (Linux), the unsupported engine in `crates/passkey/src/lib.rs` (everywhere else) |
| Fake backend | the passkey fixture in `crates/backend/src/fake/mod.rs`, toggles in `crates/backend/src/fake/env.rs` |
| App adoption | egui: `crates/app/src/live/events/sync.rs`, `crates/app/src/live/session/passkey_link.rs`; GPUI: the live adapter and shell ceremony slot in `crates/gpui/src/live.rs` and `crates/gpui/src/shell.rs`, settling through `ConnectState` in `crates/gpui/src/platform.rs` |
| UI | egui: `crates/app/src/connect_passkey.rs`, swapped into the connect card by `crates/app/src/connect.rs`; GPUI: the passkey presentation in `crates/gpui/src/connect.rs` |
| Locales | the `connect.` keys in `crates/app/locales/shell.toml` |
| Tests | named per layer in the test section below |
| Demo reachability | the `connect-passkey-gate` scenario in `scripts/shots.toml` |

## Layer 0: the protocol library stops at the ceremony

The library owns the protocol half and deliberately no more.
It detects the server's gate, presents the server's WebAuthn
request options, and accepts a finished assertion plus a
confirmation. Producing the assertion, which needs a real
authenticator and a user in front of it, is the app's job.
The backend crate reaches the library's passkey surface
through its `whatsapp` feature (`whatsapp-rust/passkey` in
`crates/backend/Cargo.toml`); nothing outside the backend's
`whatsapp/` modules names a library type, per the contract
rule in `docs/FEATURE-DEV.md`.

A ceremony feature starts by establishing exactly this
boundary: what the library (or OS, or service) hands over,
verbatim, and what finished artifact it accepts back. In the
passkey slice both directions are opaque bytes at the
contract: the request options JSON travels verbatim (parsing
it for display would risk changing what gets signed), and
the assertion JSON is assembled to the exact shape the
library's own builder produces from the same raw components.

## Layer 1: contract additions

Two commands and three events, all in the existing contract
files, no new contract module:

- `BackendCommand::SubmitPasskeyAssertion` carries the
  assertion JSON and the raw credential id bytes. The backend
  forwards both verbatim; it never sees key material.
- `BackendCommand::ConfirmPasskeyLink` carries nothing: the
  confirmation is a pure "the user checked the code" signal.
- `BackendEvent::PasskeyRequired` carries the server's
  request options JSON, verbatim.
- `BackendEvent::PasskeyConfirmation` carries the
  verification code and a `skip_handoff_ux` flag for the case
  where continuity was already proven by a handoff proof:
  the code is then never shown, but the confirmation command
  is still owed.
- `BackendEvent::PasskeyFailed` carries a message and a
  `continuation` flag that distinguishes a failure at the
  verification stage (`true`) from one at the assertion stage
  (`false`). The flag, not the message text, is what the app
  keys its failure wording on.

Rule for the next feature: a ceremony's contract is a small
command/event family around one opaque artifact, with stage
information carried as typed fields, never encoded in message
strings.

## Layer 2: the real backend handler

- Routing: `dispatch_command` in
  `crates/backend/src/whatsapp/session/dispatch.rs` claims
  the two passkey commands for `handle_passkey` in
  `crates/backend/src/whatsapp/session/dispatch_passkey.rs`,
  one dispatch file per session domain, as with messages,
  media, calls, and status.
- The handler is a thin forwarder: it builds the library's
  assertion value from the contract bytes and calls the
  client's passkey response and confirmation methods. A
  library error becomes `BackendEvent::PasskeyFailed` with
  the shared error wording (`error_words` in the whatsapp
  util module) and the stage flag for that command:
  `continuation: false` for the assertion, `true` for the
  confirmation. A premature confirmation is refused by the
  library without consuming the attempt, and that refusal
  surfaces the same way.
- Translation: the library's pairing events are mapped in
  `crates/backend/src/whatsapp/translate/mod.rs` (the
  `PairPasskeyRequest`, `PairPasskeyConfirmation`, and
  `PairPasskeyError` arms), with unit tests in
  `crates/backend/src/whatsapp/translate/tests/passkey_translate_tests.rs`.

## Layer 3: the ceremony seam (core service trait)

The ceremony itself lives in the shared `passkey` crate,
in `crates/passkey/src/lib.rs`, behind two traits:

- `AssertionEngine` is the production seam: one ceremony per
  call, given the parsed request, the transport the user
  picked, and a UI bridge. Tests substitute a scripted
  engine, so options parsing, ceremony driving, assertion
  assembly, and error mapping are all provable without
  hardware.
- `CeremonyUi` is the bridge back to the panel: progress
  events flow out, PIN answers flow back. The production
  implementation, `ChannelUi` in the same file, forwards over
  a channel and wakes the UI; a PIN answer waits on a bounded
  budget, and a dropped channel reads as a cancellation.

Around the traits, the module owns everything that must be
right exactly once:

- `PasskeyRequest::parse` validates the server's options
  fail-closed: a malformed field is an error, never a
  silently weakened request (a dropped allow-list entry
  would turn a named credential into a discoverable one).
  The verbatim JSON is kept alongside the parsed fields.
- `assemble_assertion_json` builds the assertion in the
  library's exact field order and base64url encoding.
- `PasskeyFailure` is the closed failure vocabulary
  (cancelled, no authenticator, no credential, timeout, PIN
  blocked, invalid options, engine error), and its
  `describe()` is the single source of the user-facing
  wording. The panel never invents a reason.
- `PasskeyStage` is the gate's outstanding stage
  (`AwaitingAssertion` with the verbatim options,
  `AwaitingConfirmation` with the code), and `CeremonySlot`
  is the panel-visible ceremony state (phase, pending PIN
  prompt, phone-transport QR matrix, PIN draft, message
  inbox, submitted latch).

The ceremony runs on its own thread (see layer 6), never on
the UI thread and never inside the backend.

## Layer 4: the platform adapter

One adapter per platform reality, selected in one place:

- `platform_engine()` in `crates/passkey/src/lib.rs`
  returns the production engine for the platform. On Linux
  that is `LibWebAuthnEngine` in
  `crates/passkey/src/engine.rs`, a module compiled only
  on Linux, driving a FIDO2 authenticator over USB HID,
  Bluetooth LE, or the hybrid (caBLE) phone transport through
  the `libwebauthn` crate (a Linux-only dependency in
  `crates/passkey/Cargo.toml`). The engine owns a small Tokio
  runtime on the ceremony thread; the app itself stays
  synchronous.
- On every other platform the adapter is `UnsupportedEngine`,
  in the same module: it fails the gate at once with an
  honest "not supported on this platform yet" failure,
  instead of leaving the gate waiting on a ceremony that can
  never run. It is compiled under `cfg(test)` on Linux too,
  so the stub is type-checked everywhere.
- Deliberate exclusions are stated in the module, not left
  implicit: NFC security keys are not enabled, because the
  system stack they need is not shipped.

Rule for the next feature: a new platform is a new adapter
module plus the one selection arm, following the platform
seam rule in `MODULES.md`; shared code gains no per-OS
branches. A platform with no adapter gets the honest
unsupported adapter, never a silent wait.

## Layer 5: the fake implementation

The fake backend models the whole gate, in
`crates/backend/src/fake/mod.rs`:

- The fixture toggle is the `passkey_required` field. Armed,
  both connect commands emit their code event and then
  `PasskeyRequired` with a syntactically valid fixture
  options JSON; the linked script does not run. The gate's
  two internal stage flags (`passkey_gate_open`,
  `passkey_confirm_open`) track where the flow stands, and a
  new connect flow retires any pending stage.
- `SubmitPasskeyAssertion` against an open gate advances to
  `PasskeyConfirmation` with the fixture verification code;
  `ConfirmPasskeyLink` against an open confirmation runs the
  linked script. Both commands against a closed gate answer
  with a typed `PasskeyFailed` (with the stage flag set as
  the real backend sets it), so a host bug is visible in
  tests instead of silently swallowed. The standard
  fail-once injection applies to both commands.
- Demo reachability: `FakeBackend::demo()` seeds the toggle
  from the `WHATNEXT_FAKE_PASSKEY` environment variable
  (`passkey_fixture_enabled` in
  `crates/backend/src/fake/env.rs`), the same env-fixture
  convention as the business and restriction fixtures. Unset,
  every existing demo fixture and screenshot pair is
  unchanged.

## Layer 6: app adoption and state

- Events land in `crates/app/src/live/events/sync.rs` with
  the other session events: `apply_passkey_required` sets
  the stage and the `LinkStatus::PasskeyRequired` status
  (retiring any ceremony the previous stage left behind),
  `apply_passkey_confirmation` sets the confirmation stage,
  or, when `skip_handoff_ux` is set, sends
  `ConfirmPasskeyLink` at once and stays on the waiting
  state. `PasskeyFailed` settles through the shared settle
  function below. A completed link clears the stage.
- The gate's plumbing is free functions in
  `crates/app/src/live/session/passkey_link.rs`:
  `confirm_passkey_link` (sends the confirmation command),
  `settle_passkey_failure` (retires stage and ceremony, and
  settles the link status with the stage wording),
  `start_passkey_ceremony` and `start_passkey_ceremony_with`
  (spawns the ceremony thread with the platform engine, or a
  test engine), `poll_passkey_ceremony` (drained every frame
  from the event poll in `crates/app/src/live/events/mod.rs`;
  submits a produced assertion only while its gate is still
  the outstanding one), and `answer_passkey_pin`.
- State lives on the live session value, not in an app state
  partition: `LiveSession::passkey` and
  `LiveSession::passkey_ceremony` in
  `crates/app/src/live/live_session.rs`. A ceremony that
  rides a link flow is session state; it needs no
  `statefield` manifest entry and persists nothing. The
  store layer is not touched by this pattern at all.
- Guards worth copying: a ceremony start is refused while
  one is running or an assertion was already submitted under
  the same gate; unusable server options settle the gate at
  once instead of stranding the link; a ceremony thread that
  dies without a final message settles the gate as an engine
  failure instead of waiting forever.

## Layer 7: UI placement

- The gate owns the connect card: in
  `crates/app/src/connect.rs`, when a passkey stage is
  outstanding the card's content is the passkey panel in
  either pairing mode (QR or pairing code), and the pairing
  controls are replaced until the gate settles. The QR and
  code state underneath is left untouched; the gate rides on
  the pairing that is already open.
- The panel itself is `connect_passkey_panel` in
  `crates/app/src/connect_passkey.rs`: the assertion stage
  shows the transport chooser (security key, phone), the
  running ceremony's phase line (including the phone
  transport's QR matrix), the PIN prompt when the
  authenticator asks, and a verifying state once an assertion
  was submitted; the confirmation stage shows the code and
  the confirm button, which calls `confirm_passkey_link`.
- PIN hygiene is part of the pattern: the PIN exists only in
  the panel's draft field and the reply channel, the draft
  is wiped when the prompt is answered and whenever the
  ceremony retires, and the PIN is never written to disk,
  state, or a log.
- Strings are `connect.` keys in
  `crates/app/locales/shell.toml` (status lines, panel
  titles, phase lines, PIN prompts, the confirmation body),
  looked up with `t()` and `tf()` like every other surface.

## Layer 8: error surfaces

There is exactly one settle path, `settle_passkey_failure`
(layer 6), and both failure origins use it: the backend's
`PasskeyFailed` event, and a ceremony that failed locally
before an assertion could be submitted. The link status
settles as `LinkStatus::Failed` with one of two stage
prefixes, chosen by the typed stage flag, never by parsing
a message: "Passkey verification failed" for the assertion
stage, "Passkey confirmation failed" for the verification
stage, followed by the failure's own wording (the backend's
message, or `PasskeyFailure::describe()` for a local
ceremony). If the session is already linked, the failure is
recorded without disturbing the linked status.

## Layer 9: tests, per layer

- Contract and fake: `passkey_gate_flow_links_only_after_confirmation`,
  `a_new_connect_flow_retires_a_pending_passkey_confirmation`,
  and `passkey_commands_fail_honestly_without_an_armed_gate`
  in `crates/backend/src/fake/tests.rs`, plus
  `the_demo_fake_arms_the_passkey_gate_only_from_the_environment`
  for the demo toggle (in the tests module of
  `crates/backend/src/fake/env.rs`, beside the toggle it
  exercises).
- Translate: `passkey_translate_tests.rs` beside the
  translation (request, confirmation, and error mappings).
- Ceremony seam: `crates/passkey/src/tests.rs` (options
  parsing and its malformed cases, assertion assembly against
  the library shape, the scripted-engine ceremony, the PIN
  round trip, the unsupported engine's honest failure).
- App adoption: `crates/app/src/live/events/passkey_gate_tests.rs`
  (stage setting, confirmation dispatch, the skip-handoff
  path, failure settling, link completion clearing the
  stage, and the ceremony driving tests that submit a
  produced assertion, settle a ceremony failure, round-trip
  a PIN, and refuse unusable options at once).

## Layer 10: demo reachability and live verification

- Demo: the `connect-passkey-gate` scenario in
  `scripts/shots.toml` runs the fake demo with
  `WHATNEXT_FAKE_PASSKEY=1` on the connect screen and
  captures the gate panel. The ceremony itself needs a real
  authenticator, so the capture records the gate surface,
  not a completed check; that limit is stated in the
  scenario's notes and in `docs/SCREENSHOTS.md`.
- Live: the end-to-end proof is a paired-device check with a
  passkey-gated account (the DIR-001 C-10 and C-17 checks).
  It
  runs with a real pairing, like every live check
  in this project; until it runs, the fake and unit layers
  above are the proof, and `docs/FEATURE-MATRIX.md` says so
  in the passkey row.

## The recipe, for the next ceremony feature

1. Fix the boundary (layer 0): what the library or OS hands
   over verbatim, and what finished artifact it accepts.
2. Add the small contract family (layer 1): one submit
   command with the opaque artifact, one confirm command if
   the flow has a user-checked stage, and events for
   required, confirmation, and failed, with stage as a typed
   field.
3. Write the thin real handler and the translation arms
   (layer 2), failures as the failure event with shared
   error wording.
4. Build the ceremony seam in the app (layer 3): a trait for
   the ceremony, a UI bridge trait, fail-closed parsing of
   the server's input, byte-exact artifact assembly, and a
   closed failure vocabulary that owns the user wording.
5. Add one platform adapter per platform reality (layer 4),
   selected in one function, with the honest unsupported
   adapter as the default elsewhere.
6. Model the whole flow in the fake (layer 5), including
   typed failures for commands against a closed gate and
   fail-once injection; seed the demo toggle from a
   `WHATNEXT_FAKE_*` environment variable.
7. Adopt in the app (layer 6): events applied with the
   session events, plumbing as free functions in the session
   module, state on the live session, one settle function
   for every failure origin, and the running/submitted
   guards.
8. Place the UI where the flow already lives (layer 7): the
   gate replaces the owning card's content while it is
   outstanding, secrets live only in a draft field and a
   reply channel, and every string is a locale key.
9. Test per layer (layer 9) and make the surface reachable
   in demo mode with a screenshot scenario (layer 10) in
   the same change; add the feature matrix row naming the
   tests.
10. State the live check honestly: which paired-device
    check proves the slice end to end, and that the fake
    and unit layers are the proof until it runs.

## What this pattern deliberately does not do

- No persistence: nothing about a ceremony (stage, PIN,
  assertion) is stored; a restarted app simply has no gate
  outstanding until the server presents one again.
- No authentication behavior of its own: the pattern moves
  an artifact between the authenticator, the app, and the
  library. It adds no checks, weakens none, and never
  reformats the server's options or the assertion.
- No second engine shape: a feature that needs no user
  ceremony is not in this class; build it as the plain
  vertical slice in `docs/FEATURE-DEV.md` instead.
