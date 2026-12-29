# Commit the repo database and merge it with a git driver

_ADR 0001, recorded 2026-12-29 (session 2026-12-29__gps-spec-events)._

Status: superseded by [0002](0002-append-only-event-files.md).

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

A repo that shares its memory needs branches to merge it. We commit a SQLite file of authored events in `.work/aidb/` and merge it with `aidb merge`, rather than committing text files that git merges by itself; the cost is a driver set up in every clone and conflicts shown on GitHub.
