# Ticket 03: project-and-gps-specs

**Status:** ✅ Done

## Local Test Result

`cargo test`, with the test binaries run side by side: 12 unit, 40 cli, 35 gps, 65 shared, 25 specs and 24 store tests passed, none failed. `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` report nothing. 154 of the 155 scenarios, with the 33 new ones, have a marker, and the last one is a trace gap.

## Review Notes

Base 597af8f6d572de054e5ebfe42eb95f1268e2b6c5, with no changes of others in the working tree. Read each marked test against the WHEN and THEN of its scenario. Extended three tests (the overview is marked as records, undo keeps the history, a link of one session leaves out only that session) and added four. project-connection/home folder is a trace gap: its test checks nothing on Windows. In src only comments with markers were added. No independent review: only tests change and the verification passed.

## Blockers / Challenges

None.

## Commits

- 42e66eb test: trace the specs of the project and gps (ticket 03)

## Time Spent

2m (ticket-start.js to ticket-complete.js)
