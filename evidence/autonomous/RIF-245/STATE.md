# RIF-245 STATE (checkpoint, anti-stop protocol rule (h))

Updated: 7 Dec 2026, after the fmt fix push, while the box gate is running.
Branch: `t3z4/RIF-245-session-isolation`, base nightly `cc84d65`.
Head: `c04e049bcd02e5ac234c2f55f668732bb4e98c54` (verified via `git ls-remote origin`).
Local clone: `~/workspace/whatnext-rif245`.
Box: `folk-upstash-rif245` (id `pumped-oriole-70178`, rust, large), checkout `$HOME/whatNext-rif245`, target `$HOME/whatNext-rif245/target`.
Remote branch: `t3z4/RIF-245-session-isolation` (pushed, head verified).

## Commits (all by t3z4 <334409533+t3z4@users.noreply.github.com>)

- `52757a5` test(session): prove a fresh session starts empty after logout (regression test + AUDIT.md)
- `4810584` fix(session): remove the ended session archive at logout (fix + doc updates)
- `d9b749c` docs(rif-245): record the red-run leak repro as evidence
- `c04e049` style(session): apply rustfmt to the isolation fix and test (3 fmt diffs in touched files)

## Phases

- Audit: DONE. Verdict REAL DEFECT. Root cause: one unscoped `archive.db` survives logout while the backend wipes `accounts/default/`; the next `start_live` reloads it. Evidence: `evidence/autonomous/RIF-245/AUDIT.md`.
- Fix: DONE (code + commit + push). `end_live_session` removes the archive (+ `-wal`/`-shm`) via `teardown::clear_ended_session_store`, clears in-memory `blocked_chats` and `archive_reopen`, real sessions only (fake exempt). Doc comments updated in `lifecycle.rs` and backend `remove_account_dir_after_logout`.
- Tests (repro): DONE, RED captured. Single test on the box at 52757a5 failed at `session_isolation_tests.rs:150` with "the archive file is gone at logout" (0 passed, 1 failed). Evidence: `evidence/autonomous/RIF-245/red-run.log`.
- Capture: DONE (red-run.log). Green capture pending gate completion.
- Gate: IN PROGRESS on the box, detached script `/tmp/gate-run.sh`, marker `$HOME/box-gate-out/status` (check this FIRST before any re-run; `done` + `$HOME/box-gate-out/exit-code` mean finished). Steps so far: fmt exit 1 (pre-existing drift across many files + my 3 diffs, fixed in c04e049), check exit 0, clippy exit 101 (2 pre-existing errors in untouched crates/core: debug.rs:455 unused-mut, filter.rs:257 needless-lifetimes), test step (`scripts/test-app.sh`, chunked) still running at last check.
- Fences base control: DONE. Base nightly cc84d65 in `$HOME/whatNext-base` on the box: `check_modules.py` exit 1, 117 finding lines (pre-existing, including lifecycle.rs send_backend_outcome 583 > 581 and backend session/mod.rs FILE GREW 1371 > 1230). Compare branch fences against this, do not treat base findings as new.

## Evidence paths (repo-relative)

- `evidence/autonomous/RIF-245/AUDIT.md`
- `evidence/autonomous/RIF-245/red-run.log`
- `evidence/autonomous/RIF-245/STATE.md` (this file)

## Next step (verbatim)

Wait for the box gate test step to finish by checking the marker file `$HOME/box-gate-out/status` (expect `done`) and `$HOME/box-gate-out/summary.txt`; then classify every failure against the FIXES-LEDGER baseline (2 named venue failures + theme_choice flake, all pre-existing); if the only failures are that set, re-run `cargo fmt --all -- --check` and the single regression test on the final head c04e049 on the same box, fetch gate.log + summary + inventory into evidence/autonomous/RIF-245/, update this STATE.md, then report INCOMPLETE (READY, awaiting merge) with branch + head + gate numbers + regression test result + evidence paths. Do NOT merge (the coordinator serializes merges; the merger handles ledger row + parking). If a new real failure appears, fix it or report the issue back to Backlog with the reason on it.
