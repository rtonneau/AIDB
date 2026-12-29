# Ticket 06: gps-record

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test gps` exited 0 (full output: `.scratch/tests/2026-12-29__gps-spec-events/evidence/06-verify.log`).

```
unittests src/lib.rs   ok. 9 passed
tests/cli.rs           ok. 30 passed
tests/gps.rs           ok. 13 passed
tests/shared.rs        ok. 43 passed
tests/store.rs         ok. 17 passed
tests/gps.rs (again)   ok. 13 passed
EXIT 0
```

Also checked with a binary built from `main` (0.3.0), in `evidence/06-upgrade-from-0.3.0.log`: after the upgrade, recall and overview show the same entries (the only differences are ticket 01's `schemaVersion` 2 and string ids, and the new `gpsSessions`), `aidb.db.v2.bak` is made, 0.3.0 refuses the upgraded file, and `purge` deletes the copy and says so.

Correction pass, the same command, exit 0 (`evidence/06-verify-fixes.log`):

```
unittests src/lib.rs   ok. 9 passed
tests/cli.rs           ok. 30 passed
tests/gps.rs           ok. 18 passed
tests/shared.rs        ok. 43 passed
tests/store.rs         ok. 17 passed
tests/gps.rs (again)   ok. 18 passed
EXIT 0
```

## Review Notes

Acceptance Criteria, with the tests in `tests/gps.rs`:

- record a step: `a_step_is_found_by_session_ticket_capability_and_requirement` (both databases).
- sent twice: `a_step_that_is_sent_again_is_stored_once`. The id is hashed from session, event, the full-precision time and `detail.ticket`; `spec_amended` steps within one second stay apart.
- stored on two branches: `a_step_stored_on_two_branches_is_kept_once_and_the_same_in_every_clone` (real `git merge`, both directions).
- invalid input: `input_that_is_not_as_documented_stores_nothing_and_names_the_field`.
- design recorded, small work: `an_approved_design_is_one_decision_that_a_new_design_amends`, `small_work_makes_no_decision`.
- session in progress: `the_overview_names_unfinished_sessions_and_leaves_ticket_steps_out`.
- secrets: `secrets_in_any_field_are_hidden` (values and object keys; errors do not repeat them).
- per-user database: the two `..._version_0_3_...` tests, and the manual run above.
- docs: `docs/gps.md`, `docs/json.md`.

Choices the ticket did not settle (also the input contract for ticket 07 and gps):

- Required: `schemaVersion`, `session`, `event`, `at`, `phase`. `spec` names are lists of strings, `renamed` is a list of `{from, to}`. Unknown fields are refused.
- A design becomes a decision only when `size` starts with `Standard` or `High`.
- A session is finished when any of its steps is `session_finished` or has phase `finished`, because gps records steps such as `spec_merged` with an earlier phase after the end.
- A step carries only a hash of its design, so purging the decision leaves no copy of the text in the step. Purging a step keeps its event name, phase, time, session and design hash.
- The same design on a later step does not amend the decision again, so a correction made by hand stays. The design is written before the step, so a failure in between is repaired by sending the step again.
- `shortcut:` a design that returns to the text of an earlier amendment does not amend again (`src/gps.rs`).
- The per-user schema is version 3 (`event.derived_id`, `src/derived.sql`). The copy is named `aidb.db.v<old>.bak`.
- When the text overview would pass 4,000 characters, the oldest "Latest" lines are dropped first.
- `ticket 07` can build on `gps::parse` and `Store::record_step`.

Changed outside "Files to Touch", as needed: `src/derived.sql` (new), `src/lib.rs`, `src/report.rs` (shared warning text), `src/init.rs` (`init --repo` counts copied gps steps on their own line, not as summaries), `tests/store.rs` (its fake version 1 database now drops the new column). The message for correcting an entry that is neither a decision nor a note was reworded, because "is a activity" read wrong.

### Correction pass (replaces the `size` and design-amendment choices above)

1. An older step no longer replaces a newer design: a step amends only when its time is later than that of every step with a design (and of the decision and gps amendments, for a design brought late). `an_older_step_that_arrives_late_leaves_the_decision_as_it_is`.
2. A step recorded with a design never changes the decision; only one first recorded without can bring it (in `docs/gps.md`). `a_step_that_had_a_design_never_changes_the_decision`.
3. The incoming design is compared with what gps last gave the decision (its first text or latest gps amendment), so a design dropped by a merge comes back and a hand correction survives a repeat. The two-branch test now drops a design and checks both.
4. `detail` keys at every depth are in the local-folder check and the second secret pass. `the_names_of_detail_fields_are_checked_at_every_depth` (record and `init --repo`).
5. The step's payload keeps `at` with nanoseconds, and the sessions are ordered by it. `steps_of_one_second_keep_their_order`.
6. `size` is exactly `Small`, `Standard` or `High-risk`, optionally followed by a space, `. , ; : (` or a dash and a remark, because a real resume reads `Standard. Grill decisions: ...`. `a_size_is_one_of_three_words_with_an_optional_remark`.

Limit that stays (the `shortcut:` above): the amendment id is session and new text, so a design that returns to the text of an earlier amendment is not applied, also after a merge of two amendments.

## Blockers / Challenges

None.

**Blocked (2026-12-29T11:55:35.076Z):** Re-review after the one correction pass still finds 1 P2 and 1 P3 in how a changed design amends the decision; needs a user decision

## Commits

- 5ae012d feat: record gps steps and designs with aidb gps record (ticket 06)

## Time Spent

59m (ticket-start.js to ticket-complete.js)

## Parent review record (correction pass 1 of 1)

Independent review (opus) against base af97e09: 1 P1, 4 P2, 1 P3, all accepted: a late older step replaces the current design; a known step sent with another design changes the decision; after a merge of two designs the dropped one can never come back; folder names in `detail` keys give no warning; steps within one second lose their order; an unknown `size` is accepted.

Re-review after the correction pass (opus, fresh): four of six findings fixed. Remaining: 1 P2, a design dropped by merging two amendments never comes back (the amendment id from session and text is already taken); 1 P3, a design brought late for a step stored without one loses the fraction of its time, so a repeat or an older step can replace it. The correction pass is used up.

User decision: accept the remaining P2 and P3 as limits. docs/gps.md states both, and no longer says that every design dropped by a merge comes back.
