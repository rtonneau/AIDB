# Session: specs in the database

**Date:** 2026-12-29T20:02:38.457Z
**Status:** Grill phase complete
**Size:** High-risk

## Problem Statement

A gps session is not linked to the specs it changes: a gps step holds only the names of the capability and its requirements in its text, with no path, so `aidb recall --path .work/specs/<capability>/spec.md` finds nothing. The specs themselves are not in the database at all: the text of a requirement, its history and which session made each version are only in the markdown files and in git.

## Context & Constraints

- **Current behavior:** `aidb gps record` stores a step with `spec` changes as names (added, modified, removed, renamed) and with empty `paths`. `aidb gps import` does the same from `.work/sessions/`. Nothing reads or stores `.work/specs/<capability>/spec.md`.
- **Pain point:** No lookup from a spec file to the sessions and decisions behind it, and no requirement text, status or history in the database or its SQL views.
- **Dependencies:** The md files in `.work/specs/` stay the original (ADR 0003): aidb never writes or parses them, and gps sends them. Event files are append-only and committed (ADR 0002), so steps already stored cannot be rewritten: their link must be worked out from what they hold. `aidb gps record` (schemaVersion 1) stays as it is. An older aidb must refuse what it cannot read with a clear message. Secrets are hidden as for everything aidb records.
- **Tech stack:** Rust 2024 (clap, rusqlite with bundled SQLite and fts5, serde_json, jiff). Events are JSON, state is derived by `apply` in `src/store.rs`, repo databases keep event files through `src/shared.rs`, gps input is read in `src/gps.rs`.

## Success Metrics

- `aidb recall --path .work/specs/<capability>/spec.md` finds the gps steps that changed that capability, also the steps stored before this change, and the requirement versions of that capability.
- `aidb gps record-specs` given the full living specs makes the stored requirements equal to them and stores only what differs; a second run with the same input stores nothing.
- A changed requirement keeps its earlier version as replaced, a removed one stays as withdrawn, and each version names the gps session given with the input.
- `aidb gps specs` lists the capabilities and `aidb gps specs <capability>` shows its requirements in force, both also as JSON.
- The per-user database is copied before its upgrade, and an aidb 0.4.0 refuses a repo database that holds requirements with "needs a newer aidb".
- `cargo test` passes, and a live run on a scratch copy of this repository (13 capabilities, 40 requirements, repo database) loads the specs, changes one requirement and shows its two versions.

## Architecture & Approach

Each requirement of a living spec becomes an entry of the new kind `requirement` (a Requirement version): title `<capability>: <name>`, body the requirement's text with its scenarios as markdown, topic the capability, path `.work/specs/<capability>/spec.md`, session the gps session given with the input. Its status works like a decision's: `in force`, `replaced` by a newer version, or `withdrawn` when it is removed from the spec. Each capability's title and purpose is stored the same way. This reuses the event log, corrections, recall, purge and secret filtering, so requirements need no table of their own.

`aidb gps record-specs` reads one JSON object from standard input: `schemaVersion`, an optional `session` and `at`, and `specs`, the full set of living specs, each with `capability`, `title`, `purpose`, `requirements` (`name`, `text`) and optional `renamed` (`from`, `to`). It compares them with what is stored for the project and, in one transaction, stores only what differs: a new version for a new or changed requirement (replacing the one in force), a withdrawal for a requirement or capability that is no longer sent, and a new name that replaces the old one for a rename. Invalid input stores nothing. Versions have derived ids, so the same version stored on two branches is there once after a merge; two branches that changed one requirement differently leave two versions, and the next send leaves one in force.

The Spec link of a step is worked out from the capabilities in its `spec` changes when its entry is made, so a rebuild gives it to steps that are already stored. The design decision recorded with such a step gets the same paths from then on.

`aidb gps specs [capability] [--json]` reads them back. The views `requirements` and `specs` serve SQL clients. The overview shows one line with the counts and leaves requirement entries out of its lists.

Failure and rollback: the per-user database is copied to `aidb.db.v3.bak` before the schema upgrade, and going back means restoring that copy. In a repo database the first stored requirement raises `.work/aidb/format` to 2, so an older aidb refuses it with "needs a newer aidb"; a repository without stored requirements stays readable by aidb 0.4.0. Going back there means reverting the commits that added those event lines.

## Assumptions & Trade-offs

- The database copy can be behind the files after a hand edit or a merge, until gps sends the specs again (ADR 0003). gps sends them at session start, at finish, at `spec baseline` and when the link is turned on; that is the gps session that follows this one.
- In the per-user database a version stored from a branch that is never merged is put right by the next send from another branch, at the cost of extra versions in the history.
- A rename that the input does not name is stored as a removal and an addition.
- The requirement text is kept as markdown: aidb does not know scenarios, so there is no entry per scenario.
- Not done: writing md files from the database, reading md files in `aidb gps import`, an MCP tool for specs, and the spec map, report and trace gaps.
- The design decisions that are already stored get no Spec link; their step has it.

## Open Questions

None.

## Notes

- Decided with the user: the md files are the original; one entry per requirement; gps sends the full specs; recall plus a specs command and SQL views.
- The command names `gps record-specs` and `gps specs` were shown in the design approval.
- The new build is not installed on the PATH during this session: the session hooks would upgrade the user's real database with unmerged code. Live checks use the built binary by path and a scratch `AIDB_PATH`.
- Release as 0.5.0 at the next `/gps release`.
