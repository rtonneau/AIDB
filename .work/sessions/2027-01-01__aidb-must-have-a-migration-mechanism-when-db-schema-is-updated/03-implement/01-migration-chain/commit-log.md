# Ticket 01: migration-chain

**Status:** ✅ Done

## Local Test Result

`cargo test` (full output in `.scratch/tests/2027-01-01__aidb-must-have-a-migration-mechanism-when-db-schema-is-updated/evidence/cargo-test-01.txt`):

- unittests src/lib.rs: 17 passed (5 new in `store::tests`)
- tests/cli.rs: 42 passed
- tests/gps.rs: 35 passed
- tests/shared.rs: 65 passed
- tests/specs.rs: 25 passed
- tests/store.rs: 35 passed (1 new: `a_migration_that_fails_leaves_the_database_as_it_was`)
- 0 failed. `cargo clippy --all-targets` clean, `cargo fmt --check` clean.

## Review Notes

Parent: base 301c282322a10476587361cc3ae3e598f7e99b4b; the only changes before the ticket are the gps session files (.session-config.json, 03-implement/). Mode: delegate (gps-implementer, opus, high). Recovery count: 0.

Checked against the Acceptance Criteria:

- Chain: `create_schema` calls `migrate(&tx, in_repo, version, &MIGRATIONS)` for versions 1..5. `Migration { version, name, run: fn(&Connection, bool) -> Result<bool> }`; `run` can run SQL, call `replay`, or give `true` to ask for one full rebuild after the chain.
- Targeted replay: `replay(tx, in_repo, Option<&[&str]>)` selects by `event.kind` through `json_each`, ordered by `event.id` (per-user) or `stable_id.turn` (repo). `rebuild()` now clears the state and calls `replay(tx, in_repo, None)`, so both share one replay order. The repo query uses a LEFT JOIN so that `rebuild` still fails on a `stable_id` row without an event, as before. Tests `a_targeted_replay_gives_what_a_rebuild_gives` (per-user) and `..._in_a_repo_database` (via `shared::create` + `shared::open` in a temp folder without git) inject a step that clears session-summary entries and the `session` table and replays only session kinds; state equals `rebuild()`. The repo test sets `stable_id.turn` opposite to row order and asserts the summary replayed last by turn wins.
- 1 to 4 as today: steps 2 (reminder.sql), 3 (derived.sql), 4 (specs.sql, plus local_specs.sql in a repo local.db), 5 (no SQL); all ask for a rebuild, which runs once. Existing upgrade tests in tests/store.rs, gps.rs, specs.rs, shared.rs pass unchanged. One difference: local_specs.sql now runs only for a repo local.db below version 4 (step 4), not also at version 4; it is a DROP VIEW + CREATE VIEW of the view a v4 local.db already has, so the result is the same.
- Version 0, current and newer: unchanged code paths; `a_database_from_a_newer_version_is_left_alone` passes.
- One transaction: `user_version` is set after each step inside the caller's transaction. Errors read "migration N (name) failed, so the database is left at version X. This is a bug in aidb: please report it" (the rebuild gets "the rebuild after migration N (name) failed ..."). Unit test `a_failing_step_changes_nothing_and_is_named` and integration test `a_migration_that_fails_leaves_the_database_as_it_was` (real step 2 fails on a v1-marked db that already has `reminder`) both check message, `user_version` and state; both carry `// scenario: event-log/migration fails`.
- Injected steps: `the_chain_runs_the_steps_above_the_stored_version_in_order_and_rebuilds_only_when_asked` checks order, the version filter, and that a stray `session` row survives unless a step asks for a rebuild.
- Backup: `back_up` still runs before the chain for the per-user database only; untouched.
- `docs/migrations.md`: when a migration is needed, how to add a step, SQL vs targeted replay vs full rebuild (with the caveat that replayed rows that carry a project need `project_linked` too), tests, and a new fixture in `tests/fixtures/db/` at release (ticket 03 adds the fixtures and the regeneration helper, and also lists this doc).
- `SCHEMA_VERSION` stays 5; `event` and the guard triggers are untouched; `the_migrations_are_consecutive_and_end_at_the_schema_version` pins `MIGRATIONS` to 2..=SCHEMA_VERSION.

Independent review (gps-reviewer, opus, high, base 301c282): no findings, no verification gaps. Parent re-ran `cargo clippy --all-targets` (clean) and `cargo fmt --check` (clean). Accepted: every Acceptance Criterion is met with passing tests; the docs/migrations.md link to fixtures is covered by ticket 03.

## Blockers / Challenges

- The repo-mode test first assumed the rows returned by `append` stay the same; `Repo::publish` can re-copy the authored events, which changes their rows and turns. The test now finds the summaries by payload and sets their turns explicitly.
- Outside the ticket, not changed: `replay` with `Some(kinds)` has no caller outside tests yet; it is there for future steps, as the ticket asks.

## Commits

- f8fa001 feat: run schema upgrades through a migration chain with targeted replay (ticket 01)

## Time Spent

11m (ticket-start.js to ticket-complete.js)
