# Ticket 03: project-and-gps-specs

**Acceptance Criteria:**
- [ ] The new scenarios `gps-activity/new design`, `gps-activity/older step arrives late`, `gps-activity/corrected by hand` and `gps-activity/purged step or design` are traced to tests that check them
- [ ] The new scenarios `gps-activity/session without a history`, `gps-activity/private text across sections` and `gps-activity/link out of the sessions` are traced to tests that check them
- [ ] The new scenarios `project-connection/git settings`, `project-connection/event files not shared`, `project-connection/report of the copy` and `project-connection/undo with a repo database` are traced to tests that check them
- [ ] Every untraced scenario of the living specs project-connection, project-identity, session-hooks and command-line is traced, or is a trace gap with its reason
- [ ] `cargo clippy --all-targets` and `cargo fmt --check` report nothing

**Files to Touch:**
- `tests/cli.rs`
- `tests/shared.rs`
- `tests/gps.rs`
- `tests/store.rs`
- `src/project.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass with no warning, and `spec.js` shows no untraced scenario in any capability.

**Notes:**

Windows asks the system for the home folder and not the environment, so the test that init refuses the home folder proves nothing there. aidb not being on the PATH needs a PATH without the folder of the built program.
