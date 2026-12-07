# RIF-245 STATE (checkpoint, anti-stop protocol rule (h))

Updated: 7 Dec 2026, after the gate finished and the final head was verified.
Branch: `t3z4/RIF-245-session-isolation`, base nightly `cc84d65`.
Head: `bf78a8366c43fde8df5c9c7c1f419cdde6d8d153` (verified via `git ls-remote origin` with the SSH command).
Local clone: `~/workspace/whatnext-rif245`.
Box: `folk-upstash-rif245` (id `pumped-oriole-70178`, rust, large), checkout `$HOME/whatNext-rif245`, target `$HOME/whatNext-rif245/target`.
Remote branch: `t3z4/RIF-245-session-isolation` (pushed, head verified).

## Commits (all by t3z4 <334409533+t3z4@users.noreply.github.com>)

- `52757a5` test(session): prove a fresh session starts empty after logout (regression test + AUDIT.md)
- `4810584` fix(session): remove the ended session archive at logout (fix + doc updates)
- `d9b749c` docs(rif-245): record the red-run leak repro as evidence
- `c04e049` style(session): apply rustfmt to the isolation fix and test (3 fmt diffs in touched files)
- `bf78a83` docs(rif-245): checkpoint lane state per anti-stop protocol

## Phases

- Audit: DONE. Verdict REAL DEFECT. Root cause: one unscoped `archive.db` survives logout while the backend wipes `accounts/default/`; the next `start_live` reloads it. Evidence: `evidence/autonomous/RIF-245/AUDIT.md`.
- Fix: DONE (code + commit + push). `end_live_session` removes the archive (+ `-wal`/`-shm`) via `teardown::clear_ended_session_store`, clears in-memory `blocked_chats` and `archive_reopen`, real sessions only (fake exempt). Doc comments updated in `lifecycle.rs` and backend `remove_account_dir_after_logout`.
- Tests (repro): DONE, RED captured. Single test on the box at 52757a5 failed at `session_isolation_tests.rs:150` with "the archive file is gone at logout" (0 passed, 1 failed). Evidence: `evidence/autonomous/RIF-245/red-run.log`.
- Capture: DONE (red-run.log, green-run.log).
- Gate: DONE on the box, detached script `/tmp/gate-run.sh`, marker `$HOME/box-gate-out/status` = `done`, overall exit-code 1 (only from pre-existing fmt/clippy/fences failures, same as base). Steps: fmt exit 1, check exit 0, clippy exit 101, test exit 0, backend-default exit 0, backend-calls exit 0, backend-no-default exit 0, store-standalone exit 0, fences exit 1, fences-ratchet exit 1.
- Gate numbers (branch d9b749c, rustc 1.100.1): app inventory 1458 tests (1457 base + 1 new). App totals 1451 passed, 2 failed, 5 ignored. Non-app totals 847 passed, 0 failed, 6 ignored. Workspace totals 2298 passed, 2 failed, 11 ignored. The 2 failures are exactly the 2 named FIXES-LEDGER baseline failures (`found_channel_card_truncates_a_long_name_before_the_verified_badge`, `demo_sticker_files_as_a_sticker_bubble`); the theme_choice flake passed this run. Zero new failures.
- Fences: branch 116 findings, base 116 findings, normalized sets identical (FINDINGS-IDENTICAL). Ratchet: 116 findings, set identical, no RATCHET LOOSENED lines. Only numeric movement: lifecycle.rs `send_backend_outcome` 583 to 597 (same pre-existing finding, number moved with the added lines). Fences exit 1 on base too.
- Clippy: exit 101 from exactly the 2 pre-existing errors in untouched crates/core (debug.rs:455 unused-mut, filter.rs:257 needless-lifetimes), identical to the ledger baseline.
- Fmt: exit 1 from pre-existing drift across many files; my 3 diffs were fixed in c04e049 and verified zero in `live/session/*` on the final head (the mod.rs:486 diff is pre-existing, identical on base cc84d65).
- Final-head verification: DONE, marker `$HOME/final-verify.done` on the box, script `/tmp/final-verify.sh`. Head bf78a83. fmt-exit 1 (pre-existing drift only), single regression test exit 0: `live::session::session_isolation_tests::session_starts_empty_after_logout ... ok` (1 passed, 0 failed, 1457 filtered out, 0.36s).
- Fences base control: DONE. Base nightly cc84d65 in `$HOME/whatNext-base` on the box: `check_modules.py` exit 1, 117 finding lines (116 `  - ` findings + header), pre-existing.
- Conflict check (second, before finishing): DONE. RIF-245 In Progress (mine), RIF-243 Backlog, RIF-242 In Progress, RIF-132 In Progress. This lane's files (lifecycle.rs, teardown.rs, session_isolation_tests.rs, live/session mod.rs, backend whatsapp/session/mod.rs doc only, evidence/) touch none of RIF-243 (conversation/stream.rs, channels.rs), RIF-242 (tokens/shell/rail/chatlist/status/media/community/channel dock/connect.rs), or RIF-132 (settings/mod.rs, profile/media_hub.rs, empty_states.rs, state/settings.rs).

## Evidence paths (repo-relative)

- `evidence/autonomous/RIF-245/AUDIT.md`
- `evidence/autonomous/RIF-245/red-run.log`
- `evidence/autonomous/RIF-245/green-run.log`
- `evidence/autonomous/RIF-245/gate-summary.txt`
- `evidence/autonomous/RIF-245/gate-meta.txt`
- `evidence/autonomous/RIF-245/gate-inventory.txt` (0 bytes on the box: the gate script wrote no inventory file; the authoritative inventory line is in green-run.log, gate.log:5691: 1458 tests, sha256 77573755c0218115841bb7613f56e7a1daeb2a8f42e8798b01002825133111b9)
- `evidence/autonomous/RIF-245/gate-inventory.sha256` (empty-file sha, matches the 0-byte file)
- `evidence/autonomous/RIF-245/STATE.md` (this file)
- Full gate log stays on the box at `$HOME/box-gate-out/gate.log` (fetching it whole was interrupted by a runtime restart; the reconciled numbers are in green-run.log).

## Recovery note

A runtime restart killed the background evidence fetch (proc_bed631a790a1) after it had written gate-meta.txt, gate-summary.txt, gate-inventory.txt (0 bytes), gate-inventory.sha256. Verified from disk which files were complete and re-fetched only green-run.log (chunked, 40-line base64 pieces; the box client truncates JSON output above ~6000 chars, so never fetch a large base64 blob in one call). Remote head was re-verified with the explicit GIT_SSH_COMMAND after a plain ls-remote failed with host key verification post-restart.

## Next step (verbatim)

Report INCOMPLETE (READY, awaiting merge) to the parent agent with branch + head + gate numbers + regression test result + evidence paths + Linear state. Do NOT merge (the coordinator serializes merges; the merger handles ledger row + parking, RIF-245 is mixed so parking is Done via self-review after the critic passes). The finisher/merger needs only this STATE.md and the branch.
