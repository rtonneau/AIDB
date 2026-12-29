# Implementation Plan

**Session:** per-file-event-log
**Date:** 2026-12-29T13:14:08.125Z

## Strategy

Swap the committed storage first, in one reviewable change, because the merge driver cannot work with the new files and the old ones cannot work without it. Then add compaction on top, then bring the docs in line.

## Tickets Overview

- **Ticket 1:** Store the repo database as event files that git merges by itself, and remove `aidb.db`, `aidb merge` and the driver.
- **Ticket 2:** Add `aidb compact`.
- **Ticket 3:** Update README, docs and the unreleased changelog fragment.

## Sequencing Rationale

Compaction reads and writes what ticket 1 defines. Docs describe the finished behavior.

## Risks & Mitigation

- **Risk:** Replay order differs between clones or changes after compaction. → **Mitigation:** One ordering function, tested across files, with equal timestamps and links between files.
- **Risk:** A purge leaves text behind in one of several files or in a temporary file. → **Mitigation:** Tests search every file under `.work/aidb/` for the purged text.
- **Risk:** Events are added to a file that another branch brought in. → **Mitigation:** aidb only reuses the file that `local.db` says it created.

## Assumptions

- No `aidb.db` needs migrating.
- git is available wherever a repo database is used.
