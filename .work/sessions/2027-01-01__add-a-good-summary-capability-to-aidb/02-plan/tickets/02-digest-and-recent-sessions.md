# Ticket 02: digest-and-recent-sessions

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] A `Store` function gives a session's digest: the number of commits whose time is between the session's start and its end (or now while open), the titles of decisions recorded with the session id, notes opened, corrections (resolved, replaced, withdrawn), and the gps sessions whose steps fall in that span with their latest phase; rendered as one line such as `3 commits; decided: Use WAL mode; opened problem: Slow start; gps: dark-mode → ship`.
- [ ] A session without commits or records has an empty digest (no counts, no titles); its text rendering is `no recorded activity`, and that is what the overview line shows.
- [ ] Digest tests: `recap/session with commits and records`, `recap/open session`, `recap/session with a summary` (a session with a summary shows the summary, not the digest).
- [ ] The overview's "Last session" section becomes "Recent sessions": the 3 latest sessions (by end, else start), each with its summary or else its digest, clipped to about 250 characters; the overview stays within 4,000 characters: `overview/session without summary`, and `overview/empty project` still passes.
- [ ] Overview JSON gains `recentSessions`: `[{session, at, summary, digest}]`, where `at` is the session's end, else its start, `summary` is the complete text or null, and `digest` is the digest's text rendering (a string); `lastSession` is unchanged; `command-line/overview as JSON` still passes and checks the new field; docs/json.md documents it.

**Files to Touch:**
- `src/digest.rs`
- `src/lib.rs`
- `src/overview.rs`
- `docs/json.md`
- `tests/store.rs`
- `tests/cli.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings
```

Expected:
All tests pass, with the new tests tracing the five scenarios named above, and no clippy warnings.

**Notes:**

The digest is never stored: no event kind, no table. Commits have no session id, so link them by time (`entry.at` of kind `commit` between `session.started_at` and `coalesce(ended_at, now)`). gps step entries (kind `activity`) carry the gps session name in `session`, not the Claude session id, so link them by time too. Keep the digest as data (counts and title lists) plus a text renderer, because ticket 3 reuses both. Decisions, notes and corrections are linked by `entry.session` / `event.session` = the Claude session id.
