# Ticket 03: git-changes-and-purge

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test shared` passed: 9 unit, 30 cli, 25 shared, 17 store tests, no compiler or clippy warnings (.scratch/tests/2026-12-29__gps-spec-events/evidence/03-verify.log). The whole shared suite and the store concurrency test then passed 5 more times in a row (03-repeat.log). Run on Windows only.

After the correction pass the same command passed again: 9 unit, 30 cli, 30 shared, 17 store tests, no compiler or clippy warnings (evidence/03-verify-correction.log). The whole shared suite then passed 5 more times, and the store and shared concurrency tests 6 more times each (03-repeat-correction.log). Run on Windows only.

## Review Notes

Each criterion has a test in tests/shared.rs:

- Git changes: `events_that_git_brings_appear_and_those_of_another_branch_disappear` (real pull, checkout and merge; more, fewer, and other events with the same count).
- By content: the local file keeps a hash of all committed rows, the purged flag included. `a_purge_pulled_from_git_removes_the_text_here_too` purges with the same ids.
- Purge and late corrections: `a_purge_removes_the_text_from_both_files`, `a_correction_of_a_purged_event_that_arrives_later_is_redacted`. The second one has a decision titled `[purged]` that is not purged, and it is left alone.
- No byte left: these tests search every file in `.work/aidb/`, journals included.
- Commits: `a_commit_or_a_session_in_a_repo_database_can_not_be_purged`.

Choices the ticket left open:

- A correction of a purged event that git brings is redacted in the committed file on the next use, also by a command that only reads, so the file then shows as changed in git.
- Recording text about a purged event is refused, because it would be redacted at once. Withdraw, resolve and replace still work with an empty reason.
- When git replaces the committed file between opening it and writing to it, nothing is recorded and the error says to try again.
- When another program is reading local.db while a pulled purge is taken over, the command works, warns on standard error, and the next use removes the rest.
- The purged flag in the checked-out file decides. A branch or an older commit that still holds the text shows it again until the purge is merged there. Ticket 5 handles the same event on both sides of a merge.
- Only the texts of the event and its corrections go, as in the per-user database. A decision that replaces the purged one keeps its text.
- The table `git_history` in local.db became `progress`. Nothing released has it.

Correction pass after the independent review:

- 1 and 2 (P2): aidb no longer lets SQLite open the committed file. It reads the file into memory, changes and compacts it there, writes the result to `.work/aidb/local.db-<process>.new` and renames that over the file. This covers creating, recording, redacting and purging. A stop leaves the old file or the finished new one, never redacted text that is still to be cleaned, and aidb makes no journal. A `.new` file that was left behind is removed on the next use, because it can hold text that is purged by then.
- 2: a journal or WAL file that another program left next to the committed file is never applied. Every command refuses with how to recover, and the file stays as it is.
- The rename is refused when the file is not the one that was read. A git change in the instant between that check and the rename would be overwritten (marked `shortcut:` in src/shared.rs).
- On Windows a program that has the committed file open blocks the rename. aidb tries for 10 seconds and then fails with nothing recorded.
- 3 (P3): an event keeps its row number in local.db when git changes the file; the order of replay is in its own column, `turn`. The id and the related decisions are read in the transaction that records the event. An event that git took away gives an error before anything is recorded.
- Tests: `a_purge_that_stops_halfway_changes_nothing_or_is_finished_on_the_next_use`, `a_leftover_journal_is_not_applied_to_a_file_that_git_put_there`, `a_committed_file_that_another_program_put_in_wal_mode_still_works`, `a_program_that_has_the_committed_file_open_for_a_moment_is_waited_for`, `a_command_goes_on_when_another_session_reads_what_git_brought`.
- `Cargo.toml` turns on the `serialize` feature of rusqlite, which adds no dependency.
- For ticket 4: `.gitignore` must cover `.work/aidb/local.db*`, so that the `.new` file is ignored too.

## Blockers / Challenges

None.

Known limit: aidb stopped in the middle of writing the committed file leaves `aidb.db-journal`. If git replaces aidb.db before the next use, SQLite could apply that journal to the wrong file. Not handled.

Handled since the correction pass, see above.

## Commits

- ef27bea feat: pick up git changes and purge a repo database (ticket 03)

## Time Spent

29m (ticket-start.js to ticket-complete.js)

## Parent review record (correction pass 1 of 1)

Independent review (opus) against base c5c0bb73: 2 P2, 1 P3, all accepted: purged text survives a stop between redaction and VACUUM; a leftover aidb.db-journal can be applied to a file git swapped in; row numbers go stale between transactions, so a saved record can be reported as failed.

Re-review (opus, fresh): the three findings are fixed; 0 P0-P2, 1 P3 (an empty aidb.db was reported as "out of memory"), fixed by the parent with a test. Verification after the fix: fmt, clippy clean; 9 unit, 30 cli, 30 shared, 17 store pass.

Carried to ticket 04: .gitignore must cover `.work/aidb/local.db*` (a killed writer can leave a `local.db-<pid>.new` copy), not only local.db and its journals.
Accepted limits: a git change between the last compare and the rename is overwritten (marked `shortcut:`); Unix and power loss untested.
