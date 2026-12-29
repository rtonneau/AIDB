# Ticket 03: json-overview

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `command-line/overview as JSON`: `overview --json` prints `{schemaVersion: 1, project, events: {count, first, last}, periods: [{period, events}], lastSession, latest, decisionsInForce, notInForce, open}`
- [ ] `lastSession` is `{at, summary}` or null; `latest` holds the 8 newest entries `{id, at, kind, title}`
- [ ] `decisionsInForce` (`{id, at, title, topic}`), `notInForce` (`{id, at, title, status, replacedBy}`) and `open` (`{id, at, noteType, title}`) are complete and unclipped, newest first
- [ ] `periods` lists every month (one year of history) or year, newest first
- [ ] An empty project gives count 0, null dates and empty lists
- [ ] The text overview and the session-start hook output are unchanged
- [ ] `docs/json.md` describes the shape, and `tests/cli.rs` has a test marked `// scenario: command-line/overview as JSON`
- [ ] Every string is complete (titles over 100 and a summary over 400 characters are tested), and every `at`, `first` and `last` is the stored UTC timestamp
- [ ] `notInForce.replacedBy` is `{id, title}` or null
- [ ] Before the refactoring, a test pins the exact text of a full overview; it still passes afterwards
- [ ] A test shows the JSON lists match the text lists in order, and their lengths match the counts in the text headings
- [ ] The refusal message and its test now count `overview` as accepted

**Files to Touch:**
- `src/main.rs`
- `src/overview.rs`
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

The text overview must stay within `MAX_CHARS`; the JSON has no such bound.
