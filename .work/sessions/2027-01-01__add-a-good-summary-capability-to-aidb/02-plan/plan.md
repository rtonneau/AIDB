# Implementation Plan

**Session:** add a good summary capability to aidb
**Date:** 2027-01-01T10:29:52.402Z

## Strategy

Build from the stored state outward. First make session summaries real entries (searchable), then add the derived session digest and use it in the overview, then build the recap on top of both, and last extend the commit reminder. Each ticket leaves `cargo test` and `cargo clippy` green and its spec scenarios traced.

## Tickets Overview

- **Ticket 1:** The latest summary of each session becomes an entry (kind `session_summary`) in `entry` and the search index, so recall finds it; existing databases rebuild automatically.
- **Ticket 2:** A session digest worked out on read, and the overview's "Recent sessions" section (3 sessions, summary or else digest) with `recentSessions` in the JSON.
- **Ticket 3:** `aidb recap [--since] [--until] [--json]` and the MCP tool `recap`, with docs.
- **Ticket 4:** The commit reminder asks for a session summary when the session recorded none in the last 10 minutes, even after a recent decision.

## Sequencing Rationale

Ticket 2's overview and ticket 3's recap list sessions and summaries, so the summary projection (1) comes first; the digest (2) is reused by the recap (3). The reminder (4) is independent and last, as the smallest change.

## Risks & Mitigation

- **Risk:** Projecting summaries into `entry` changes what other queries see (overview latest events, `history` view, reminder, shared-database copy, purge). → **Mitigation:** exclude `session_summary` from overview latest events explicitly; run the full test suite including `tests/shared.rs`; purge of a summary must also clear the entry and index rows (test it).
- **Risk:** Rebuild equality: append and rebuild must give the same state when a session has several summaries. → **Mitigation:** both go through `apply`; add a test that rebuild after two summaries leaves only the newer in recall.
- **Risk:** The overview's 4,000-character bound with three sessions. → **Mitigation:** clip each session line to about 250 characters; the existing bound tests must still pass.
- **Risk:** Commit times vs session spans (time zones, rebased commits). → **Mitigation:** compare normalized UTC strings as the store already does; document that the link is by time.

## Assumptions

- Nothing in this session runs aidb against the user's real per-user database: the schema bump would make the installed aidb (hooks, MCP server) refuse it. Manual runs use `--db` in the session scratch folder.
- gps steps carry the gps session name, not the Claude session id, so the digest links gps steps by time, like commits.
- No new event kind: digests and recaps are computed from existing events.
- JSON stays at schemaVersion 2 because fields are only added.
