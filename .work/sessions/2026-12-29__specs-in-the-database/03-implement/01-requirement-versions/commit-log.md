# Ticket 01: requirement-versions

**Status:** ✅ Done

## Local Test Result

Baseline before the change: `cargo test` passed.

The Verification Step command of the ticket, run in full: exit 0. 158 tests pass (12 unit, 30 cli, 29 gps, 53 shared, 17 specs, 17 store), no clippy warning, no formatting difference, no "no marker" line. Output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-01-verification.txt`.

Live, in scratch folders with a scratch `AIDB_PATH`:

- A per-user and a repo database made by the installed aidb 0.4.0 open with this build and `recall` prints the same. The per-user one is copied to `aidb.db.v3.bak`, the local file of the repo database is not copied. `record-specs` in the repo database fails with `"capability" events are not kept in event files`. Output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-01-live-0.4.0.txt`.
- The living specs of this repository (13 capabilities, 40 requirements) are stored by the first send, and the second one stores nothing. Output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-01-living-specs.txt`.

After correction pass 1, the Verification Step command run in full again: exit 0. 159 tests pass (12 unit, 30 cli, 29 gps, 53 shared, 18 specs, 17 store), no clippy warning, no formatting difference, no "no marker" line. Output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-01-verification-correction-1.txt`. The new test fails when the purge check in `take_renamed` is switched off ("1 added, 1 changed" in place of nothing stored).

## Review Notes

Parent, before implementation: base `53d62a533a06565d92733961a5ca182a067c2576` on `feat/specs-in-the-database`. Pre-existing changes are gps's own session files only (`.session-config.json`, `03-implement/`). Mode: delegate, requested model opus (hint heavy), effort high.

Implementer, against the Acceptance Criteria: each one has a test in `tests/specs.rs`, except the version numbers of a 0.3 database and its copy (`tests/gps.rs`), the upgrade from version 1 (`tests/store.rs`) and compact (`tests/shared.rs`, unchanged).

Choices that the ticket leaves open:

- `Event::Requirement` and `Event::Capability` hold the same struct, `specs::Version` (`capability`, `title`, `text`, `replaces`). `capability` is absent only after a purge, which is how `apply` knows that a purged version is not in force: its status is `withdrawn`.
- A purged version has no name left, so a sent text is recognised by its derived id, also when the version before it was purged too.
- A rename counts only while its new name has no version in force and is sent, so the same input can be sent again. Any other rename in the input is ignored, not refused.
- Two projects that become one (a remote is added later) can leave two versions in force; the next send keeps one and marks the other as replaced by it.
- Only an event with a derived id may correct a requirement or capability (`check_target`). `Repo::append` passes no derived id to `insert_event`, so ticket 2 must pass it for withdrawals to work in a repo database.
- An empty title, purpose or requirement text is accepted. Only names must be filled.

Parent, after the implementer: the Verification Step run again by the parent passes (158 tests, clippy and fmt clean, every marker found).

Review round 1 (independent reviewer, opus, base `53d62a533a06565d92733961a5ca182a067c2576`, the whole working tree diff with the untracked files; it ran nothing that writes):

- P2, `src/specs.rs:256-278` (`take_renamed`) and `:319-333`: a purged version comes back when the same input holds a rename whose old name is used again. Steps: store `A: "One"`; send `renamed: [A -> B]` with `A: "New"` and `B: "One"`; purge the version of `B`; send the identical input again. The rename is applied a second time, `is_purged` is not asked because `old` is filled, and "One" is stored again in force, with "New" stored again too. Criterion `gps-activity/purged version`. **Accepted.**
- P3 (scope), `src/specs.rs:102-111`: the start of the input parser repeats `src/gps.rs:489-498` (parse, hide, `hidden`, object, `schemaVersion`). **Accepted**: one `pub(crate)` helper in `src/gps.rs` that both parsers call.
- Not a finding, recorded: a purged text that is sent again after another text was stored in between is stored as a new version. This follows from the id rule of the ticket and is left as it is; ticket 5 documents it.
- Not a finding, recorded: `aidb init --repo` fails between tickets 1 and 2 when the per-user database holds a withdrawn requirement; ticket 2 has the criterion.

