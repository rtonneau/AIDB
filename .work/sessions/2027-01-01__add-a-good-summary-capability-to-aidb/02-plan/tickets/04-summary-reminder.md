# Ticket 04: summary-reminder

**Model:** fast
**Effort:** medium

**Acceptance Criteria:**
- [ ] On a commit (PostToolUse that added a commit), a reminder is given when the session recorded no `session_summary` and was not reminded in the last 10 minutes, even if a decision, note or correction was recorded in that time: `session-hooks/commit without summary`.
- [ ] That reminder asks for a session_summary of what changed and what is left, and asks for decisions only when none were recorded in the last 10 minutes.
- [ ] Prompt reminders and the existing scenarios (`session-hooks/young session`, `session-hooks/command that made no commit`) are unchanged.

**Files to Touch:**
- `src/reminder.rs`
- `src/hook.rs`
- `tests/store.rs`
- `tests/cli.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings
```

Expected:
All tests pass, including a test tracing `session-hooks/commit without summary`, and no clippy warnings.

**Notes:**

`reminder_due` currently returns a bool; return which reminder is due (none, decision, summary, or both) so `hook.rs` picks the text. The reminder row per session still throttles both kinds.
