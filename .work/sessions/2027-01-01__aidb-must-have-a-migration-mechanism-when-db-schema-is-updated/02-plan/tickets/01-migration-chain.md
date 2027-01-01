# Ticket 01: migration-chain

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `create_schema` runs an ordered list of migration steps from the stored `user_version` up to `SCHEMA_VERSION`, each a named step that can run SQL, call the targeted replay, or ask for a full `rebuild()`
- [ ] A targeted replay helper, e.g. `replay(tx, in_repo, kinds: &[&str])`, runs `apply()` for only the events of the given kinds, in replay order (`event.id` per-user, `stable_id.turn` in a repo file). The calling step clears the rows it re-derives first. A test injects a step that clears the session-summary entries and replays only the session kinds; the result equals `rebuild()`, in per-user mode and in `in_repo` mode
- [ ] A database of schema 1 to 4 upgrades as today: the added SQL files (and `local_specs.sql` in a repo `local.db`), then one full rebuild. The existing upgrade tests in `tests/store.rs`, `tests/gps.rs`, `tests/specs.rs` and `tests/shared.rs` pass unchanged
- [ ] A new database (version 0) and a current one behave as before; a newer one is still refused (`event-log/newer database`)
- [ ] All steps and the `user_version` update run in one transaction. When a step fails, nothing is changed, `user_version` keeps its old value, and the error names the failing step and says to report it (`event-log/migration fails`)
- [ ] Tests with injected steps show that the steps run in order, only those above the stored version run, and there is no full rebuild unless a step asks for one
- [ ] The copy before an upgrade is unchanged (per-user database only)
- [ ] `docs/migrations.md` explains how to add a migration: a new step, when to replay and when to rebuild, and a new fixture at release

**Files to Touch:**
- `src/store.rs`
- `tests/store.rs`
- `docs/migrations.md`

**Verification Step:**

Run:
```bash
cargo test
```

Expected:
All tests pass, including the new migration-chain tests and the existing upgrade tests in tests/store.rs, tests/gps.rs, tests/specs.rs and tests/shared.rs.

**Notes:**

The mechanics can be unit tests inside `src/store.rs` (`#[cfg(test)]`) that call the chain runner with a list of injected steps; the implementer chooses. Put `// scenario: event-log/migration fails` on the failure test. `event` stays untouched by every step, and the guard triggers stay in place. Keep `SCHEMA_VERSION` at 5. Existing tests in `tests/store.rs` stay unchanged; only add new ones.
