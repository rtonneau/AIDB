# Session: add a good summary capability to aidb

**Date:** 2027-01-01T10:23:12.734Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

AIDB has no good way to say what happened in a project. A session has a summary only when the agent remembers to record one, the overview shows only the latest summary cut to 400 characters, recall cannot search summaries, and nothing summarizes a period such as "since I was last here".

## Context & Constraints

- **Current behavior:** `session_summary` events update the `session` table only (not `entry` nor the `entry_text` search index). The SessionEnd hook records an empty summary. The overview's "Last session" section shows one summary (400 chars). Commits are synced without a session id. The commit reminder (PostToolUse) and prompt reminder are silenced for 10 minutes by any decision, note, correction or summary.
- **Pain point:** sessions without a written summary leave no readable trace; written summaries cannot be found; there is no period view.
- **Dependencies:** events stay the single source of truth (ADR 0002): nothing derived is stored as an event. The overview stays within 4,000 characters. JSON output stays schemaVersion 2 (only fields are added). `rebuild` must give the same state as appending.
- **Tech stack:** Rust, rusqlite (SQLite + FTS5), clap CLI, rmcp MCP server, jiff times.

## Success Metrics

- `aidb recap` (and the MCP tool `recap`) prints what happened since the latest ended session ended, with each session's summary or digest, decisions, notes, gps sessions and commits, within 8,000 characters; `--since`/`--until` change the range; `--json` is complete.
- A session without a written summary still shows a one-line digest (commits in its time span, decisions, notes, corrections and gps steps recorded in it) in the overview and the recap.
- The overview shows the 3 most recent sessions (summary or digest, ~250 chars each) and stays within 4,000 characters; JSON gains `recentSessions` and keeps `lastSession`.
- `aidb recall` finds the latest summary of a session; an earlier summary of the same session is not found.
- After a commit in a session with no summary recorded in the last 10 minutes, the reminder asks for a session_summary, even when a decision was recorded recently.

## Architecture & Approach

1. **Session digest** (derived on read, never stored): for a session, the commits whose time falls between its start and its end (or now while open), plus the decisions, notes, corrections and gps steps recorded with its session id. Rendered as one line, e.g. `3 commits; decided: Use WAL mode; opened problem: Slow start; gps: dark-mode → ship`. A shared function used by overview and recap.
2. **Recap** (`src/recap.rs`): `Store::recap(project, since, until)` returns data (serde) and text. Default `since` = end of the latest ended session of the project; none → whole history. `--since` accepts a date/time or a span like `7d`; `--until` a date/time. Sections: sessions overlapping the range (summary, else digest), decisions made / replaced / withdrawn, problems and questions opened / resolved, findings, gps sessions that moved, commit count with titles. Text bounded at 8,000 chars with a line saying what was left out; JSON complete. Empty range → "Nothing since <time>" plus the last session's summary or digest. CLI `aidb recap [--since] [--until] [--json]`; MCP tool `recap` with `since`/`until`.
3. **Overview**: "Last session" becomes "Recent sessions": 3 latest sessions, summary or else digest, ~250 chars each. JSON: add `recentSessions` `[{session, at, summary, digest}]`; keep `lastSession`.
4. **Recall**: the latest summary of each session is projected into `entry` (kind `session_summary`, title = clipped first line, body = summary) and `entry_text`; a newer summary of the same session removes the older one from entry and the index. Recall lists them among other entries with their session. The overview's latest events exclude them. Existing local databases are rebuilt automatically (schema version bump) so old summaries become searchable.
5. **Reminder**: on a commit, if this session recorded no session_summary in the last 10 minutes (and no reminder was given in that time), remind even if a decision, note or correction was recorded recently; the text asks for a session_summary (and decisions when none were recorded). Prompt reminders unchanged.

## Assumptions & Trade-offs

- Digest commits are linked by time, so overlapping sessions can show the same commits, and a commit made outside Claude during a session is counted in it. Accepted over tagging commits with sessions.
- Digests are not stored, so they are not in event files nor searchable; only written summaries are.
- No LLM is called: digests are mechanical. Good prose summaries still come from the agent, pushed by the soft reminder (no Stop-hook blocking).
- Recap default range ("since the latest ended session ended") can be empty right after a session ends; the empty case shows the last session instead.
- Not doing: PreCompact/Stop hooks, stored digests, summaries of other projects (`recap` is per project).

## Open Questions

None.

## Notes

Terms added to the glossary: Session summary, Session digest, Recap. Names chosen so "summary" keeps meaning the agent's text. `recap` was chosen over `summary` and `digest` for the period command.
