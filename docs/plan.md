# AIDB first version: build plan

**Goal:** a local SQLite memory with a permanent event log, a one-page overview and decision recall.

**Design:** https://claude.ai/artifact/E16uAkvibEY8kAwCp2oLB2

**This plan covers build steps 1 to 3 of the design.**

## Constraints

- Events are never edited. `purge` is the only exception, and it removes text only.
- The state is updated in the same transaction as the event, and `rebuild` must reproduce it exactly.
- The overview stays under 4,000 characters and says how much it left out.
- Views `projects`, `history`, `decisions` and `activity` keep their columns between versions.
- No background process, no shell or git-bash dependency.

## Files

| File | Responsibility |
|---|---|
| `src/event.rs` | Event types and validation |
| `src/store.rs` | Schema, append, state, rebuild, purge |
| `src/project.rs` | Project identity and reading git |
| `src/recall.rs` | Search |
| `src/paths.rs` | Files that decisions are about, and where git moved them |
| `src/overview.rs` | One-page overview |
| `src/report.rs` | Answers shared by the command line and the tools |
| `src/hook.rs` | Session start and end, reminders |
| `src/reminder.rs` | When to remind |
| `src/secret.rs` | Keeping secrets out |
| `src/mcp.rs` | Tools for Claude |
| `src/init.rs`, `src/guide.md` | Connecting a project to Claude Code |
| `src/main.rs` | Command line |
| `examples/trial.rs` | The test from the tool trial |

## Tasks

- [x] 1. Event log: append, refuse update and delete, state, `rebuild` identical
- [x] 2. Replacing, correcting and withdrawing decisions; `purge`
- [x] 3. Project identity and commit sync
- [x] 4. Overview and recall
- [x] 5. Command line and outside queries
- [x] 6. Trial at 50, 500 and 5,000 events
- [x] 7. Hooks, tools and `init`, tried with the real Claude Code program
- [x] 8. Reminder to record decisions, and the secrets filter
- [x] 9. Decisions linked to files

## Likely problems, each with a test

1. A project gets a git remote after decisions were recorded: its history must not split.
2. A remote address contains a token: the token must not be stored.
3. Two sessions write at once: both writes must succeed.
4. A search contains quotes, operators or only common words: it must not fail.
5. A purged secret must not remain anywhere in the database files.
6. A file is renamed after a decision about it: the decision must still be found.
