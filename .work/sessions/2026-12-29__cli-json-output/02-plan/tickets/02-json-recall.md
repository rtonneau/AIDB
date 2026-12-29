# Ticket 02: json-recall

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `command-line/recall as JSON`: `recall --json` prints `{schemaVersion: 1, project, decisions[], others[], truncated}`; `project` is null with `--all`
- [ ] Each entry has `id, project, at, kind, noteType, title, body, topic, status, statusNote, replacedBy` (`{id, title}` or null) and `paths[]` of `{path, now, exists}`; `now` is null unless git moved it, `exists` says whether the file is there at its current place, or null with `--all`
- [ ] Bodies and path lists are complete; `--limit` applies to each list, and `truncated` is true exactly when either list had more matches than the limit
- [ ] The same entries in the same order as the text answer, for text queries, `--path` and file names in a query; nothing found gives empty lists and exit code 0
- [ ] Text output and MCP answers are unchanged
- [ ] `docs/json.md` describes the shape, and `tests/cli.rs` has a test marked `// scenario: command-line/recall as JSON`
- [ ] Before the refactoring, tests pin the exact text of a text query and a file-name query with more matches than `--limit`; they still pass afterwards, with no new "more" line
- [ ] `truncated` is tested with exactly `limit` matches (false) and `limit + 1` (true), for a text query, a file-name query and `--path`
- [ ] Every `at` is the stored UTC timestamp
- [ ] The refusal message and its test now count `recall` as accepted

**Files to Touch:**
- `src/main.rs`
- `src/report.rs`
- `src/recall.rs`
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

`Store::recall` limits in SQL, so telling whether more matched needs one extra row (without changing the text answer). `Hit` has no `noteType` yet (column `entry.note_type`). Reuse `find` and `locate` in `report.rs`.
