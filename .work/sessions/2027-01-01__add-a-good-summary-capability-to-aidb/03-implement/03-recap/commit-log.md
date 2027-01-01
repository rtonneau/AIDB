# Ticket 03: recap

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step from the repo root, with the scratch database only (`--db .scratch/tests/2027-01-01__add-a-good-summary-capability-to-aidb/recap.db`; the repo has no `.work/aidb` repo database, so nothing else was opened):

- `cargo test`: all pass. lib 12, cli 42, gps 35, shared 65, specs 25, store 33 (evidence/03-cargo-test.txt).
- `cargo clippy --all-targets -- -D warnings`: no warnings (evidence/03-clippy.txt).
- `cargo run -q -- --db $D/recap.db sync`: "Added 60 commits".
- `cargo run -q -- --db $D/recap.db recap --since 30d`: a recap page of this repo's 60 commits, 3,909 characters, in evidence/recap.txt (copy: evidence/03-recap.txt). The scratch database has no sessions or decisions, so only the Commits section shows.
- By hand on the same scratch database: `recap --since 30d --json` prints schemaVersion 2 with string ids; `recap --since 1990-01-01 --until 1990-01-02` prints "Nothing since 1990-01-01T00:00:00Z."; `recap --since bogus` exits 1 with `"bogus" is not a date such as 2026-01-31, a UTC time such as 2026-01-31T09:30:00Z or a number of days such as 7d`.

## Review Notes

Checked against each Acceptance Criterion:

- `Store::recap(project, since, until) -> Recap` (src/recap.rs), serde camelCase, reusing the overview's `RecentSession`, `Open` and `GpsSession` and the ticket 02 digest. Sections: sessions (summary, else digest), decided, replaced (by a correction or by a decision's `replaces`), withdrawn, opened problems and questions, resolved, findings, gps sessions that moved with their latest phase, commits with titles. Lists are newest first.
- Range: default start is `max(ended_at)` of the project's sessions, else the whole history (`since: null`); `--since` takes a date, an RFC 3339 time or `Nd`, `--until` a date (to its last second) or a time. Both ends are included; a session that ended exactly at the start is left out, so the default range does not show the previous session again. A time without an offset, `-3d`, `7` and a start after the end are refused with a clear error. Tests: `recap/no ended session`, `recap/given start`.
- Empty range: "Nothing since <since>." plus "Last session, <day>: <summary or digest>" (`recap/empty range`). Sessions with no summary and an empty digest, such as the one asking, do not count, as in the overview's Recent sessions.
- Bound: 8,000 characters; the largest section gives way, oldest line first, and `counted_section` says "- N older not shown" (`recap/long range`, 300 commits, 60 decisions, 60 sessions). Each section keeps at most 100 lines before fitting, so a long history is not re-rendered line by line.
- CLI `aidb recap [--since] [--until] [--json]`; `command-line/recap as JSON` test; the `--json` guard accepts recap and the message (and the check in tests/cli.rs) now reads "record, recall, sync, overview, recap and gps specs".
- MCP tool `recap` (optional `since`, `until`), read-only; `the_tools_record_correct_recall_and_recap` checks its text equals `aidb recap --until 2099-01-01`; `the_server_closes_the_database_after_each_call` now also makes a recap call and checks the WAL file is gone. There is no separate tools/list test in the repo, so the tool-calling test is the one that names it.
- The `recall` tool description now says "then commits, notes and session summaries" (carried from ticket 01's review).
- Docs: README Use section, MCP tool list and `--json` line; docs/json.md `recap` section; src/guide.md says when to call recap.
- overview.rs: `recent_sessions`, `section`, `counted_section` and `day` became `pub(crate)` for reuse; no behaviour change.

Not done, outside the ticket: no CHANGELOG entry (tickets 01 and 02 added none either).

**Parent (base 7c6bfacfca471032e3ffc63456221f9d4fecfc90; `.session-config.json` is a gps script change).** Independent review (gps-reviewer, opus/high), round 1: P2 `src/recap.rs` default start ignored `--until` (`max(ended_at)` over all sessions), so `--until` alone before the last session end, or a session end ahead of the clock, was refused; P3 `section` in `src/overview.rs` widened to `pub(crate)` without need. Correction pass 1 (parent, inline): default start is `max(ended_at) ... AND ended_at <= until`; `section` private again; test case for `until` alone in `a_recap_starts_when_the_latest_session_ended_or_when_asked`; doc wording in `docs/json.md` and `Store::recap` updated. Re-verified: cargo test all pass (lib 12, cli 42, gps 35, shared 65, specs 25, store 33), clippy clean, fmt clean (evidence/03-parent-fix.txt). Round 2 re-review of the corrected diff: no findings. Accepted: all criteria met; both findings fixed.

## Blockers / Challenges

- jiff parses a date from a date-time without an offset (`2026-01-01T10:00`) and drops the time; the date parser now refuses text with a time part, and a test covers it.
- The first test run had ids off by one (the SessionStarted event takes #1) and a wrong offset in a test; fixed in the tests.
- `RUST_BACKTRACE` is set in this shell, so a CLI error also prints a backtrace; not caused by this change.

## Commits

- bad7997 feat: aidb recap command and MCP tool (ticket 03)

## Time Spent

15m (ticket-start.js to ticket-complete.js)
