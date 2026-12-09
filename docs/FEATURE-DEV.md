# Feature development: the vertical slice playbook

How a feature or fix lands in whatNext, end to end: the path a
change travels (branch, tests, preflight, checks, review,
merge), and, along that path, the vertical slice a
protocol-visible feature is built as (contract, real backend,
fake backend, app adoption, UI, locales, persistence, tests,
feature matrix, demo reachability).

This document describes the tree as it is. Every file, command,
and rule named here exists in this repository; where another
document owns the details, this one links to it instead of
restating it. If a step here ever conflicts with `MODULES.md`,
`MODULES.md` wins.

## The workflow, in one view

1. Branch one short-lived branch off `staging`, one job per
   branch. Nothing else shares the branch.
2. Build the slice (next section), tests included, in the same
   commits as the code they cover. A behavioral fix lands
   red-then-green: the regression test first, shown failing on
   the unmodified code, then the fix that turns it green.
3. Run the fast loop while iterating (`docs/DEVELOPMENT.md`),
   then the change preflight (`scripts/check-change.sh`), then
   the full test suite on a build machine.
4. Record the test results (totals and HEAD). A
   result without recorded test output is not a result.
5. Open the pull request to `staging` using
   `.github/pull_request_template.md`: what, why, how it was
   tested, and before/after screenshots for any UI change.
   CI runs the fast checks on the pull request: fences,
   locales, docs, format, check, clippy, and tests for the
   affected packages. The full matrix (workspace-wide legs,
   the feature matrix, and the platform test jobs) runs on
   pushes to `main` and on version tags.
6. The branch merges into `staging` after review and green
   CI, and `staging` reaches `main` through a promotion
   pull request. No direct pushes to `staging` or `main`
   (CONTRIBUTING.md section 8).
7. Docs move in the same commit as the code they describe
   (the docs-truth rule, last section). A change that alters a
   version, a behavior, a surface, or a limit updates its docs
   in that commit, not in a later cleanup.

Print this recipe with a domain name substituted, plus the list
of files that domain already has:

```bash
scripts/new-feature-checklist.sh chats
```

The script is print-only: it generates no code and edits no
files. The fences are never bypassed by scaffolding.

## The vertical slice, layer by layer

A protocol-visible feature touches the layers below, in this
order. Not every change touches every layer: a panel-only
change starts at layer 5, and a store change (layer 7) happens
only when the feature persists something new. Skipping a layer
is a decision the pull request states, not an oversight.

### 1. Contract

- Add the command variant to `BackendCommand` in
  `crates/backend/src/contract/commands.rs`, the answering
  event variant (or pair: success and failure) to
  `BackendEvent` in `crates/backend/src/contract/events.rs`,
  and any shared payload types to
  `crates/backend/src/contract/types.rs`.
- The contract is backend-neutral: no protocol library type
  crosses this boundary. Payloads are plain data (strings for
  JIDs, integers for timestamps), documented field by field,
  including what answers the command and what a failure looks
  like. The existing variants are the style guide: most name
  their answering event in their doc comment.
- A small family of related actions is one command with a
  payload enum in `types.rs`, not one command per action. The
  chat actions are the model: `BackendCommand::ChatAction`
  carries a `ChatAction` value (archive, pin, mute, lock,
  favorite, and their inverses).

### 2. Real backend handler

- Route the command in the session dispatch chain,
  `crates/backend/src/whatsapp/session/dispatch.rs`
  (`dispatch_command`): each domain claims its commands through
  a `try_handle` function that returns the command unclaimed
  when it is not theirs, and the chain ends in an unreachable
  arm, so an unrouted command is a compile-time-visible bug,
  not a silent drop.
- Per-domain dispatch lives beside it:
  `crates/backend/src/whatsapp/session/dispatch_messages.rs`,
  `dispatch_media.rs`, `dispatch_calls.rs`,
  `dispatch_status.rs`, and `dispatch_passkey.rs` for the
  passkey commands. Domains without a session file keep their
  handler in their own module under
  `crates/backend/src/whatsapp/` (for example `business.rs`,
  `groups.rs`, `channels.rs`, `community.rs`, `profile.rs`),
  called from the same chain.
- Translation between protocol types and contract types lives
  in `crates/backend/src/whatsapp/translate/`, one file per
  domain (`messages.rs`, `groups.rs`, `profile.rs`, `calls.rs`,
  `preview.rs`). Keep protocol shapes inside this layer and
  the `whatsapp/` modules; the rest of the backend speaks only
  the contract.
