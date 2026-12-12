# For your agent

How an AI agent drives and verifies the real whatNext app.
Everything here is opt-in and local: no network listener is
ever opened. The debug inspector and the dev-agent flags
(`--state-dump`, `--diagnostic-bundle`, `--dev-protocol`)
compile into debug and test builds only; in a release build
they are inert, and `--debug` writes structured logs alone.

## Headless test runner (no window)

The fastest check needs no display and no clicking. The
`agent_test` example drives the backend contract against the
deterministic fake backend only: offline, reproducible, and
unable to address any chat except the scripted `dm` and `group`
fixtures. It is an example, so it is not part of the shipped
binary, and it opens no listener.

```bash
cargo run -p backend --example agent_test -- list
cargo run -p backend --example agent_test -- scenario smoke --out /tmp/whatnext-agent
cargo run -p backend --example agent_test -- scenario send-archive --out /tmp/whatnext-agent
cargo run -p backend --example agent_test -- scenario search --out /tmp/whatnext-agent
```

Each scenario prints one JSON report (`ok`, `checks_passed`,
`checks_failed`, `error`, counts-only `state`) and, with
`--out`, writes `report.json`, `state.json`, and
`events.jsonl` (event kinds only) there. Exit codes: 0 pass,
1 a check failed, 2 bad usage, 3 timeout or backend error.
Reports never carry message bodies, titles, or JIDs.

For step-by-step control, `repl` reads one JSON command per
line on stdin and answers one JSON object per line:

```bash
cargo run -p backend --example agent_test -- repl
{"cmd":"wait_connected"}
{"cmd":"send_text","chat":"dm","text":"hello"}
{"cmd":"archive","chat":"dm","archived":true}
{"cmd":"search","query":"hello"}
{"cmd":"state"}
{"cmd":"quit"}
```

Ready-made prompts for an agent session:

- "Test send and archive headlessly" means run the
  `send-archive` scenario above and report `ok`, the check
  lists, and the exit code.
- "Test search headlessly" means run the `search` scenario.
- "Is the backend contract healthy" means run `smoke` first,
  then the scenario closest to the change.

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

The GPUI shell (`cargo run -p gpui-app -- --demo
--state-dump /tmp/whatnext-state.json`, or
`--diagnostic-bundle`) answers the same two flags on its
first frame, debug and test builds only and inert in
release, over the same counts-only schema 1 minus the git
and target stamps this crate does not mint. Its bundle
timeline is the in-app log ring and bodies never ride it.
It also answers `--dev-protocol` below on the same terms,
and `--debug` stands its banner and inspector there too.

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

The GPUI shell polls the same channel at the same cadence
(`cargo run -p gpui-app -- --demo --dev-protocol`), debug and
test builds only and inert in release, with the same request
and response shapes, id dedupe and mutating-action gate. Its
`navigate` names are the ones its `surfaces` action returns
(`chats`, `calls`, `status`, `channels`, `communities`,
`settings`, `theme`, `location`, `media`, `search`,
`archived`, `starred`, `labels`, `about`, `new-chat`,
`business`, `connect`, `bug-center`, `debug`; `updates` also
lands on status), landed through the same doors a tap uses
and verified before answering, so a gate that holds the
window answers an error instead of a screen name. The
archived, starred and labels pages stand on the search
destination, the bug center is an overlay, and `debug`
opens the debug inspector (turning debug mode on with it,
the egui surface hook): while `--debug` stands on a debug
or test build the shell paints the debug banner over the
body, and the inspector names the connection and lists the
live log ring behind its severity choices and substring
filter over module target and message. Behind the app lock every
action refuses. `screenshot` refuses by name in the GPUI
shell: the pinned GPUI stack documents no live-window
capture path, and no fixture render stands in for the
window.

## Live test (owner present, opt-in)

Real-device pairing is never a default. The `pair_harness`
example dry-runs unless `--live` is passed, and a live run
refuses to start unless every number it can touch is in the
owner-set `WHATNEXT_LIVE_ALLOWLIST`. It uses the isolated
`pairtest` account slot, exports no session credentials, and
its plan, event summaries, and final `REPORT` JSON carry case
results only: no numbers, names, JIDs, or message bodies. The
pairing code is printed once for the owner at the terminal.

```bash
# Dry run: validate arguments, print the plan, touch nothing.
cargo run -p backend --example pair_harness -- <pairing-number>

# Live, owner present to enter the pairing code. Sending one
# test message to the owner's second number is a separate
# opt-in and the target must also be allowlisted.
WHATNEXT_LIVE_ALLOWLIST=<pairing-number>,<second-number> \
  cargo run --release -p backend --example pair_harness -- \
  <pairing-number> --live --allow-send --send-to <second-number>
```

Cases are `pair`, `connect`, and, when sending, `send_text`;
the report lists each case with `ok` true or false and the
exit code is 0 only when every case passed. Ready-made prompt:
"Live-test pairing and one send to my second number" means run
the dry run first, show the plan, and run the live command only
with the owner present to enter the code.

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
