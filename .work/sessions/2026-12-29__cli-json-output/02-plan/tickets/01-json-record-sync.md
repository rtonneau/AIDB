# Ticket 01: json-record-sync

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `command-line/record as JSON`: every `record` subcommand with `--json` prints `{schemaVersion: 1, id, hidden, related: [{id, title}]}`; `related` is filled in the same cases as the text answer
- [ ] `command-line/sync as JSON`: `sync --json` prints `{schemaVersion: 1, project, added}`
- [ ] `command-line/unsupported command`: every other command given `--json` exits non-zero before touching the database, files or git, and says which commands accept it (at this ticket that includes recall and overview)
- [ ] `command-line/failure with JSON`: a failing command with `--json` prints nothing on stdout, the error on stderr, and exits non-zero
- [ ] Text output and MCP answers are unchanged
- [ ] `docs/json.md` states the versioning rule and both shapes, and `README.md` points to it
- [ ] Each scenario above has a test in `tests/cli.rs` marked `// scenario: command-line/<name>`
- [ ] Before the refactoring, a test pins the exact text of a record that lists related decisions; it still passes afterwards
- [ ] Tests cover `--json` for the corrections (amend, withdraw, replace, resolve) and the session subcommands, `hidden: true` and a non-empty `related`

**Files to Touch:**
- `src/main.rs`
- `src/report.rs`
- `tests/cli.rs`
- `docs/json.md`
- `README.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All checks pass with no warnings.

**Notes:**

`hook` output is already a protocol of its own and `mcp` speaks MCP: both refuse `--json`. A hook must never exit with code 2 (see `main`). Split `Store::record` into a structured result that the text answer is formatted from, so the two can't disagree.
