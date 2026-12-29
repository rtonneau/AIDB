# Ticket 04: init-repo

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] `shared-database/opt in`: `aidb init --repo` creates `.work/aidb/aidb.db`, copies this project's authored events in their order with their links, leaves the per-user database unchanged, and prints how many of each it copied and to review before committing
- [ ] Copied ids are derived from the original event, so running it again adds nothing and opting in on two branches then merging gives each event once (tested after ticket 5's merge command exists, here by comparing ids)
- [ ] It does what `init` does, and adds `.work/aidb/local.db`, its journals and `aidb.db-journal` to `.gitignore`; it is refused outside a git repository and when `.work/aidb/aidb.db` is ignored
- [ ] Plain `init` in a repo database project keeps using it; `init --undo` leaves `.work/aidb/` in place and says so
- [ ] `README.md` explains the repo database, what is published when it is pushed, and how to leave it

**Files to Touch:**
- `src/init.rs`
- `src/main.rs`
- `src/shared.rs`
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

Keep the existing rule of `init`: read and check every file before writing the first one.
