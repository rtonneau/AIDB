# Ticket 01: string-ids

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` passed after the parent's fixes: 9 unit, 30 cli, 17 store tests (.scratch/tests/2026-12-29__gps-spec-events/01-verify.log).

## Review Notes

Base 2370202de8053d0f803a6888c3de0a23e71c9858. Implemented by a delegated sonnet agent; the parent read the source diff. Independent review (sonnet) of the diff against base: no P0-P2. One P3 (the flaky-test fix also loosened the file-name query's check) accepted and fixed. Gaps left: MCP `correct` with text ids is tested only for replace; the busy path in `use_wal` is covered only by the concurrent-writers test. Actionable findings unresolved: none.

## Blockers / Challenges

The implementer found `sessions_can_write_at_the_same_time` failing with `database is locked` on unchanged HEAD: SQLite does not wait for a lock while switching a new database to WAL. The parent added a retry (`use_wal` in src/store.rs) and fixed a flaky test in tests/cli.rs.

## Commits

- 39c4b8d feat!: ids are strings in the interface, and new databases open safely at once (ticket 01)

## Time Spent

8m (ticket-start.js to ticket-complete.js)
