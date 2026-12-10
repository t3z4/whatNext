# For your agent

How an AI agent drives and verifies the real whatNext app.
Everything here is opt-in and local: no network listener is
ever opened. The debug inspector and the dev-agent flags
(`--state-dump`, `--diagnostic-bundle`, `--dev-protocol`)
compile into debug and test builds only; in a release build
they are inert, and `--debug` writes structured logs alone.

## Run modes

```bash
cargo run -p app -- --demo                      # deterministic dataset, no network
cargo run -p app -- --fake-backend --fake-linked # live mode, scripted fake backend
cargo run -p app -- --debug                     # banner, inspector, tracing to data dir debug/
```

## Open any surface by flag

`--surface <name>` opens a top-level screen or a dialog/panel
surface at startup. Names: `chats`, `calls`, `channels`,
`groups`, `communities`, `starred`, `archived`, `locked`,
`labels`, `updates`, `bug-center`, `settings`, `connect`, `debug`,
`new-chat`, `new-contact`, `new-group`, `new-group-info`,
`create-community`, `calls-picker`, `call-link-create`,
`calls-join-link`, `profile`, `verify`, `catalog`, `help`,
`blocked`, `own-business-editor`, `status-composer`,
`status-viewer`, `pair-form`, `gallery-item-menu`,
`event-calendar`, `lock-prompt`, `error-notice`.
Pair with `--demo` or the fake backend for deterministic
screenshots; `scripts/shots.toml` is the scenario catalog and
`scripts/shots.py --check-catalog` keeps flags and catalog in
lockstep. Fake-backend fixture toggles are `WHATNEXT_FAKE_*`
environment variables (see `crates/backend/src/fake/env.rs`).

## JSON state dump

```bash
cargo run -p app -- --demo --state-dump /tmp/whatnext-state.json
```

Written on the first frame, owner-only on Unix. Schema 1:
app/version/git/target, screen, theme, layout flags, live and
fake-backend mode, link status, chat and unread counts,
selected chat id, loaded message count, notice and trace
counts, and the surface list. Counts and mode only: never
names, titles, JIDs, phone numbers, or message bodies, so a
dump is safe to attach to a bug report.

## Diagnostic bundle (one click)

```bash
cargo run -p app -- --diagnostic-bundle
```

Exports `<data dir>/debug/whatNext-debug-bundle.zip` on the
first frame with no dialog: redacted debug logs, event
timeline JSON, `state-summary.json` (the state dump above),
build info, and the latest crash report if one exists.
Message bodies are excluded; including them is only possible
through the explicit opt-in checkbox in the debug banner's
export dialog (`--debug`). Nothing is uploaded anywhere;
attach the file to a GitHub issue yourself.

## Dev protocol (drive the running app)

```bash
cargo run -p app -- --demo --dev-protocol
```

The app polls `<data dir>/dev-protocol/request.json` (implies
`--debug`). Write one JSON request, read `response.json`:

```json
{"id": "1", "action": "state"}
{"id": "2", "action": "navigate", "screen": "settings"}
{"id": "3", "action": "select_chat", "chat_id": 6}
{"id": "4", "action": "surfaces"}
{"id": "5", "action": "export_bundle"}
{"id": "6", "action": "screenshot"}
{"id": "7", "action": "search", "query": "hello"}
{"id": "8", "action": "archive", "chat_id": 6, "archived": true}
{"id": "9", "action": "send_text", "chat_id": 6, "text": "hello"}
{"id": "10", "action": "assert_state", "field": "screen", "equals": "chats"}
```

Responses are `{"id": ..., "ok": true, "result": {...}}` or
`{"id": ..., "ok": false, "error": "..."}`. The request file
is consumed after handling; ids are deduplicated. `screenshot`
writes `dev-protocol/screenshot.png` on the next frame.
`export_bundle` never includes message bodies. `search`
returns a match count only. The mutating actions (`archive`,
`send_text`) run only in demo mode or on the fake backend and
are refused on a real linked account; `send_text` additionally
needs the fake-backend live session. `assert_state` compares
one state-dump field and answers `ok` plus the actual value, so
an agent can assert without parsing the whole dump. The
channel is
a local file in the owner-only data directory; it exists only
while `--dev-protocol` is passed.

## Verify your change

Run the public checks from section 4 of `CONTRIBUTING.md`
locally; CI runs the same checks, scoped to the packages a
pull request affects:

```bash
scripts/check-change.sh --base "$(git merge-base HEAD origin/staging)"
scripts/check-modules.sh   # boundaries, locales, icons, docs
scripts/check-docs.sh      # documentation consistency
scripts/ci/gate.sh --with-check --skip-release
                           # format, check, clippy, tests
scripts/test-app.sh        # full test suite via the repo runner
```

Check legs, baseline failures, and how to read a red run:
`docs/TESTING.md`. Module map: `MODULES.md`. Feature status:
`docs/FEATURE-MATRIX.md`.