- Failures answer with the failure event from layer 1, with a
  human-readable message. A handler never drops a command
  silently and never panics on protocol input.

### 3. Fake backend handler

- Implement the same command in the fake backend so tests and
  demo mode can exercise the feature with no account:
  `crates/backend/src/fake/`, one file per domain (`chats.rs`
  holds the scripted chat fixtures, `messages.rs` claims the
  message and chat-action commands, `business.rs` the business
  commands, and so on for `calls.rs`, `channels.rs`,
  `groups.rs`, `profile.rs`, `status.rs`, and the rest).
- The fake claims commands through the same `try_handle` chain
  shape, rooted in `crates/backend/src/fake/mod.rs`. A new
  domain file registers its module there and joins the chain.
- Fixtures are deterministic and named for the surface they
  script (the `fixture_` and `scripted_` functions in
  `crates/backend/src/fake/business.rs` and
  `crates/backend/src/fake/chats.rs` are the pattern). The fake
  honors the failure-injection convention the contract tests
  use: a command can be made to fail once, and the fake then
  emits the same failure event the real backend would.
- A command the fake does not implement is a slice that is not
  done: demo mode and the contract tests both run on the fake.

### 4. App adoption

- The app consumes the new event in `crates/app/src/live/`:
  outbound commands are sent from the domain module that owns
  the surface (`crates/app/src/live/business.rs` for business
  surfaces, `crates/app/src/live/actions.rs` for chat actions),
  and inbound events are applied in
  `crates/app/src/live/events/` (one module per domain, for
  example `messages.rs`, `profile.rs`, `groups.rs`,
  `calls.rs`, with `mod.rs` routing each `BackendEvent` to its
  handler).
- Apply functions mutate app state and nothing else: they do
  not draw, and they do not call the protocol. Optimistic UI
  updates pair with a rollback on the failure event (the chat
  action rollback lives in
  `crates/app/src/live/changed/`, with the chat-state appliers).
- Session lifecycle concerns (starting, restoring, tearing
  down) belong to `crates/app/src/live/session/`, not to the
  feature's event handler.

### 5. UI surface and state

- Draw the surface in its owning module: panels in
  `crates/app/src/panels/`, the chat list in
  `crates/app/src/chatlist/`, the open conversation in
  `crates/app/src/conversation/`, rich message surfaces in
  `crates/app/src/rich_ui/`, settings in
  `crates/app/src/settings/`. Pure drawing helpers that need no
  app state belong in `crates/ui-kit`.
- New state goes into the owning domain partition under
  `crates/app/src/state/` (one file per domain: `chatlist.rs`,
  `panels.rs`, `session.rs`, and their siblings; the partition
  map is `docs/STATE-FIELDS.md`). Root `App` fields are frozen.
- A new field in a partitioned struct needs a `statefield`
  manifest entry in `scripts/module-fences-manifest.txt`. Do
  not guess the format: run the preflight
  (`scripts/check-change.sh`) and the fence prints the exact
  line to append, once the field is approved in review. The
  manifest only ever shrinks or swaps under the successor rule
  in `MODULES.md`; ceilings are never raised.
- Colors, fonts, and spacing come only from theme tokens, and
  every new screen is reachable in demo mode and selectable
  with `--screen <name>` (the `Screen` enum in
  `crates/app/src/state/layout.rs`, parsed in
  `crates/app/src/state/args.rs`), so screenshots stay
  reproducible. CONTRIBUTING.md sections 6 and 7 hold the full
  UI and design-note rules; a new Settings row is a design-note
  surface and registers its title and keywords as locale keys.

### 6. Locale keys

- Every new user-facing string is a key in the owning domain
  file under `crates/app/locales/` (the seven files:
  `common.toml`, `shell.toml`, `chatlist.toml`,
  `conversation.toml`, `calls.toml`, `panels.toml`,
  `settings.toml`), looked up with `t()` or `tf()` from
  `crates/app/src/i18n.rs`. The key's first segment names its
  domain and must match the file it sits in; the fences enforce
  ownership, no duplicates, and that every looked-up key exists.
- Indonesian mirrors the same split under
  `crates/app/locales/id/` for the domains it covers;
  `docs/I18N.md` states which surfaces must stay fully
  translated. Never hardcode a user-facing string in draw code.

### 7. Store, only if the feature persists

