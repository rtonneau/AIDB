# Ticket 01: event-files

**Status:** ✅ Done

## Local Test Result

`cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check` on Windows 11 with git 2.39 and `core.autocrlf=true`, after correction pass 1: exit code 0.

- `cargo test`: 135 passed, 0 failed (12 unit, 30 `cli`, 29 `gps`, 47 `shared`, 17 `store`). Before the correction pass: 134 passed. Before the ticket: 131 passed.
- `cargo clippy`: no warning. `cargo fmt --check`: no difference.
- Full output: `.scratch/tests/2026-12-29__per-file-event-log/evidence/verification.txt` (git-ignored). The run before the correction pass is in `verification-before-correction-1.txt` next to it.

Extra check, before the correction pass: 9 deliberate mistakes in a scratch copy of `src/shared.rs`, each run against the `shared` and `gps` tests (`evidence/mutations.txt`). The tests caught 8. The ninth, a purged copy that gets no priority when one version is chosen, changed nothing: every copy of a purged event is already redacted before that choice. That priority was removed.

Speed of a release build, before and after: overview 0.18 s and 0.18 s, three records 0.77 s and 0.85 s, `init --repo` with 60 gps events 1.2 s and 4.0 s. Those were measured before the correction pass. After it, with 5000 events in 1000 files: first overview 2.5 s, later ones 0.2 s, a record 0.4 s.

Not run: Linux.

## Review Notes

Base: `5bf4a422c490b2442c28d894a7c02b4173dcbe60`, branch `feat/per-file-event-log`. Pre-existing changes: only the gps session files under `.work/`.

Review round 1 (independent, base above): no P0/P1.
- P2 `src/shared.rs` `Log::replay`: events that two files order differently wait until every unrelated event is emitted, so an older correction can override a newer one. Accepted.
- P3 `tests/shared.rs` `replay_finishes_when_files_and_links_disagree_about_the_order`: does not assert the full order. Accepted.
- `docs/json.md:27` still says "committed file": handled in ticket 03.

Correction pass 1 (the only one), started: line order gives way only among the events that contradict each other (drop line edges inside a cycle, links stay first), at their own place in time. Test the reviewer's case (final title, order, and after `local.db` is deleted) and assert the full order in the existing test.

Results of correction pass 1 (implementer), only in `Log::replay` with its helper `find_circles` and in `tests/shared.rs`:

- P2 fixed. Events that wait for each other in a circle are found before the replay starts. Among them the line order is dropped and the links stay. Only events that name each other in a circle also lose those links, which aidb never writes. An event above or below one of them stays above or below them all.
- The reviewer's case is the test `events_that_two_files_order_differently_keep_their_place_among_the_others`: full order and final title "v3", also after `local.db` is deleted and with the names of the two files swapped. It fails on the code before the fix with the order from the finding.
- P3 fixed. The existing test now compares the full order. The fix changed it: G and F (T2) now come before A (T3).
- 20000 random sets of files in a scratch copy (`evidence/replay-random-check.txt`): the 15003 without a contradiction give the same order as before the fix. In the other 4997, every link and every line order outside a circle holds, no event comes later than it has to, and the names of the files change nothing.
- Speed with 5000 events in two files of opposite order, before and after the fix: first overview 0.98 s and 0.42 s, a record 1.64 s and 0.29 s.

Checked against the Acceptance Criteria by the implementer:

- Every delta scenario that a criterion names has a test with a `scenario:` comment in `tests/shared.rs` or `tests/gps.rs`. The switch, stash, merge, rebase and squash cases run real git with no `merge.*` setting. The `compact` scenarios of the spec delta belong to another ticket.
- `src/` no longer has `aidb merge`, the driver setup and removal or `shared.sql`. The only `aidb.db` left in its texts is the per-user file.

Worth a look in review:

- **Appending is stricter than the criterion.** Besides `HEAD`, aidb looks for the file in the commits of all branches since its first event. Without this, an event recorded between `git merge --squash` and its commit would grow a file that the other branch has. Each append costs two git calls (about 50 ms each), which is why an import is slower.
- **Replay when files contradict each other.** Since correction pass 1, aidb drops the line order among those events before it starts, and keeps the links. The ticket's note says to emit the smallest (`recorded_at`, id) when every head is blocked, which gives the order of the P2 finding.
- **Files outside the ticket's list.** `src/report.rs` and `src/gps.rs` had messages about "the committed file". `Cargo.toml` loses the `serialize` feature of rusqlite, which only the old format used.
- **Known limit** (`shortcut:` comment in `replace_file`): git can still change a file between the last check and the rename, and that change is then overwritten.

Re-review after correction pass 1 (independent, fresh context): no findings. Verification gaps: reviewer ran 12 of 47 `shared` tests and no clippy/fmt; Linux not run.

Parent acceptance: criteria met; the implementer's full Verification Step passed after the last source change (135 tests). The ticket's all-blocked replay note is superseded by the circle rule. Accepted limit, a consequence of "line order within a file is kept": when a shared event links two files, an older correction can still override a newer one without any circle. Implementer and reviewers: Claude Opus, effort xhigh.

## Blockers / Challenges

No blockers. Left for the parent, because it is outside this ticket:

- `docs/json.md` line 27 still says "published with the committed file of a repo database". `README.md`, `.work/changelog/2026-12-29__gps-spec-events.md` and the living specs still describe `aidb.db` and the driver.
- A checkout made by copying the whole folder, with an event file that is not committed, adds to a file of the same name as the original. Merging the two can then conflict.
- A `local.db` or `.work/aidb/aidb.db` made by an unreleased build of the old design is not converted.

## Commits

- 242452c feat!: store the repo database as event files that git merges (ticket 01)

## Time Spent

46m (ticket-start.js to ticket-complete.js)
