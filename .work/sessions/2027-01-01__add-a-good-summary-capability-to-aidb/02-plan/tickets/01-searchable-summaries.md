# Ticket 01: searchable-summaries

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] Applying a `SessionSummary` event also writes an `entry` row of kind `session_summary` (title = the summary's first line, clipped; body = the whole summary; session set) and its `entry_text` row; a newer summary of the same session removes the older one's entry and index rows. The `session` table keeps working as before.
- [ ] A `SessionEnded` event with a non-empty summary behaves the same as a summary.
- [ ] `aidb recall` lists a matching summary among the other entries, with its session (text and `--json`): `recall/summary found`.
- [ ] After two summaries in one session, only the newer is found, also after `aidb rebuild`: `recall/summary replaced`.
- [ ] `SCHEMA_VERSION` is raised to 5: a test opens a version 4 database holding a summary, sees it upgraded with a `.v4.bak` copy made, and recall then finds the summary; the version checks in `tests/gps.rs` and `tests/specs.rs` follow the new version.
- [ ] The overview's event count, periods and latest events leave `session_summary` entries out (the existing counts in `tests/cli.rs` stay as they are); reminder, shared-database copy, purge and compact tests still pass; purging a summary clears its entry and index text.
- [ ] Recall's JSON entries gain a `session` field and may have kind `session_summary`: `command-line/recall as JSON` still passes and checks them; `docs/json.md` documents the field and the kind, and the README views table says `history` also holds session summaries.

**Files to Touch:**
- `src/store.rs`
- `src/recall.rs`
- `src/report.rs`
- `src/overview.rs`
- `src/shared.rs`
- `tests/store.rs`
- `tests/cli.rs`
- `tests/gps.rs`
- `tests/specs.rs`
- `docs/json.md`
- `README.md`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings
```

Expected:
All tests pass (including new ones whose comments hold `scenario: recall/summary found` and `scenario: recall/summary replaced`) and clippy reports no warnings.

**Notes:**

Both append and rebuild go through `apply` in `src/store.rs`: change it there only. Trace each scenario with a comment `// scenario: <capability>/<scenario name>` in the test, as the existing tests do. Check every query that selects from `entry` without a kind filter (overview `latest`, spans and period counts, `history` view): the overview's counts, periods and latest events exclude summaries. The `history` view's columns stay the same. Tests use temporary databases; never run against the real per-user database.
