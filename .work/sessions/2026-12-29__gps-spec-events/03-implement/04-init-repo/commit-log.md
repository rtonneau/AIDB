# Ticket 04: init-repo

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test shared` passed: 9 unit, 30 cli, 34 shared, 17 store tests, no compiler or clippy warnings (.scratch/tests/2026-12-29__gps-spec-events/evidence/04-verify.log; the "LF will be replaced" lines there come from git in the cli tests). The shared suite then passed 5 more times in a row (04-repeat.log). Run on Windows only.

## Review Notes

Each criterion has a test in tests/shared.rs:

- `shared-database/opt in`: `opting_in_copies_the_authored_events_in_order_with_their_links` (order, links, per-user file byte for byte unchanged, counts, local path report, review message, a second run adds nothing).
- Derived ids: `opting_in_again_or_on_another_branch_gives_each_event_the_same_id` (two branches, also after the original was purged in the per-user database).
- `.gitignore` and refusals: the first test above and `opting_in_is_refused_before_anything_is_written` (outside git, ignored file, bad .mcp.json, unreadable per-user database, unreadable committed file).
- Plain `init` and `--undo`: `plain_init_keeps_the_repo_database_and_undo_leaves_it_in_place`.
- README.md: section "Keep the memory in the repository". docs/json.md already writes every id as a string, so it is unchanged.

Choices the ticket left open:

- A copied id is a hash (FNV-1a, stable across Rust versions) of the original's row number, times, session and commit. A purge changes none of these.
- "This project" is the events under the project key and under the folder path, with project links applied. History recorded before the project got its remote is included without writing the link to the per-user database, which is opened read-only.
- A session end with a summary is copied as a session summary, as recording writes it. Session starts, ends without a summary and commits are not copied.
- Secrets are hidden again while copying. Paths outside the project are left out, as when recording. A session id that names a folder of this machine is replaced by a stand-in, so that it is not published and does not block the opt-in.
- A correction of an event that is purged in the repo database is redacted before it is saved.
- `.gitignore` gets `.work/aidb/local.db*` and `.work/aidb/aidb.db-journal`. `init --undo` leaves those lines, so that local.db stays untracked.

For ticket 5 or the parent, not changed here: the per-user database has no purged flag, so the copy of an original that was purged there has `[purged]` texts but `purged = 0`. If one branch opted in before that purge and another after it, the merge rule "a purged one wins" does not apply to the two copies; the rule "recorded first, then by content" decides, and can keep the text. The first branch had already committed that text.

## Blockers / Challenges

None.

## Commits

- f7baf3b feat: opt a project into a repo database with init --repo (ticket 04)

## Time Spent

11m (ticket-start.js to ticket-complete.js)

## Parent review record

Independent review (opus) against base 187f77f: 1 P2, accepted and fixed by the parent: a copy of an entry purged in the per-user database had purged = 0, so a later merge could bring its text back. The copy is now marked purged, with a test, and README says corrections of it are copied without text. Verification after the fix: fmt, clippy clean; 9 unit, 30 cli, 34 shared, 17 store pass. Windows only.

Accepted limit: a branch that opted in before the per-user purge keeps the text there until it is purged in the repo database (the two purges are separate steps, as README says).
