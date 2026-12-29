# Ticket 05: merge-driver

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `command-line/merge from git`: `aidb merge <base> <ours> <theirs>` writes the union into `<ours>` and exits 0
- [ ] `shared-database/both sides recorded`, tested with a real `git merge` and a real `git rebase`, including two branches that each ran `init --repo`
- [ ] `shared-database/purged on one side` and `shared-database/purged and corrected elsewhere`: in both directions, with no byte of the old text in the result
- [ ] Same id with different content: a purged one wins; otherwise the one recorded first, then by content, the same in both directions
- [ ] `shared-database/unreadable side`: non-zero exit and `<ours>` unchanged
- [ ] `init --repo` writes `.gitattributes` with `-text merge=aidb`; `shared-database/clone without setup`: any use of a repo database sets `merge.aidb.driver` when it is missing; `init --undo` removes it
- [ ] `README.md` says how to redo a merge made before the driver was set, without losing a side, and how to resolve a conflict shown on GitHub

**Files to Touch:**
- `src/shared.rs`
- `src/init.rs`
- `src/main.rs`
- `tests/shared.rs`
- `README.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test shared
```

Expected:
All checks pass with no warnings, and the tests named in the criteria exist and run.

**Notes:**

Git passes temporary files to the driver: do not leave side files next to them. A file added on one side only has an empty base.
