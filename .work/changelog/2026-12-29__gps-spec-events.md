---
bump: major
floor: major
---
- **Breaking:** every id in the command line, the MCP tools and `--json` output is now a string, and `--json` output has `schemaVersion` 2.
- A project can keep its memory in its repository: `aidb init --repo` creates `.work/aidb/aidb.db`, which you commit, and copies the project's decisions, notes and corrections into it.
- `git merge` and `git rebase` keep the events of both branches of that file, through `aidb merge`. A purge wins over an older copy.
- `aidb gps record` stores a step of a gps session and the design of the session as a decision. The overview lists unfinished sessions.
- `aidb gps import` reads the sessions already in `.work/sessions/`, and `aidb init --repo` runs it.
- The per-user database is upgraded on first use, after a copy of it is made next to it. An older aidb no longer opens it.
- Recording warns when a text that will be committed names your checkout or home folder.
- New databases can be opened by several sessions at once.
