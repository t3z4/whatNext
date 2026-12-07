# RIF-245 audit: session isolation (logout + new session shows the old session's history)

Date: 7 Dec 2026. Base: nightly cc84d65. Issue: RIF-245 (Bug, High).

## Verdict: REAL DEFECT, root cause found

A new session reads the previous session's message history because the
chat archive is a single unscoped file that survives logout, while the
session identity does not. This is not a session_id scoping bug in the
sense of a wrong id being used: there is no per-session scoping at all.
It is a logout-cleanup gap: the backend wipes the account directory on
logout, the app deliberately keeps `archive.db`, and the next start
reloads it verbatim.

## Causal chain (traced in code, base cc84d65)

1. One archive for every account. `App::start_live`
   (`crates/app/src/live/session/start.rs`) opens
   `data_dir.join("archive.db")` under one key from
   `store::load_or_create_key(&data_dir)`, for every session. The
   backend config hardcodes `account_id: "default"`
   (`BackendConfig { data_dir, account_id: "default".to_owned(), db_key }`),
   and the account id scopes only the protocol session store
   (`accounts/<id>/session.db`), never the archive.
2. The backend wipes its side on logout. `BackendCommand::Disconnect`
   sets the `logged_out` flag (`crates/backend/src/whatsapp/session/dispatch.rs`),
   and once the run ends `WhatsappBackend` calls
   `remove_account_dir_after_logout(&config.account_dir())`
   (`crates/backend/src/whatsapp/mod.rs`), deleting the device identity
   and protocol state. Its doc comment states the asymmetry outright:
   "The chat archive is a separate, deliberate local store at the
   data-dir root and is NOT removed: logging out ends the link, it
   does not erase the user's saved chats."
3. The app keeps the archive on logout. `App::end_live_session`
   (`crates/app/src/live/session/lifecycle.rs`) drops the session
   object and clears the live mirrors, but its doc comment says:
   "The chat archive on disk is untouched: logging out ends the link,
   it does not erase the local archive, and the next start reloads it
   exactly as before."
4. The next start reloads it. The connect screen's "Link again" button
   calls `start_live` again (`crates/app/src/connect.rs`), which
   reopens the same `archive.db` and spawns the deferred archive-load
   worker; `begin_archive_apply` installs the snapshot (chat list,
   per-chat metadata, then messages slice by slice) into the new
   session's mirrors. The new account therefore sees the old account's
   chats and messages. The same file is also reloaded after a logout,
   quit and relaunch, because `App::new` calls `start_live` at process
   start.
5. `end_live_session` is the exact logout teardown point, never a crash
   path: `poll_backend` only calls it when the channel closed after a
   logout (`logout_requested || status == LoggedOut`); a closure with
   no logout keeps the session and its failure state on screen
   (`crates/app/src/live/events/mod.rs`). So removing the archive
   there cannot wipe history on a crash.

## Hypotheses adjudicated

- Session_id scoping: CONFIRMED as the shape of the defect, but the
  mechanism is absence of scoping (one fixed `archive.db`, one fixed
  `account_id "default"`), not a wrong id lookup.
- Logout cleanup: CONFIRMED as the fix point. The archive is the only
  per-account store that survives logout; the session store, the live
  mirrors, the lock code, the staged sends and the parked links are
  all already dropped at `end_live_session`.
- Session mapping: NOT the cause. The archive load keys on nothing
  account-specific; no mapping is consulted or mistaken.

## Secondary leak in the same flow

`SessionState::blocked_chats` is app-level state, not session state,
and `end_live_session` never clears it. `start_live` migrates a
non-empty in-memory set into the archive when the archive holds no
set (`Ok(None) if !self.session.blocked_chats.is_empty()`), so the
previous account's block list is written into the next account's
fresh archive. The fix clears it at logout. Residual, not fixed here:
a never-resaved legacy `blocked_chats` copy in a pre-migration
`settings.json` is still loaded at startup (`extras.rs`) and would
migrate the same way; it is scrubbed on the next settings save,
which omits the field.

## Out of scope, noted

- Downloaded media (`data_dir/downloads/`, `data_dir/video-cache/`)
  holds plaintext decrypted media of the ended account. It is not
  reachable from a new session (no archive row references it), so it
  is not part of the reported leak; it stays on disk as orphaned
  files. Removing it at logout is a follow-up decision, not taken
  here, because those files may include media the user saved
  deliberately through the app.
- Live WhatsApp pairing was NOT used to prove this (live test is
  parked on a WhatsApp 429; pairing is the owner's tap only). The
  proof is at the session/store level with local sessions: a seeded
  file-backed archive, logout through the real end-of-run path, and
  a fresh `start_live` on the same data dir. The leak path is the
  production `start_live` + archive-load path, so the store-level
  repro exercises the exact code the live report hit.

## Fix (this lane)

At `end_live_session`, after the session (and its store handle) is
dropped and the pending archive load is discarded: remove
`archive.db` and its `-wal`/`-shm` sidecars, best effort, so the
next `start_live` mints a fresh empty archive; clear the in-memory
`blocked_chats` and the stale `archive_reopen` coordinates
(`teardown::clear_ended_session_store`). Fake sessions are exempt:
a fake backend never linked a real account, so its logout must not
delete the on-disk archive (this also keeps the existing logout
tests, which run fake sessions against the machine data dir, from
ever touching a real archive). The two doc comments that asserted
the archive survives logout are updated to the new behavior
(`lifecycle.rs`, backend `remove_account_dir_after_logout`).
Regression test: `session_starts_empty_after_logout` in
`crates/app/src/live/session/session_isolation_tests.rs`.

Residual, not fixed here: if the platform refuses to remove an
open file (possible on Windows when logout lands while the archive
load worker still holds the file), the removal fails silently and
a later start would reload the file. On Linux (the owner's
platform, and the gate platform) removing an open file succeeds,
so the teardown always lands there.
