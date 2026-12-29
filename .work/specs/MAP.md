# Spec map

Date: 2026-12-30
Commit: 01f1dc47bc6ad93aeddf1c0017ec8d1b3915c949
Direction: none

| Slug | Status | Strength | Purpose | Files | Requirements | Gap | Next |
| --- | --- | --- | --- | --- | --- | --- | --- |
| claude-tools | specced | Strong | Let Claude Code record and search during a session over MCP. | src/mcp.rs, src/store.rs, tests/cli.rs | 3 |  |  |
| decisions-and-notes | specced | Strong | Record what was decided and why, what was found, and how these change over time. | src/event.rs, src/store.rs, src/report.rs, tests/store.rs, tests/specs.rs | 5 |  |  |
| event-log | specced | Strong | Keep every project's history as events that are never edited, and derive the current state from them. | src/store.rs, src/event.rs, src/schema.sql, src/main.rs, tests/store.rs, tests/gps.rs | 7 |  |  |
| file-links | specced | Strong | Find what was decided about a file or folder, also after git renames it. | src/paths.rs, src/report.rs, tests/cli.rs | 3 |  |  |
| gps-activity | specced | Strong | Keep what gps does during spec-driven development with the project's memory. | src/gps.rs, src/specs.rs, docs/gps.md, tests/gps.rs, tests/specs.rs | 8 |  |  |
| overview | specced | Strong | Give an agent one page about the project at the start of a session. | src/overview.rs, tests/store.rs, tests/cli.rs | 4 |  |  |
| project-connection | specced | Strong | Add AIDB to a project's Claude Code settings and take it out again. | src/init.rs, src/guide.md, tests/cli.rs, tests/shared.rs | 3 |  |  |
| project-identity | specced | Strong | Know which project a folder belongs to and bring in its git history. | src/project.rs, src/store.rs, tests/cli.rs | 3 |  |  |
| recall | specced | Strong | Find past decisions first, then everything else. | src/recall.rs, src/report.rs, tests/store.rs, tests/specs.rs | 4 |  |  |
| secret-filtering | specced | Strong | Keep secrets out of a log that cannot be edited later. | src/secret.rs, src/event.rs, src/gps.rs | 3 |  |  |
| session-hooks | specced | Strong | Record sessions, show the overview and remind Claude to record decisions. | src/hook.rs, src/reminder.rs, tests/cli.rs, tests/store.rs | 2 |  |  |
| command-line | partial | Speculative | Record, search and maintain the memory from a terminal. | src/main.rs, src/report.rs, docs/json.md, tests/cli.rs | 4 | The command line takes an id with or without a leading #, as the tools do. Only claude-tools says so | `/gps start command-line` |
| shared-database | partial | Speculative | Let a repository carry its own memory in git, so that other clones and branches share it. | src/shared.rs, src/local.sql, tests/shared.rs | 7 | Compact is also refused when one file would show another history or when git ignores new event files, and the local file of a repo database is refused as a per-user database | `/gps start shared-database` |
