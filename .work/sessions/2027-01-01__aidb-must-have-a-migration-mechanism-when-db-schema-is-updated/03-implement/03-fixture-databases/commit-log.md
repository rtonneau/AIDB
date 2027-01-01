# Ticket 03: fixture-databases

**Status:** ✅ Done

## Local Test Result

`cargo test`: all suites pass. Passed per suite: lib 17, cli 42, gps 35, migrations 4 (1 ignored, the fixture helper), shared 67, specs 25, store 35. Output: `.scratch/tests/2027-01-01__aidb-must-have-a-migration-mechanism-when-db-schema-is-updated/evidence/` `ticket-03-cargo-test.txt`.

`cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`: clean.

Fixtures made once with `cargo test --test migrations regenerate_fixture -- --ignored` (1 passed). Both databases: `user_version` 5, `integrity_check` ok, no match for the user name, `Users`, `AppData` or a drive path in any fixture file.

Hand check: the status that `apply()` gives a commit was changed from `done` to `recorded`. `a_per_user_fixture_is_migrated_to_what_a_rebuild_gives` and `a_repo_fixture_is_migrated_to_what_a_rebuild_gives_without_copying_the_event_files` both failed. Output with the diff: `.scratch/tests/2027-01-01__aidb-must-have-a-migration-mechanism-when-db-schema-is-updated/evidence/` `ticket-03-apply-changed-fails.txt`. Reverted; `src/store.rs` has the same SHA-256 as before.

## Review Notes

Parent: base aef27c53bfbdba768dbecac7b35309bffc3cc766; only gps session files changed before the ticket. Mode: delegate (gps-implementer, sonnet, high). Recovery count: 0.

- Fixtures: `tests/fixtures/db/v5/aidb.db` and `tests/fixtures/db/v5/repo/.work/aidb/` (`format` 2, one event file, `local.db`), marked `binary` in `.gitattributes` before they were made.
- The helper is an `#[ignore]` test (`regenerate_fixture`), not an example, so that the refusal test can call the same function. It takes no argument: it writes `tests/fixtures/db/v<current version>/`.
- A repo database stores "session end with summary" as an end without one plus a `session_summary`, so that sort is required in the per-user fixture only.
- "Derived event" is checked as the gps design decision (topic `gps`), because `derived_id` is filled in per-user databases only.
- Limit of the repo fixture: after a copy every event has the current project key, so a change to how `project_linked` moves rows shows on the per-user fixture only.
- Limit of the no-re-copy assertion (`progress.content` and event rows, as the criterion says): it sees a copy caused by a changed hash or project key, not a copy that would write the same values again.
- `docs/migrations.md` now names the helper, its command and the fixture layout.

Independent review (gps-reviewer, opus, high, base aef27c5): no findings. Parent ran `cargo clippy --all-targets -- -D warnings` (clean, evidence/clippy-03.txt) and `cargo test --test migrations` (4 passed, 1 ignored). Accepted: all criteria met.

## Blockers / Challenges

None

## Commits

- 2059df5 test: schema-5 fixture databases that catch a change to apply() without a migration (ticket 03)

## Time Spent

9m (ticket-start.js to ticket-complete.js)
