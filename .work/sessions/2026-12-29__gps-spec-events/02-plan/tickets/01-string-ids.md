# Ticket 01: string-ids

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] In `--json` output every `id` (including `related`, `replacedBy` and overview lists) is a string and `schemaVersion` is 2: `command-line/record as JSON`, `command-line/recall as JSON`, `command-line/sync as JSON`, `command-line/overview as JSON`, `command-line/unsupported command`, `command-line/failure with JSON`
- [ ] The command line and the MCP tools take an id as text (`replaces`, `id`, `by`, `purge`), with or without a leading `#`; a number still works
- [ ] `decisions-and-notes/record a decision`, `decisions-and-notes/replace while recording`, `decisions-and-notes/already replaced`, `decisions-and-notes/related decisions` hold with ids as text
- [ ] Text output is unchanged, and an unknown id gives the same error as today
- [ ] `docs/json.md` describes version 2

**Files to Touch:**
- `src/main.rs`
- `src/mcp.rs`
- `src/report.rs`
- `src/recall.rs`
- `src/overview.rs`
- `src/store.rs`
- `tests/cli.rs`
- `docs/json.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All checks pass with no warnings.

**Notes:**

Give ids one type that resolves to the internal row number through the store, so ticket 2 only changes how it resolves. MCP clients may still send a JSON number.
