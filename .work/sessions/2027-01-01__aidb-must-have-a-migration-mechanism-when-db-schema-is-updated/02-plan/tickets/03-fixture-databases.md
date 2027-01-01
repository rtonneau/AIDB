# Ticket 03: fixture-databases

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] A per-user fixture (`tests/fixtures/db/v5/aidb.db`) and a repo fixture of schema 5 (`local.db` with its `.work/aidb` format and event files) are committed, each with `user_version` 5
- [ ] The fixtures are built from a fixed set of events that covers every branch of `apply()`: session start, end with and without summary, summary; commit; decision with and without `replaces`; note of each type (finding, problem, question); correction of each change (amend, withdraw, resolve, replace); project link; gps step; requirement and capability versions; a derived event; a purge. A test asserts that each of these is present, queried from `event.kind` and the payload
- [ ] A helper (an example or an `#[ignore]` test) regenerates a fixture of the current schema version into a new folder and refuses an existing one; a test shows the refusal
- [ ] A test copies each fixture to a temp folder and opens it with the current aidb, which migrates it. It then checks that every derived table equals what `rebuild()` gives on the same database (`event-log/migrate without replay`). The derived tables are listed from `sqlite_schema`, leaving out `event`, `stable_id`, `progress`, `reminder`, `sqlite_%` and the `entry_text_*` shadow tables. `entry_text` is compared through its rows, and each table is ordered by its key
- [ ] The repo fixture opens in a temp git repository with a fixed `origin` and `progress.commits_read` = 1, through `shared::open`. The test asserts that opening it did not re-copy: `progress.content` and the event rows are unchanged
- [ ] The test fails when `apply()` changes how an event becomes state and no migration covers it. This is checked once by hand on both fixtures, with the failing output saved under `.scratch/tests/2027-01-01__aidb-must-have-a-migration-mechanism-when-db-schema-is-updated/evidence/`, then reverted
- [ ] `docs/gps.md`'s Upgrading section and the README say that later upgrades migrate the database in place. A CHANGELOG fragment in `.work/changelog/` says so

**Files to Touch:**
- `tests/fixtures/db/`
- `tests/migrations.rs`
- `examples/` (the regeneration helper, if it is an example)
- `.gitattributes`
- `docs/gps.md`
- `docs/migrations.md`
- `README.md`
- `.work/changelog/`

**Verification Step:**

Run:
```bash
cargo test
```

Expected:
All tests pass, including tests/migrations.rs for the per-user and repo fixtures of schema 5 and the helper's refusal test.

**Notes:**

Mark `tests/fixtures/db/**` as binary in `.gitattributes`, since the file today only has `* text=auto eol=lf`. Put `// scenario: event-log/migrate without replay` on the fixture test. The fixture holds the stable hash from ticket 2. Check `user_version` = 5 in the fixture before committing it.
