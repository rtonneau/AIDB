# Session: per-file-event-log

**Date:** 2026-12-29T13:06:48.270Z
**Status:** Grill phase complete
**Size:** High-risk

## Problem Statement

A project's committed memory is one SQLite file, so two branches that both record change the same binary file. It takes a merge driver set up in every clone to combine them, GitHub does not run it, and pull requests show conflicts. Replace the file with event files that git merges by itself.

## Context & Constraints

- **Current behavior:** `.work/aidb/aidb.db` is tracked and holds the authored events (`src/shared.rs`, `src/shared.sql`). `aidb merge` is git's merge driver for it. The git-ignored `local.db` holds a copy of those events and the state derived from them, and serves every query.
- **Pain point:** Conflicts on GitHub, a driver to set up per clone, and recovery steps when a merge was committed with one side.
- **Dependencies:** Keep stable eight-character ids, purge (also winning over older copies and reaching corrections), secret hiding, no local paths or project key in committed data, replay order that respects links between events, `local.db` as a rebuildable cache, the per-user database unchanged.
- **Tech stack:** Rust, rusqlite, serde_json, git.

## Success Metrics

- Two branches that each recorded merge with plain git (merge, rebase and squash merge) with no conflict, no driver and no `.gitattributes` merge setting, and aidb then shows every event once.
- A fresh clone shows all authored events without any setup.
- aidb never changes an event file that is in `HEAD`, except to purge or compact.
- A purge removes the text from every event file, and a correction arriving later from another branch is redacted on the next use.
- `aidb compact` on the default branch leaves one event file with the same events.

## Architecture & Approach

- aidb writes authored events as JSON Lines, one event per line, to `.work/aidb/events/<8 random characters>.jsonl`. It appends to a file only while that file is not in `HEAD`, then starts another. Files are replaced atomically.
- A tracked `.work/aidb/format` file holds the format version. Its presence marks a repo database, also with no events yet, and an older aidb refuses a newer version.
- `local.db` reads all event files and serves every query. It is refreshed when their content changes.
- Events replay by recorded time, but never before an event they name.
- The same id in more than one file counts once; a purged copy wins, otherwise the choice is deterministic across clones.
- A line that cannot be read, including a git conflict marker, stops aidb with the file and line.
- A purge rewrites every file that holds the event or a correction of it.
- `aidb compact` refuses off the default branch or when event files have uncommitted changes. It writes one file with all events, deletes the others and leaves the commit to the user.
- `aidb.db`, `src/shared.sql`'s committed schema, `aidb merge` and the merge driver setup are removed. `init --repo` creates the format file and writes no merge setting; `.gitattributes` keeps the event files' line endings as written.

## Assumptions & Trade-offs

- The repo database is unreleased and no checkout with an `aidb.db` was found, so there is no migration.
- The number of files grows with commits; `compact` is the manual remedy and nothing runs it automatically.
- Two branches that purge different events of one file, or a compaction against a branch that purged, give an ordinary git conflict. There is no resolver. For a modify/delete conflict with a compaction, keeping the purged file is safe: the duplicates collapse and the purge wins.
- A purge still cannot remove text from git history.

## Open Questions

None.

## Notes

- ADR 0002 supersedes ADR 0001.
- README ("Merge branches", "Leave it", what is published), `src/guide.md` if it mentions the file, and the unreleased changelog fragment `.work/changelog/2026-12-29__gps-spec-events.md` describe the old design and must change.
