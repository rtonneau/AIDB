# Implementation Plan

**Session:** aidb must have a migration mechanism when db schema is updated so that a project is not fully rescanned when upgrading aidb
**Date:** 2027-01-01T14:10:07.662Z

## Strategy

First replace the upgrade code in `Store::create_schema` with a migration chain that behaves the same for today's versions (schema 1 to 4 take one legacy step: the added SQL files, then a full rebuild) and offers a targeted replay to future steps. Then make the content hash of the event files stable across Rust versions, so a newer build does not re-copy and rebuild a repo `local.db` on its own. Last, add the safety net: fixture databases of schema 5 and a test that catches a change to `apply()` that has no migration. Nothing raises `SCHEMA_VERSION`.

## Tickets Overview

- **Ticket 1:** A migration chain in `src/store.rs`: ordered steps run in one transaction, a targeted replay helper, a legacy step for schema 1 to 4, roll back and stop on failure, and a developer note on how to add a migration.
- **Ticket 2:** A content hash of the event files that every aidb build computes the same way, so upgrading aidb does not re-copy and rebuild a repo `local.db`; an old hash that still matches is rewritten in place.
- **Ticket 3:** Committed schema-5 fixture databases (per-user and repo `local.db`) with a helper that regenerates them, a test that migrates each fixture and compares it with a rebuild, and the user-facing docs and CHANGELOG fragment.

## Sequencing Rationale

The fixture test in ticket 3 runs through the chain from ticket 1, and opens the repo fixture in a fresh checkout, which only avoids a re-copy once the hash of ticket 2 is stable. The docs describe the finished behavior, so they come last.

## Risks & Mitigation

- **Risk:** the refactor changes how schema 1 to 4 databases upgrade today → **Mitigation:** the existing upgrade tests (`tests/store.rs`, `tests/gps.rs`, `tests/specs.rs`, `tests/shared.rs`, which start from `user_version` 1 to 4) must pass unchanged.
- **Risk:** a wrong content hash skips a refresh that git made necessary → **Mitigation:** the new hash covers the same bytes as today. The existing tests where git brings event files must keep passing. A test shows that changed files still cause a refresh.
- **Risk:** the repo fixture test compares a rebuild with a rebuild, because `refresh()` re-copies → **Mitigation:** the test asserts that opening the fixture did not re-copy: `progress.content` and the event rows are unchanged.
- **Risk:** the comparison fails on a correct migration, or misses a table → **Mitigation:** compare the tables listed from `sqlite_schema`, leaving out `event`, the local bookkeeping, `sqlite_%` and the FTS5 shadow tables. Compare `entry_text` through its rows, and order every table by its key.

## Assumptions

- No schema change is pending, so the chain has no targeted step yet. Its mechanics are checked with steps that the tests inject.
- The fixtures are small (tens of events) and stay in git as binaries.
