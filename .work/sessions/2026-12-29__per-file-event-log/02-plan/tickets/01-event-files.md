# Ticket 01: event-files

**Model:** heavy
**Effort:** xhigh

**Acceptance Criteria:**
- [ ] Authored events are written as one JSON object per line to `.work/aidb/events/<8 random characters>.jsonl`, and `.work/aidb/format` holds the version and marks a repo database. Covers `shared-database/opt in`, `shared-database/fresh clone`, `shared-database/commits stay local`, `shared-database/repo without opting in`, `shared-database/nothing local published`.
- [ ] aidb appends only to the file that `local.db` records as created by this checkout, and only while that file exists, still holds what aidb last wrote there and is not in `HEAD`; otherwise it starts a new name. Covers `shared-database/uncommitted file`, `shared-database/committed file`.
- [ ] Record, commit on branch A, switch to branch B, record, merge: a second file name, no conflict, every event once. The same holds for record, `git stash -u`, record, `git stash pop`.
- [ ] Replay keeps an event after those it names, also across files and with equal times, stays harmless with a missing link target, finishes when two files order the same events differently, and gives the same order after `local.db` is deleted.
- [ ] Events that git brings appear on the next use, and events of files absent from the checked-out branch disappear.
- [ ] A line that is not a valid event, including a conflict marker, fails with file and line, and a newer format version is refused; nothing is changed. Covers `shared-database/unreadable line`.
- [ ] Plain git merge, rebase and squash merge of two branches that each recorded give no conflict and every event once, with no `merge.*` setting. Covers `shared-database/both sides recorded`.
- [ ] An id in several files counts once, a purged copy wins, otherwise the same version wins in every clone. Covers `shared-database/same event in two files`, `gps-activity/stored on two branches`.
- [ ] Purge rewrites every file that holds the event or a correction of it, and a correction arriving later is redacted on the next use. Afterwards no file under `.work/aidb/` holds the text, and a purge stopped between two files is finished on the next use or a rerun. Covers `shared-database/purged on one side`, `shared-database/purged and corrected elsewhere`.
- [ ] Ids stay the same across merges and clones. Covers `shared-database/reference after merge`.
- [ ] Help texts and messages in `src/` describe the event files and name neither `aidb.db` in the repository nor a driver.
- [ ] `aidb merge`, the driver setup and removal, the SQLite committed schema and their tests are gone. `init --repo` writes no merge setting, keeps line endings of the event files untouched, ignores only local files, and refuses when git would ignore the format file or an event file.

**Files to Touch:**
- `src/shared.rs`
- `src/shared.sql`
- `src/local.sql`
- `src/init.rs`
- `src/main.rs`
- `src/store.rs`
- `tests/shared.rs`
- `tests/gps.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass, with no clippy warning and no formatting difference.

**Notes:**

- Replay order, strongest rule first: an event comes after the events it names (`/replaces`, `/target`, `/change/by`); the line order within a file is kept; files interleave by (`recorded_at`, id). Skip ids already emitted. When every head is blocked, emit the smallest (`recorded_at`, id), so that replay always finishes. There is no `seq` any more. `recorded_at` has whole seconds only: unlinked events of different files in one second are ordered by id, which is accepted.
- Missing link targets must stay harmless, as today.
- Write files atomically: temporary file in `.work/aidb/` with the ignored `local.db-` prefix, then rename. Keep the Windows retry (`patiently`) and the check that the file did not change since it was read.
- Keep the existing lock on `local.db` as the only writer lock, and the content hash that drives `refresh`, now over all event files.
- Order the writes so that a stop halfway (purge across several files) is finished on the next use or a rerun.
- Add `scenario: <capability>/<scenario>` comments to the tests that cover delta scenarios.
