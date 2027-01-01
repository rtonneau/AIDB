# Ticket 01: searchable-summaries

**Status:** ✅ Done

## Local Test Result

`cargo test && cargo clippy --all-targets -- -D warnings` (run as two commands, output kept): both exit 0.

- Tests: 204 passed, 0 failed (result lines 12, 0, 41, 35, 65, 25, 26, 0).
- Clippy: no warnings. `cargo fmt --check` and `git diff --check`: clean.
- Logs under `.scratch/tests/2027-01-01__add-a-good-summary-capability-to-aidb/evidence/`: `01-cargo-test.log`, `01-cargo-clippy.log`, `01-repo-database-smoke.txt` (scratch repo database: after a summary and a session end with a summary, recall finds only the newer, also after rebuild; the overview counts 1 event).

## Review Notes

- Entry and index rows, newer replaces older, SessionEnded with a summary: `insert_summary` called from `apply` only; `session` table statements unchanged. A blank end summary adds no entry.
- `recall/summary found` (`tests/cli.rs`, text and `--json`) and `recall/summary replaced` (`tests/store.rs`, with rebuild equality and purge of entry, index and files).
- Schema 5 needs no new SQL: the existing upgrade path rebuilds. Version 4 upgrade test checks `.v4.bak` and recall; version checks in `tests/gps.rs` and `tests/specs.rs` now expect 5.
- Overview count, periods and latest exclude summaries through one filter; existing counts in `tests/cli.rs` unchanged. `history` view columns unchanged.
- `session` in recall JSON, checked in the `command-line/recall as JSON` test; `docs/json.md` and the README views table updated. Text output names the session for summaries only.
- `src/shared.rs` needed no change: copy, purge and compact work from the event log.

Noticed, left as is (outside the criteria):

- The outside views `projects` (number of events) and `activity` now count summary entries too.
- The MCP `recall` tool description in `src/mcp.rs` still says "then commits and notes", without session summaries.

**Parent (base d8bca07fb289c7d12d0b2c90eac770c94aad960b; `.session-config.json` pre-existing gps change, not ticket work).** Independent review (gps-reviewer, sonnet/high): REVIEWED, no findings. Verification gaps noted, accepted by reading the code: no direct test of `entry_text` row removal on replacement, of a repo `local.db` 4→5 upgrade, of purging a summary in a repo database, or of title clipping. Out of scope, carried to ticket 03: the MCP `recall` tool description does not mention session summaries. Accepted: all criteria met, tests/clippy/fmt pass (evidence logs newer than the last edit).

## Blockers / Challenges

None

## Commits

- 3877c8f feat: make session summaries searchable (ticket 01)

## Time Spent

7m (ticket-start.js to ticket-complete.js)
