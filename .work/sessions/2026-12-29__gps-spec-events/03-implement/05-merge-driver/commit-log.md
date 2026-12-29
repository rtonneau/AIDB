# Ticket 05: merge-driver

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test shared` passed: 9 unit, 30 cli, 43 shared, 17 store tests, no compiler or clippy warnings (.scratch/tests/2026-12-29__gps-spec-events/evidence/05-verify.log; the "LF will be replaced" lines there come from git in the cli tests). The shared suite then passed 4 more times in a row (05-repeat.log). Run on Windows only, with git 2.39.

## Review Notes

Each criterion has a test in tests/shared.rs:

- `command-line/merge from git`: `a_merge_writes_the_union_over_the_second_file_and_leaves_no_other` (run in a folder that is no project, no other file is left, empty base, both directions give the same bytes).
- `shared-database/both sides recorded`: `git_merges_and_rebases_branches_that_each_recorded` and `git_merges_branches_that_each_opted_in`, both with a real `git merge` in both directions and a real `git rebase`.
- `shared-database/purged on one side`, `purged and corrected elsewhere`: `a_purge_on_one_branch_wins_over_the_text_on_the_other` (real git, both directions, bytes checked before any other aidb command).
- Same id, different content: `of_two_versions_of_an_event_the_purged_one_or_else_the_first_one_stays`.
- `shared-database/unreadable side`: `a_merge_with_a_file_that_can_not_be_read_fails_and_changes_nothing` (text, half a file, a damaged page, a newer version, an empty side, each as base, ours and theirs where it applies; also through git, which reports a conflict).
- `.gitattributes`, `shared-database/clone without setup`, undo: `opting_in_tells_git_how_to_treat_the_committed_file` and `the_merge_driver_is_set_on_any_use_and_removed_by_undo`.
- README.md: section "Merge branches". `a_merge_made_without_the_driver_can_be_done_again` runs its steps for a merge, before and after the commit. The steps after a rebase and on GitHub are not tested.

Choices the ticket left open:

- An event in both files gets the lower of its two sequence numbers, and equal numbers are replayed by id. An event then always comes after those that it names. Events of two branches are interleaved by number, not by time, so of two amendments of one entry the one with the higher number counts.
- The base adds no events, because events are never deleted. It is only checked, unless it is empty.
- Every page of the three files is checked first (`PRAGMA quick_check`), because a damaged file can otherwise read as one with fewer events.
- The result is built in a new database, so no page of an old file is in it. `Committed::save` puts it in place through a temporary file next to `ours`, which is removed on an error; only a killed process can leave it.
- A driver that is already set, also in the user's global configuration, is kept. When it can't be set, the command goes on with a warning. Outside git nothing is set.
- `init --undo` leaves the `.gitattributes` line, as it does the `.gitignore` lines, because the project keeps its repo database. The next use of aidb sets the driver again.
- `src/project.rs` was not on the ticket's list: its `git` function is now visible in the crate.

## Blockers / Challenges

None.

## Commits

- f150df9 feat: merge a repo database with a git merge driver (ticket 05)

## Time Spent

16m (ticket-start.js to ticket-complete.js)

## Parent review record

Independent review (opus) against base 41f373c: 1 P2, 2 P3, all accepted and fixed by the parent: README's recovery after a rebase or an unfinished merge could drop a side; a `*.db` Git LFS rule broke the driver (the attributes line now has `-filter`); `init --undo` removed a driver setting that aidb had not written. Verification after the fix: fmt, clippy clean; 9 unit, 30 cli, 43 shared, 17 store pass. Windows, git 2.39 only.

Open for the user: after a merge, events are ordered by sequence then id (ticket 02 plan), so an older amendment or session summary from a longer branch can count over a newer one from a shorter branch, against "last summary counts" in the decisions-and-notes spec.
Accepted limit: a driver killed during its write can leave a `local.db-<pid>.new` in the top folder, which .gitignore does not cover.
