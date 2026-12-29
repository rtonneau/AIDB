# Ticket 02: search-and-agent-specs

**Acceptance Criteria:**
- [ ] The new scenarios `recall/three lists`, `recall/limit of each list` and `recall/only common words` are traced to tests that check them
- [ ] The existing scenarios that the changed requirement keeps, `recall/common words`, `recall/operators in a query` and `recall/nothing found`, are traced to tests that check them
- [ ] The new scenarios `claude-tools/forms of an id`, `claude-tools/unknown id` and `claude-tools/summary without session` are traced to tests that check them
- [ ] The new scenarios `secret-filtering/paths and commits` and `secret-filtering/field names of a step` are traced to tests that check them
- [ ] Every untraced scenario of the living specs recall, file-links, claude-tools, secret-filtering and overview is traced, or is a trace gap with its reason

**Files to Touch:**
- `tests/store.rs`
- `tests/cli.rs`
- `tests/gps.rs`
- `tests/specs.rs`
- `src/secret.rs`

**Verification Step:**

Run:
```bash
cargo test
```

Expected:
All tests pass, and `spec.js` shows no untraced scenario for these five capabilities.

**Notes:**

Unit tests in `src/` can hold markers too.
