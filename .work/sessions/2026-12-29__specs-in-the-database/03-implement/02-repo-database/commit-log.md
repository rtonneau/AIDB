# Ticket 02: repo-database

**Status:** ✅ Done

## Local Test Result

Baseline before the change: `cargo test` passed (159 tests).

The Verification Step command of the ticket, run in full: exit 0. 170 tests pass (12 unit, 30 cli, 29 gps, 63 shared, 19 specs, 17 store), no clippy warning, no formatting difference, no "no marker" line. Output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-02-verification.txt`.

Each of these changes to the code, made for a moment and taken back, makes at least one of the new tests fail (seen on the terminal, no output kept): no `follows` link (3 tests), no check of the old name in `take_renamed` (1, which was split into one for each route since), no guard against a version that replaces itself in `shared::add` (1), one write of the event file per event in place of one per send (4).

Live, in a scratch repository with a scratch `AIDB_PATH`, with the debug build and the installed aidb 0.4.0 (script `live02.sh`, output `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-02-live.txt`):

- A repo database made by 0.4.0 opens with this build, keeps format 1 and a clean `git status`. 0.4.0 reads a decision that this build recorded there.
- The living specs of this repository (13 capabilities, 40 requirements) are stored in 0.7 s and `format` goes from 1 to 2. The second send stores nothing.
- After that 0.4.0 refuses the database with "has version 2, which needs a newer aidb" and changes no file.

After correction pass 1, the Verification Step command run in full again: exit 0. 172 tests pass (12 unit, 30 cli, 29 gps, 64 shared, 20 specs, 17 store), no clippy warning, no formatting difference, no "no marker" line. Output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-02-verification-correction-1.txt`.

The two new tests fail on the code as it was reviewed, and also when only `is_new &&` is removed and a later version still stops the purge check. Both runs, and a live check with a scratch `AIDB_PATH`, are in `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-02-correction-1-checks.txt`.

## Review Notes

Parent, before implementation: base `58d362dc` (full id below) on `feat/specs-in-the-database`. Pre-existing changes are gps's own session files only. Mode: delegate, requested model opus (hint heavy), effort xhigh.

Base: `58d362dd0380e55bd401dc88469e90f9edf0c98c`