- Persistence lives in `crates/store`. Schema changes follow
  the ladder in `crates/store/src/schema.rs`: `migrate()` steps
  from the stored `PRAGMA user_version` up to `SCHEMA_VERSION`
  (declared in `crates/store/src/lib.rs`), one numbered step
  per version, each step's DDL and its version bump committing
  together, and a newer-than-supported file refused with
  `StoreError::SchemaTooNew`. Never edit a landed step; add the
  next one and bump the constant in the same change.
- Not everything persisted is schema: synced sets that the
  backend owns (labels, quick replies) live in the store's
  domain modules (for example `crates/store/src/chats.rs`)
  without a schema step when no table shape changes.

### 8. Tests, per layer

- Contract test: extend the style of
  `crates/backend/tests/contract.rs` (sibling files exist for
  channel admin, poll and quiz, and status privacy): drive the
  fake through `BackendCommand` values and assert the answering
  events and the resulting state, including the failure path.
- Fake and handler units: tests beside the code, in the fake's
  and the translate layer's own test modules, covering the
  fixture shapes and the translation of the protocol shapes
  the feature introduces.
- App tests: an inventory-named test for the event application
  and, for UI state, the optimistic update and its rollback.
  App test names are the gate's inventory (see
  `docs/TESTING.md`): a new name appears in the inventory diff,
  and a renamed or deleted name must be explained in the
  evidence.
- A bug fix carries the regression test that fails before the
  fix, whenever the bug is testable at all (CONTRIBUTING.md
  section 6).

### 9. Feature matrix row

- Add or update the feature's row in `docs/FEATURE-MATRIX.md`:
  the protocol capability, the app surface, the demo and fake
  behavior, and the tests column naming the tests from layer 8.
  The docs checker verifies that every test name cited in that
  column exists in the sources, so cite real names. The matrix
  states honest limits; a partial slice says what is missing
  instead of claiming the whole feature.

### 10. Demo reachability and screenshots

- The feature must be reachable in demo mode
  (`cargo run -p app -- --demo`) and in scripted live mode
  (`cargo run -p app -- --live --fake-backend --fake-linked`),
  driven by the fake from layer 3. A surface that only a real
  account can reach cannot be screenshot or reviewed.
- UI changes ship before and after screenshots at identical
  framing, taken with the demo screen flags, for example
  `cargo run -p app -- --demo --screen <name>` (the pull
  request template carries the same instruction). The extra
  QA flags that open a specific panel or dialog are catalogued
  in `crates/app/src/state/args.rs`.

## Worked example A: a chat action, end to end

Traced on the archive action of the chat-action family; every
other action in the family follows the same path.

1. Contract: `BackendCommand::ChatAction` in
   `crates/backend/src/contract/commands.rs`, carrying a
   `chat_jid` and a `ChatAction::Archive` value (the enum is in
   `crates/backend/src/contract/types.rs`). Failure answers as
   `BackendEvent::ChatActionFailed`.
2. Real handler: claimed in
   `crates/backend/src/whatsapp/session/dispatch_messages.rs`,
   which calls the protocol chat actions (archive, pin, mute,
   lock, and favorites through
   `crates/backend/src/whatsapp/favorites.rs` for the two
   whole-list actions) and emits `ChatActionFailed` on error.
3. Fake handler: claimed in
   `crates/backend/src/fake/messages.rs`, which flips the
   scripted chat's `archived` flag, honors fail-once injection
   by emitting `ChatActionFailed`, and otherwise reports the
   updated chat the way the real sync would.
4. App adoption: the chat list sends the command from the live
   actions path, the event application and the failure
   rollback live in `crates/app/src/live/events/messages.rs`
   and `crates/app/src/live/changed/`, and the optimistic
   archive is undone when `ChatActionFailed` arrives.
5. UI and state: the Archived filter and the chat row menus in
   `crates/app/src/chatlist/` draw the surface; the state is
   the chat model's own flags, so this family needed no new
   state field.
6. Locales: the menu and filter strings are `chats.` keys in
   `crates/app/locales/chatlist.toml`.
7. Store: no schema step; archive state arrives by sync and is
   held in the archive like any other chat flag.
8. Tests: the contract test
   `chat_action_commands_update_the_chat_row` in
   `crates/backend/tests/contract.rs` (with
   `mute_and_unpin_chat_actions_round_trip` beside it), fake
   tests in `crates/backend/src/fake/tests.rs`, and app tests
   under `crates/app/src/live/changed/` and
   `crates/app/src/live/events/`.
