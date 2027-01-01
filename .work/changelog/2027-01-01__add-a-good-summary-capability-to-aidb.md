---
bump: minor
floor: minor
---
- New `aidb recap [--since] [--until] [--json]` and MCP tool `recap`: what happened since the last session ended (or in a given range), session by session, with decisions, notes, gps sessions and commits.
- A session without a written summary now shows a digest worked out from its commits and records.
- The overview shows the three most recent sessions (summary or digest) instead of only the last summary; its JSON gains `recentSessions`.
- `aidb recall` finds session summaries (the latest of each session); recall JSON entries gain a `session` field.
- After a commit, Claude is reminded to record a session summary when none was recorded in the last 10 minutes.
- The database format is now version 5: existing databases are rebuilt once on first use (a backup is kept), and older aidb versions cannot open them afterwards.