Carried from ticket 1 (its review round 2 and its implementer's notes), to do in this ticket with the rest:

1. `src/specs.rs`, `take_renamed`: skip a rename when a version in force under its `from` name equals the version sent under that name, so that a rename named again in a later input is not applied twice. Two tests, each expecting only `B` added, `A` unchanged and still in force, and no new version of `A`. Route 1: store `A: "One"`; send S = `renamed: [A -> B]`, `A: "New"`, `B: "One"`; send only `A: "New"`; send S again. Route 2: store `A: "One"`; send S; purge the version of `B`; send S with a changed text for `B`. Keep the `is_purged` check, and put the doc comment of `take_renamed` right (a withdrawn new name is not covered by what it says).
2. Only an event with a derived id may correct a requirement or capability (`check_target`), and `Repo::append` passes no derived id to `insert_event`: withdrawals and replacements need it to work in a repo database.
3. `shared::history` copies corrections but not requirements, so `aidb init --repo` fails with "it names an event that is not copied" when the per-user database holds a withdrawn requirement, and leaves an empty repo database behind.
4. The views `requirements` and `specs` show row numbers in a repo database, also in a local file upgraded from version 3.

Implementer, against the Acceptance Criteria (tests in `tests/shared.rs` unless named):

- Event files, one file until it is committed, format raised with the first requirement: `requirements_are_kept_in_event_files_by_the_rules_for_other_events`. Format 3 refused, 1 and 2 read: `event_files_of_a_newer_version_are_refused_and_left_alone`, changed from 2 to 3.
- One write per send, and nothing left of a send that fails: `a_send_that_fails_leaves_the_event_files_and_the_format_as_they_were`.
- `init --repo`: `opting_in_copies_the_versions_of_requirements_with_their_links`. It also prints how many versions it copied.
- Fresh clone: `a_clone_shows_the_same_requirements_in_force_replaced_and_withdrawn`.
- Views in a new repo database: the first test above; in an upgraded one: `a_database_of_version_0_4_is_upgraded_and_shows_the_same_entries` in `tests/specs.rs`.
- Merges: `a_version_that_two_branches_stored_is_there_once_after_a_merge` and `the_next_send_after_a_merge_leaves_one_version_the_same_in_every_clone`. The second one sends in two clones and then merges those too.
- Compact and purge: `versions_of_requirements_can_be_compacted_and_purged`.
- Nothing local: `the_lines_of_requirements_name_no_folder_and_a_text_that_does_is_reported`.
- The tests of `commits stay local`, `repo without opting in` and `unreadable line` are unchanged and pass.

Carried from ticket 1: item 1 is done, with a test for each route (`a_rename_is_not_made_twice_when_...` in `tests/specs.rs`), and the doc comment of `take_renamed` is put right. Items 2, 3 and 4 are done and covered by the tests above.

Choices to look at in review:

- **New field `follows` in `specs::Version`**, which changes what ticket 1 stores. A version that comes back after a withdrawal replaces none, so nothing in the event files said that it came after the withdrawn one. With clocks that differ, or in the same second, it was replayed before it; the next version then got an id that was taken and never came in force. The field names the version it comes after, and `replaces` or `follows` is set, not both. It is in the event now because committed lines can't get it later. `is_purged` became shorter with it.
- **New file `src/local_specs.sql`**, not in Files to Touch: `src/local.sql` also makes the tables, so it can't run in an upgrade. It makes the view `requirements` again. The view `specs` shows no ids, so the one of `src/specs.sql` serves both kinds of database.
- `Repo::append` is split into `insert` (local file) and `publish` (event file, any number of events), so other events go the same way as before, with one write each.
- `shared::add` leaves out a "replaced by" between two copies of one version. Two projects that became one can each have stored it; in the event files it is one event, which would replace itself.

Known limits, not changed:

- `format` is raised before the lines are written, as the ticket asks. When writing the event file then fails, `format` stays 2 without a requirement; the next send that works puts that right.
- When two projects became one and only one of them had withdrawn a version that both stored, `init --repo` copies it as withdrawn. The next send stores it in force again.

Parent, after the implementer: the Verification Step run again by the parent passes (170 tests, clippy and fmt clean, every marker found). `src/local_specs.sql` and `src/store.rs` are outside the Files to Touch and needed: the views of an upgraded local file, and the derived id of corrections in a repo database.

Review round 1 (independent reviewer, opus, effort xhigh, base `58d362dd0380e55bd401dc88469e90f9edf0c98c`, the whole working tree diff with the untracked file; it ran nothing that writes):

- P1 by the rule for a violated scenario, `src/specs.rs:343`: purged text is written back to an event file when another version of the same requirement is in force after a merge. Steps: store `Add: "One"` and commit; branch left sends "Left", branch right sends "Right"; merge, so both are in force; `aidb purge <id of "Left"> --yes`; send "Left" again. The purge check runs only when the requirement has no version in force (`is_new && is_purged`), so "Left" is stored as a new version that replaces "Right", under a new id that `Log::redact` does not catch. Two projects that became one in a per-user database take the same path. Removing `is_new &&` alone is not enough: `is_purged` stops at any later version of the requirement in replay order, so the result would depend on which branch recorded last. Criterion 9 and `gps-activity/purged version`. **Accepted.**
- The four items carried from ticket 1: done, confirmed by the reviewer. Criteria 1 to 8 and 10 to 12: met.
- Recorded, not findings: when writing the event file fails after the format was raised, `format` stays at 2 with no requirement stored until the next send that succeeds; when two projects became one and only one had withdrawn a version that both stored, `init --repo` copies it as withdrawn until the next send.
- Gap, accepted: no output was kept of the implementer's checks that the new tests fail without the code.

Correction pass 1 of 1 (started after this note), remaining work for the implementer:

1. A purged version does not come back with the same text also when another version of the same requirement is still in force, whichever branch recorded last. The versions that remain in force are ended without the purged text being stored. Add a test with the steps above that expects no purged text in the event files and nothing stored by a second send; cover the per-user database too if the same code serves it.
2. Run the Verification Step again and add its result under Local Test Result.

Implementer, correction pass 1 of 1:

- P1 fixed in `src/specs.rs`. `is_purged` looks at every purged version, whatever was stored after it, and `record_specs` asks it also when other versions are in force. Those are then withdrawn with the reason "Removed from the spec", and the answer counts them as removed. The second send stores nothing.
- Tests, each with the purged version once as the first and once as the last of the two: `a_purged_version_does_not_come_back_while_another_branch_has_one_in_force` in `tests/shared.rs` (the reviewer's steps, then a changed text and a fresh clone), and `a_purged_version_does_not_come_back_while_another_one_is_in_force` in `tests/specs.rs` for the per-user database, which the same code serves. The setup of `two_projects_that_became_one_are_left_with_one_version` moved into a helper for it; what that test checks is unchanged.
- **This changes a behaviour that the log of ticket 1 recorded as left as it is**: a purged text that is sent again after another text was stored in between was stored as a new version, also on one branch. It is not stored any more (seen live: A stored and purged, B stored, A sent: B is withdrawn and A stays away). The two can't be told apart by order after a merge, and after B is withdrawn the second send would otherwise store A. The note for ticket 5 in that log is therefore half out of date: only a purged text that is sent under another requirement name is stored again.
- A consequence to document: while the spec file still has the purged text, that requirement has no version in force.

Parent, after correction pass 1: the Verification Step run again by the parent passes (172 tests, clippy and fmt clean, every marker found).

Review round 2 (fresh independent reviewer, opus, effort xhigh, same base, the whole working tree diff):

- Round 1 P1 (purged text written back after a merge): fixed, confirmed. The check no longer depends on which branch recorded last, the link survives a purge in both kinds of database, and both new tests are shown failing on the reviewed code and on the half fix.
- New, P3, `src/shared.rs:415-428` (`add`): after two projects became one, `init --repo` keeps the first of two rows that hold the same version and drops the later one with what it says. Case 1: when the later row was purged and the earlier one was not, the earlier row is copied with its text and is in force in the event file. Case 2: versions stored by the two projects in different orders can leave none in force until the next send.
  **Disposition: not fixed in this ticket, recorded as a known limit.** Evidence: both cases need a project whose identity changed between sends (a remote removed and added again) and then `init --repo`; in case 1 the text that is copied is in a row of the per-user database that was never purged, so no purged text comes back, and the README sentence "copied as purged" holds for each row; case 2 is put right by the next send, like the limit already recorded. The correction pass of this ticket is used. Ticket 5 documents: purge each stored copy of a version before `init --repo` when a project changed its identity.
- Observation of the reviewer, no finding: two clones that each settle the same merge differently leave no version in force after they are merged, and the next send stores one.
- This pass reverses a note of ticket 1: a purged text no longer comes back after another text was stored in between. Only a purged text sent under another requirement name is stored again. While the spec file still holds a purged text, that requirement has no version in force.

Acceptance (parent): the twelve criteria and the four carried items are met by the reviewers' reading and by tests that the parent saw passing; the one open P3 is a recorded limit with its reason. Requested model opus with effort xhigh for the implementer, the correction and both reviews; the actual model is not reported by the host.

## Blockers / Challenges

No blocker. For ticket 5 (docs): `init --repo` has a new line of output, "Versions of requirements and capabilities: N", and `gps record-specs` says when a stored text mentions a local folder. Also for ticket 5: what the correction pass changed about purged texts, in the Review Notes.

## Commits

- f7d9b5e feat: keep requirement versions in the event files of a repo database, format 2 (ticket 02)

## Time Spent

45m (ticket-start.js to ticket-complete.js)
