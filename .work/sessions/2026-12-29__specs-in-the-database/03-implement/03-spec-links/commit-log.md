# Ticket 03: spec-links

**Status:** ✅ Done

## Local Test Result

Ran the ticket's Verification Step as written (`cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && for s in ...; done`): exit 0. Full output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/03-verification.txt`.

- Tests: 12 + 30 (cli) + 33 (gps) + 65 (shared) + 20 (specs) + 17 (store) passed, 0 failed.
- clippy with `-D warnings`: no warning. `cargo fmt --check`: no difference.
- No "no marker" line.

## Review Notes

Parent, before implementation: base `1a7652ce7306ebc87ce98b944966a10a0fcb2791` on `feat/specs-in-the-database`. Pre-existing changes are gps's own session files only. Mode: delegate, requested model sonnet (hint medium), effort high.

- Link: `apply` (`src/store.rs`) sets the paths of an activity entry from the stored step (`Step::spec_files`, `src/gps.rs`), so `record`, `import`, the schema upgrade and `rebuild` all go through it. The step's event still has `paths` `[]` (tested in both kinds of database).
- Design decision: a new one gets the same paths in its own event; the step and the amendment keep the context without paths. Stored decisions are not touched (tested: a decision without paths stays without after an amendment and `rebuild`).
- Folder name: the rule of `record-specs` moved to `specs::is_folder_name`, used by both. This touches `src/specs.rs`, which is not in Files to Touch, to avoid a second copy of the rule.
- Tests with scenario markers: `tests/gps.rs` (lookup by spec file, design decision, many requirements, steps stored before for a per-user database) and `tests/shared.rs` (steps stored before for event files, with a hand-written line without paths).
- A database of 0.4.0 is simulated (views dropped, `user_version` 3, entry paths cleared), not made by the 0.4.0 binary.
- Not done here: docs and the live run (ticket 05).
- Noticed, not changed: `record-specs` collapses whitespace in a capability name and a gps step keeps the name as given, so the two paths would differ for a name with doubled or outer spaces.

Parent, acceptance: the Verification Step run again by the parent passes (177 tests, clippy and fmt clean, the four markers found). No independent reviewer, by the queue's `risk` rule: the ticket changes no schema, event file format or command, only the paths of derived entries, and the parent read the whole source diff (30 lines in `src/store.rs`, `src/gps.rs`, `src/specs.rs`): `apply` works the paths out from the stored step, the decision gets them in a context of its own, the amendment keeps the context without paths, and one `is_folder_name` now serves both the input check and the link. `src/specs.rs` is outside the Files to Touch and needed for that shared rule. Recorded, not changed: `record-specs` makes a capability name one line while a step keeps it as given, which differs only for names with doubled or outer spaces, and gps names are slugs; the 0.4.0 database of the upgrade tests is simulated, and ticket 5 runs the real 0.4.0. Requested model sonnet with effort high; the actual model is not reported by the host.

## Blockers / Challenges

None

## Commits

- 777e526 feat: link gps steps to the spec files of the capabilities they change (ticket 03)

## Time Spent

11m (ticket-start.js to ticket-complete.js)
