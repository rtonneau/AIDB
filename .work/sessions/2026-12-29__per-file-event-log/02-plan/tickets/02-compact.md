# Ticket 02: compact

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] `aidb compact` on the default branch writes one event file with all events once, in replay order, removes the others and does not commit; the history shown is the same before and after. Covers `shared-database/compact`.
- [ ] It refuses on another branch or a detached `HEAD`. When `origin/HEAD` names another branch, such as `trunk`, it works there and is refused on `main`. Covers `shared-database/other branch`.
- [ ] It refuses while anything under `.work/aidb/events/` is uncommitted. Covers `shared-database/uncommitted events`.
- [ ] A branch that only recorded merges after a compaction with no conflict. Covers `shared-database/merge after compaction`.
- [ ] It refuses in a project without a repo database. Covers `command-line/compact from the command line`.
- [ ] The help text of `compact` says it works on the default branch and leaves the commit to the user.

**Files to Touch:**
- `src/shared.rs`
- `src/main.rs`
- `tests/shared.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass, with no clippy warning and no formatting difference.

**Notes:**

- Default branch: the target of `origin/HEAD` when set, otherwise `main`, otherwise `master`.
- Write the new file before removing the old ones, so that a stop halfway only leaves duplicates, which count once.
- Purged events stay purged in the compacted file.
