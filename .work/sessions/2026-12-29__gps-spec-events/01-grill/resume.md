# Session: gps-spec-events

**Date:** 2026-12-29T09:06:41.974Z
**Status:** Grill phase complete
**Size:** High-risk

## Problem Statement

What gps does during spec-driven development (designs, requirement changes, tickets, pull requests) is not in AIDB, so it can't be recalled with the project's decisions, and AIDB's memory is not shared with other clones of a repo.

## Context & Constraints

- **Current behavior:** one per-user database. gps keeps a timeline, designs and spec deltas in `.work/sessions/`.
- **Pain point:** nothing connects the two.
- **Dependencies:** repos that don't opt in work as today. Events are never edited except by purge. The gps changes belong to the grill-plan-ship repo.
- **Tech stack:** Rust 2024, rusqlite (bundled SQLite), clap, serde; git.

## Success Metrics

- `aidb init --repo` gives a repo its own database in `.work/aidb/`, holding this project's authored events, including those copied from the per-user database.
- Two branches that each recorded can be merged locally with no lost and no duplicated event.
- gps activity sent with `aidb gps record` or read with `aidb gps import` is stored once and found by recall.
- Repos without `--repo` behave as before, and `cargo test` passes.

## Architecture & Approach

`.work/aidb/aidb.db` is committed and holds only authored events: decisions, notes, corrections, summaries and gps activity. `.work/aidb/local.db` is git-ignored and holds commits, session start and end times and the search index; it is rebuilt from the committed file and git. `aidb merge %O %A %B` is a git merge driver that unites the events of both sides, and a purged event wins over the unpurged one. `init --repo` writes `.gitattributes` and configures the driver.

Events in a repo database have short stable ids such as `k3f9a2qd`. In `--json` output every `id` is a string and `schemaVersion` becomes 2.

`aidb gps record` reads one JSON object on standard input per gps step (session, event, time, details, design, spec changes). `aidb gps import` reads `.work/sessions/`. Both derive the same identity for a step. An approved Standard or High-risk design becomes one decision; small work does not. Recall finds all activity; the overview lists unfinished gps sessions and leaves ticket steps out of its latest events.

## Assumptions & Trade-offs

A committed SQLite file needs the driver set up in every clone, grows the repository with each committed change, and shows as a conflict on GitHub until main is merged in locally (ADR 0001). Purged text stays in git history. Rollback: the per-user database is copied before its schema upgrade, because an older aidb refuses the upgraded one. Not included: the gps changes, Codex setup, linking decisions to the files a ticket touched.

## Open Questions

None.

## Notes

The user chose: push by an explicit record command per step, everything into the repo database, an import for backfill, and event files that ride along with gps and user commits rather than commits made by aidb.
