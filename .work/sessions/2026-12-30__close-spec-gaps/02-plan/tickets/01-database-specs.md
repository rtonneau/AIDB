# Ticket 01: database-specs

**Acceptance Criteria:**
- [ ] The new scenarios `event-log/upgrade`, `event-log/copy fails` and `event-log/purge after an upgrade` are traced to tests that check them
- [ ] The new scenarios `shared-database/purge stopped halfway`, `shared-database/file can't be written`, `shared-database/files changed meanwhile`, `shared-database/git history`, `shared-database/purge a commit`, `shared-database/text about a purged event`, `shared-database/file outside the project` and `shared-database/session id with a folder` are traced to tests that check them
- [ ] The new scenarios `decisions-and-notes/text from a spec`, `decisions-and-notes/gps step` and `decisions-and-notes/empty amendment` are traced to tests that check them
- [ ] Every untraced scenario of the living specs event-log and decisions-and-notes is traced, or is a trace gap with its reason

**Files to Touch:**
- `tests/store.rs`
- `tests/cli.rs`
- `tests/shared.rs`
- `tests/gps.rs`
- `tests/specs.rs`

**Verification Step:**

Run:
```bash
cargo test
```

Expected:
All tests pass, and `spec.js` shows no untraced scenario for event-log and decisions-and-notes.

**Notes:**

A purge while another program reads the per-user database (event-log/database in use) waits for the store's patience of 10 seconds.
