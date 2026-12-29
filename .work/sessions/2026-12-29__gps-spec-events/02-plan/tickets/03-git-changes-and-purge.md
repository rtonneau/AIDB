# Ticket 03: git-changes-and-purge

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] Events added to the committed file by git (pull, checkout, merge) appear on the next use, and events gone after switching branch disappear
- [ ] Changes are detected by content, so a purge that keeps the same ids is picked up
- [ ] `purge` removes the text from both files, redacts every correction of the target including ones that arrive later, and says that git history still holds the text
- [ ] A test finds no byte of the purged text in the committed file or the local file, also after a purge pulled from git
- [ ] Purging a commit entry in a repo database is refused with the reason

**Files to Touch:**
- `src/store.rs`
- `src/shared.rs`
- `src/main.rs`
- `tests/shared.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test shared
```

Expected:
All checks pass with no warnings, and the tests named in the criteria exist and run.

**Notes:**

Use the purged flag, never the text `[purged]`, to tell what was purged.
