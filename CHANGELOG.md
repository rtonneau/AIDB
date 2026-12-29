# Changelog

All notable changes to this project. Versions follow [semantic versioning](https://semver.org/).

## 0.4.0 (2026-12-29)

- `record`, `recall`, `sync` and `overview` accept `--json` and print one JSON object for scripts. The format is versioned and described in `docs/json.md`.
- **Breaking:** every id in the command line, the MCP tools and `--json` output is now a string, and `--json` output has `schemaVersion` 2.
- A project can keep its memory in its repository: `aidb init --repo` creates event files in `.work/aidb/events/`, which you commit, and copies the project's decisions, notes and corrections into them.
- Branches only add event files, so `git merge`, `git rebase` and squash merges keep the events of all of them, with no setup. A purge wins over an older copy.
- `aidb compact` combines the event files into one on the default branch.
- `aidb gps record` stores a step of a gps session and the design of the session as a decision. The overview lists unfinished sessions.
- `aidb gps import` reads the sessions already in `.work/sessions/`, and `aidb init --repo` runs it.
- The per-user database is upgraded on first use, after a copy of it is made next to it. An older aidb no longer opens it.
- Recording warns when a text that will be committed names your checkout or home folder.
- New databases can be opened by several sessions at once.
- Pull requests of a project that keeps its memory in the repository no longer conflict when several branches recorded something. Only a purge or a compaction can cause a conflict.