Correction pass 1 of 1 (started after this note), remaining work for the implementer:

1. Do not apply a rename whose version under the new name was purged: the identical input sent again after the purge stores nothing. Add a test with the four steps above that expects nothing stored.
2. Move the shared start of the two input parsers into one helper in `src/gps.rs`.
3. Run the Verification Step again and add its result under Local Test Result.

Implementer, correction pass 1 of 1:

- P2 fixed in `src/specs.rs` (`take_renamed`): a rename is ignored when the version sent under its new name was purged (`is_purged`). Test with the four steps: `a_purged_version_does_not_come_back_through_a_rename_whose_old_name_is_used_again` in `tests/specs.rs`.
- P3 fixed: `read_fields` in `src/gps.rs` does the shared start (parse, hide, object, `schemaVersion`) for both parsers; `hide` is private again.
- Known limit, seen live with a scratch database and not changed: after the same four steps, a send with a changed text for `B` and the rename still in the input applies the rename again. The new text of `B` replaces the version of `A` in force, and the text of `A` is stored once more. What is in force is right and no purged text comes back; only the history of `A` has one version too many. A purged version keeps no name, so nothing stored tells that it was the `B` of this rename.

Parent, after correction pass 1: the Verification Step run again by the parent passes (159 tests, clippy and fmt clean, every marker found).

Review round 2 (fresh independent reviewer, opus, same base, the whole working tree diff):

- Round 1 P2 and P3: fixed, confirmed by the reviewer.
- New, reported as P1 by the rule for a violated requirement, with narrow impact by the reviewer's own words, `src/specs.rs` `take_renamed`: a rename named again in a later input is applied again when its new name has no version in force and its old name is in use. Route 1: store `A: "One"`; send S = `renamed: [A -> B]`, `A: "New"`, `B: "One"`; send only `A: "New"`; send S again. Route 2: the four steps of round 1, then a changed text for `B` with the rename still named. In both, what is in force ends up right, and the history gets one extra version of `A`, whose earlier version points to `B`.
  **Disposition: not a ticket 1 defect, improvement carried to ticket 2.** Evidence: the code applies a named rename to the version in force under the old name whenever the new name has none, which is what such an input literally says, and the same input sent twice in a row stores nothing (tested). gps names a rename once, in the send of the session that made it, so it never sends these inputs. The correction pass of this ticket is used, so the reviewer's improvement (skip a rename when the version in force under `from` equals the version sent under `from`, with a test for each route, and the doc comment of `take_renamed` put right) is recorded in the log of ticket 2, which works in `src/specs.rs` and is reviewed.
- Recorded for ticket 5 (docs): a purged text is stored again when it is sent under another requirement name, or after another text was stored in between.
- Gap, accepted: no preserved output shows the new test failing without the purge check; the reviewer confirmed from the code that it would.

Acceptance (parent): every Acceptance Criterion has a test that passes, both reviews found no unmet criterion beyond the items above, and the verification was seen passing by the parent twice. Requested model opus with effort high for the implementer, the correction and both reviews; the actual model is not reported by the host.

## Blockers / Challenges

No blocker. Left for later tickets, not changed here:

- `aidb init --repo` in a project whose per-user database has a requirement that was withdrawn stops with "it names an event that is not copied" (seen live) and leaves an empty repo database behind, because `shared::history` copies corrections but not yet requirements. Ticket 2 copies them.
- In a repo database the views `requirements` and `specs` exist but would show row numbers. They are empty until ticket 2, which gives them the stable ids; its change must also reach local files that are upgraded from version 3.
- Requirements appear among the latest events of the overview until ticket 4.
- `docs/json.md`, `docs/gps.md` and the `aidb.db.v2.bak` that it names are for ticket 5.

## Commits

- 7b27238 feat: store the living specs as requirement versions with gps record-specs (ticket 01)

## Time Spent

25m (ticket-start.js to ticket-complete.js)
