# Ticket 02: repo-database

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] A project whose checkout has `.work/aidb/aidb.db` uses it from the command line, hooks and MCP tools, also when `--db` or `AIDB_PATH` is set (they name the per-user database); `recall --all` searches the per-user database; `command-line/show the path` prints the local file, which holds the outside views; `shared-database/repo without opting in` behaves as today
- [ ] The committed file holds only authored events: each has an 8-character random id, a sequence number one above the highest in the file, a purged flag, and refers to other events by id; no WAL side files
- [ ] `shared-database/nothing local published`: no project key, project path or `ProjectLinked` event is written; a path outside the project is left out; a test searches the file bytes for the checkout and home folders
- [ ] `.work/aidb/local.db` holds commits, session starts and ends, reminders and the search index; `shared-database/commits stay local` leaves the committed file byte for byte the same
- [ ] A session end with a summary is also written to the committed file as a summary
- [ ] `shared-database/fresh clone`: with only the committed file, the authored state is rebuilt and commits are read from git
- [ ] Commit entries have ids derived from the commit sha, the same after a rebuild
- [ ] `shared-database/reference after merge`: stable ids resolve after the local file is deleted and rebuilt
- [ ] Replay order is sequence, then id: two amends in the same second keep their order, and two decisions replacing the same one do not fail the replay (the later wins)
- [ ] A committed file written by a newer schema is refused

**Files to Touch:**
- `src/store.rs`
- `src/shared.rs`
- `src/lib.rs`
- `src/schema.sql`
- `src/project.rs`
- `src/recall.rs`
- `src/reminder.rs`
- `src/overview.rs`
- `src/report.rs`
- `src/main.rs`
- `src/mcp.rs`
- `src/hook.rs`
- `tests/shared.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test shared
```

Expected:
All checks pass with no warnings, and the tests named in the criteria exist and run.

**Notes:**

Write the committed file first. The local file may be deleted: only session start and end times are then lost. Tests create the repo database through the library, since `init --repo` comes in ticket 4.
