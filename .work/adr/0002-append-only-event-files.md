# Commit event files that git merges by itself

_ADR 0002, recorded 2026-12-29 (session 2026-12-29__per-file-event-log)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

Status: supersedes [0001](0001-committed-sqlite-with-merge-driver.md), before it was released.

The committed SQLite file needed a merge driver in every clone, and GitHub showed a conflict whenever two branches had both recorded. We commit JSON Lines event files in `.work/aidb/events/` instead and never add to a file that is in HEAD, so branches only add files and git merges them by itself, squash merges included; the cost is a growing number of files, and a possible plain conflict when a purge or a compaction touches a file that another branch purged.