9. Matrix: the row "Archive / unarchive chat" in
   `docs/FEATURE-MATRIX.md` cites that contract test.
10. Demo: the fake's scripted chats can be archived in demo
    mode, and the Archived filter shows the result.

## Worked example B: a business action, end to end

Traced on fetching and saving the account's own business
profile, the best-shaped business family in the tree.

1. Contract: `BackendCommand::FetchOwnBusinessProfile` and
   `BackendCommand::UpdateOwnBusinessProfile` (carrying a
   `LiveBusinessProfileUpdate` delta) in
   `crates/backend/src/contract/commands.rs`, the payload types
   `LiveBusinessProfile`, `LiveBusinessDayHours`,
   `LiveBusinessCategory`, and `LiveBusinessProfileUpdate` in
   `crates/backend/src/contract/types.rs`, and the answering
   pairs `OwnBusinessProfileFetched` /
   `OwnBusinessProfileFetchFailed` and
   `OwnBusinessProfileSaved` / `OwnBusinessProfileSaveFailed`
   in `crates/backend/src/contract/events.rs`.
2. Real handler: `try_handle_business` in
   `crates/backend/src/whatsapp/business.rs`, claimed early in
   the dispatch chain in
   `crates/backend/src/whatsapp/session/dispatch.rs`.
3. Fake handler: `try_handle_business` in
   `crates/backend/src/fake/business.rs`, serving
   `fixture_own_business_profile`, merging an update with
   `merge_business_update`, and scripting the category
   directory with `fixture_business_categories`.
4. App adoption: `crates/app/src/live/business.rs` sends the
   fetch (`ensure_own_business_profile`), applies the answers
   (`apply_own_business_fetched`,
   `apply_own_business_fetch_failed`, and the save appliers),
   and builds the editor's save dispatch.
5. UI and state: the editor is the own-business section of the
   profile form (there is no standalone business settings
   page; the matrix row says so), seeded by
   `OwnBusinessForm` in the app state.
6. Locales: the editor strings are `business.` keys in
   `crates/app/locales/panels.toml` (the panels domain file
   owns the `business` prefix; the ownership mapping is in
   `scripts/check_modules.py`). The editor itself is drawn in
   `crates/app/src/profile/own_business.rs`, and its form
   state, `OwnBusinessForm`, lives in
   `crates/app/src/state/business.rs`.
7. Store: no schema step for the profile itself; the synced
   business sets that do persist (labels, quick replies) live
   in `crates/store/src/chats.rs`.
8. Tests: fake fixtures and contract coverage in the backend,
   and the app editor tests named in the matrix row
   (`own_business_editor_opens_with_fetched_values`,
   `own_business_form_builds_a_delta_with_only_changed_fields`,
   `own_business_editor_save_dispatches_update_with_the_edited_payload`,
   `own_business_save_failure_renders_in_the_editor`).
9. Matrix: the row "Own business profile (editing)" in
   `docs/FEATURE-MATRIX.md`, including its stated bounds (no
   cover photo; the business name is a readout, and the
   timezone rides the hours delta without a painted control).
10. Demo: the fake scripts an own business profile, so the
    editor opens, edits, saves, and fails on cue in demo mode.

## Worked example C: a panel-only change

Traced on the Starred messages panel; use it for any surface
that reads state the app already has and needs no protocol
change.

1. No contract, backend, fake, or store change. The slice
   starts at layer 5, and the pull request says so.
2. Pure logic goes in `crates/core` when it is testable without
   a window: the panel's collection and ordering are
   `core::filter::starred_messages`.
3. The panel itself is `crates/app/src/panels/starred.rs`: it
   builds a starred-only view of the chats, draws the list,
   and opens the chosen chat asking the stream to scroll to
   the message. It is dispatched from the shell's screen match
   in `crates/app/src/shell/mod.rs` as `Screen::Starred` (the
   enum is in `crates/app/src/state/layout.rs`).
4. State stays in the panels partition,
   `crates/app/src/state/panels.rs` (the memoized
   starred view), under the `statefield` rules of
   layer 5.
5. Strings are `starred.` keys in
   `crates/app/locales/panels.toml` (with shared `nav.` and
   `common.` keys from their own files); reachability is demo mode
   plus the screen flag, and a dedicated QA flag
   (`--dock-starred` in `crates/app/src/state/args.rs`) opens
   the related dock page for screenshots.
