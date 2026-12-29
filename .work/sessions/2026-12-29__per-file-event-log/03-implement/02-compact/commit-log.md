# Ticket 02: compact

**Status:** ✅ Done

## Local Test Result

`cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check` on Windows 11 with git 2.39 and `core.autocrlf=true`: exit code 0.

- `cargo test`: 141 passed, 0 failed (12 unit, 30 `cli`, 29 `gps`, 53 `shared`, 17 `store`). 6 of them are new.
- `cargo clippy`: no warning. `cargo fmt --check`: no difference.
- Full output: `.scratch/tests/2026-12-29__per-file-event-log/evidence/02-verification.txt` (git-ignored).

Not run: Linux.

## Review Notes

Base: `44e604f67678ecd24ee09b1782d50f30d08e751c`, branch `feat/per-file-event-log`. Pre-existing changes: only the gps session files under `.work/`.

Checked against the Acceptance Criteria by the implementer, each with a test in `tests/shared.rs`:

- `shared-database/compact`: `compact_writes_every_event_once_to_one_file_and_shows_the_same_history`. Several files, two that order events differently, one event in two files and a purged one. Same replay order, `overview` and `recall` before and after, also after `local.db` is deleted. Nothing is committed and the purged text is nowhere. The old files put back beside the new one (a stop halfway) count once.
- `shared-database/other branch`: `compact_works_on_the_default_branch_only`. Another branch, detached `HEAD`, `origin/HEAD` naming `trunk`, and `master` when there is no `origin/HEAD` and no `main`.
- `shared-database/uncommitted events`: `compact_is_refused_while_an_event_file_is_not_committed`. New, staged, changed, removed and git-ignored event files.
- `shared-database/merge after compaction`: `a_branch_that_only_recorded_merges_after_a_compaction`, merged in both directions.
- `command-line/compact from the command line` and the help text: `compact_needs_a_repo_database_and_its_help_says_how_it_works`.

Beyond the criteria, to report: `compact` also refuses, changing nothing, when one file would replay in another order than the files it replaces. This takes events that name each other in a circle, which only an edit by hand can make, and file orders between them. Test: `compact_is_refused_when_one_file_would_show_another_history`. The spec delta does not name this refusal.

With one file that is already in replay order, or none, it says "Nothing to compact" and leaves the files.

`README.md` still describes the merge driver and does not name `compact`: the docs are ticket 03.

Review round 1 (independent): P2 the printed commit instruction could commit the removals without the new file; P3 removal error gives no recovery; P3 a purge on a branch conflicts after a compaction (design; goes into the docs, ticket 03); P3 an ignored non-event file in events/ blocks compact (rejected: the criterion refuses while anything under events/ is uncommitted).

Correction pass 1, by the parent: compact stages the events folder (no commit), removal error says how to undo, tests commit with a plain `git commit`. Afterwards 141 tests, clippy and fmt pass.

Re-review: no P0-P2. Two P3 edge cases (an ignore rule added after opt-in would leave the new file unstaged; the undo advice would overwrite a file another program changed). Not blocking: both are outside the criteria; they are fixed in a follow-up commit after this ticket.

## Blockers / Challenges

None

## Commits

- 7a32844 feat: aidb compact combines the event files (ticket 02)

## Time Spent

13m (ticket-start.js to ticket-complete.js)
