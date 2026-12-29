# Ticket 07: gps-import

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `gps-activity/backfill`: `aidb gps import` reads every session in `.work/sessions/` (history, resume title, design, size and spec delta files) and stores what is missing; a second run adds nothing
- [ ] A step sent by `record` and then imported, or the reverse, is stored once, also when done on two branches and merged
- [ ] `gps-activity/unreadable session`: it is named on standard error and the others are imported
- [ ] `init --repo` runs the import and says how much it added
- [ ] `docs/gps.md` says which files are read and that hand-recorded decisions are not recovered

**Files to Touch:**
- `src/gps.rs`
- `src/main.rs`
- `src/init.rs`
- `tests/gps.rs`
- `docs/gps.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test gps
```

Expected:
All checks pass with no warnings, and the tests named in the criteria exist and run.

**Notes:**

Test with a fixture copied from `.work/sessions/2026-12-29__cli-json-output` of this repo.