6. Tests are core unit tests for the pure filter and app tests
   for the panel state; the matrix gains a row only when the
   panel is a user-facing feature in its own right.

## Companion: platform-backed ceremony features

One family of slices has its own companion document: features
where the protocol library stops at a boundary and the app
must run an OS or hardware ceremony (a WebAuthn passkey check
is the landed instance), then hand the ceremony's result back
across the contract. `docs/PLATFORM-FEATURES.md` codifies that
pattern layer by layer from the passkey slice: the ceremony
seam and its traits, the per-platform adapter rule, the fake's
gate fixture and its demo env toggle, the session-side state
and settle path, and the per-layer tests. Build a ceremony
feature from that document; build everything else from the
slice above.

## Preflight, gate, evidence, review

Setup and the fast loop come first (`scripts/setup.sh`,
`scripts/dev.sh`; `docs/DEVELOPMENT.md`). Then, in order:

```bash
scripts/check-change.sh
scripts/check-modules.sh --headroom
scripts/test-app.sh
scripts/check-docs.py
```

Commit subjects are checked before pushing with
`scripts/check-commits.sh origin/main..HEAD`, the same command
CONTRIBUTING.md section 8 names.

- `scripts/check-change.sh` is the preflight: the local
  mirror of the CI fences and feature-matrix jobs, run against
  the change's merge-base with `main` (or `--base <ref>`).
  It runs the module fences plain and with `--ratchet <base>`,
  clippy with the workspace lint table, and the standalone
  feature-matrix checks, and it separates violations the change
  introduces from inherited drift. `--fences-only` is the fast
  leg; `--full` gates the whole tree. See CONTRIBUTING.md
  section 4.
- `scripts/check-modules.sh` runs the full fence set: module
  fences, the locale checker, the icon checker, and the docs
  checker (`scripts/check-docs.py`, also runnable on its own).
  The docs checker verifies that paths named in the dev docs
  exist, that version literals match the workspace version,
  and that this document's claims stay true of the tree.
- `scripts/test-app.sh` is the runner: non-app suites
  directly, the app suite in fresh-process chunks, failures
  re-run in isolation and classified against the recorded
  baseline and the known flake in `docs/TESTING.md`. The full
  gate also runs the plain workspace test command on a box;
  the runner is how its failures are read.
- The full gate is the one in CONTRIBUTING.md section 4 (fmt,
  workspace check, clippy with warnings denied, workspace
  tests, the standalone `backend` and `store` checks, the
  fences plain and with `--ratchet`), run on a build machine
  through `scripts/box-gate.sh`:

```bash
scripts/box-gate.sh --box <box-id> --branch <branch>
```

  Heavy work never runs on the maintainer machine, and pushes
  are SSH-only from the maintainer side; boxes carry no SSH
  key and never push.
- Evidence: the box bundle (`meta.txt`, `gate.log`,
  `summary.txt`, `inventory.txt`, `inventory.sha256`) plus the
  pull request's tested
  section. Report totals in the gate's own terms (passed,
  failed, ignored, by name for failures), the inventory hash,
  and the exact HEAD the gate ran at.
- Review: one pull request, one intention. Reviewers check the
  gate, the tests per layer, the screenshots, and the docs
  updates. A red check is not reviewed until it is green.

## Merge and release

- Merge to `staging` is by pull request with a merge commit,
  only when the required CI checks are green and the review
  is done (CONTRIBUTING.md section 8); `staging` then reaches
  `main` through a promotion pull request. Rebase the branch
  onto `staging` to resolve conflicts before merging; never
  cherry-pick.
- Releases are version tags on `main`, and only a version tag
  builds the release app. The release notes format
  and the changelog rules are in CONTRIBUTING.md section 8 and
  the pull request template. A user-visible change carries its
  changelog entry in the same pull request.

## The docs-truth rule

Docs are part of the change, not a follow-up:

- The same commit that changes code updates every doc the
  change makes stale: this playbook, `CONTRIBUTING.md`,
  `MODULES.md`, `docs/FEATURE-MATRIX.md`, `docs/TESTING.md`,
  and any version string the change touches, wherever it sits.
- No doc may describe behavior the tree does not have. When in
  doubt, the tree wins and the doc is cut down to it.
- `scripts/check-docs.py` runs inside
  `scripts/check-modules.sh` and therefore inside the gate, so
  a stale path or version literal fails the change that
  introduced it.
