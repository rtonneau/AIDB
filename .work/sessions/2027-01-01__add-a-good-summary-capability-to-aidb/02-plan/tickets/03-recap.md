# Ticket 03: recap

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `Store::recap(project, since, until)` returns a serializable recap: range, sessions overlapping it (summary, else digest), decisions made, replaced or withdrawn, problems and questions opened or resolved, findings, gps sessions that moved (with their latest phase), commits (count and titles).
- [ ] Default range starts at the end of the latest ended session: `recap/no ended session` (whole history otherwise); `--since` takes a date, a time or `Nd`, `--until` a date or time: `recap/given start`.
- [ ] Empty range says "Nothing since <time>" and shows the last session with its summary or digest: `recap/empty range`.
- [ ] Text stays within 8,000 characters and counts what it left out: `recap/long range`.
- [ ] CLI `aidb recap [--since] [--until] [--json]`; JSON prints every section complete with schemaVersion 2 and string ids: `command-line/recap as JSON`. The Commands scenarios still pass: `command-line/purge needs confirmation`, `command-line/text from standard input`, `command-line/recall without question`, `command-line/commit of a record`.
- [ ] The `--json` guard accepts recap and its refusal message names it (update the exact message checked in `tests/cli.rs`): `command-line/unsupported command`, `command-line/failure with JSON`; the other JSON scenarios still pass: `command-line/recall as JSON`, `command-line/record as JSON`, `command-line/sync as JSON`, `command-line/overview as JSON`.
- [ ] MCP tool `recap` with optional `since` and `until`, same text as the CLI, and the tool list test names it. The Tool set scenarios still pass: `claude-tools/replace without the newer number`, `claude-tools/recall without question`, `claude-tools/large limit`, `claude-tools/nothing stays locked` (a recap call leaves the database closed).
- [ ] README (Use section, the MCP tool list in "Connect it to Claude Code", and the line listing the commands that accept `--json`), `docs/json.md` (a `recap` section) and `src/guide.md` (when to call recap) describe it.

**Files to Touch:**
- `src/recap.rs`
- `src/lib.rs`
- `src/main.rs`
- `src/mcp.rs`
- `src/guide.md`
- `README.md`
- `docs/json.md`
- `tests/store.rs`
- `tests/cli.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && D=.scratch/tests/2027-01-01__add-a-good-summary-capability-to-aidb && mkdir -p $D/evidence && cargo run -q -- --db $D/recap.db sync && cargo run -q -- --db $D/recap.db recap --since 30d | tee $D/evidence/recap.txt
```

Expected:
All tests pass with the new scenarios traced, no clippy warnings, and the last command prints a recap page of this repo's commits from a scratch database (never the real per-user one), saved in evidence/recap.txt.

**Notes:**

Follow the overview's structure (`src/overview.rs`: data struct with serde camelCase, text built from it with `clip`, `section` and `counted_section`). Reuse the digest from ticket 2. The `--json` guard in `src/main.rs` refuses unsupported commands: add recap to the allowed set. Parse spans like `7d` with jiff; reject anything else with a clear error. Times in JSON are UTC.
