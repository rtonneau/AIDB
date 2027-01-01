# Changelog

All notable changes to this project. Versions follow [semantic versioning](https://semver.org/).

## 0.6.0 (2027-01-01)

- New `aidb recap [--since] [--until] [--json]` and MCP tool `recap`: what happened since the last session ended (or in a given range), session by session, with decisions, notes, gps sessions and commits.
- A session without a written summary now shows a digest worked out from its commits and records.
- The overview shows the three most recent sessions (summary or digest) instead of only the last summary; its JSON gains `recentSessions`.
- `aidb recall` finds session summaries (the latest of each session); recall JSON entries gain a `session` field.
- After a commit, Claude is reminded to record a session summary when none was recorded in the last 10 minutes.
- The database format is now version 5: existing databases are rebuilt once on first use (a backup is kept), and older aidb versions cannot open them afterwards.

## 0.5.0 (2026-12-29)

- `aidb gps record-specs` stores the living specs of a project (`.work/specs/<capability>/spec.md`): one version for each text a requirement had, and one for each title and purpose of a capability. The spec files stay the original; sending the same specs again stores nothing.
- `aidb gps specs` lists the capabilities in force, and `aidb gps specs <capability>` shows one with its requirements and the session that stored each. Both accept `--json`.
- `recall` finds requirements and lists them in a group of their own. `aidb recall --path .work/specs/<capability>/spec.md` shows the gps steps and decisions that changed a capability next to its requirements.
- A gps step that names a capability is linked to its spec file, also for steps stored before this version.
- The overview has one line with the number of capabilities and requirements in force.
- The per-user database is upgraded on first use, after a copy of it is made next to it (`aidb.db.v3.bak`). An older aidb no longer opens it.
- A repo database keeps requirement versions in its event files. Storing the first one raises `.work/aidb/format` to 2, and an older aidb then refuses the database and says a newer aidb is needed. An older aidb also no longer opens a `local.db` that this version has opened: delete that git-ignored file to go back.
- A purged requirement text is not stored again while the spec file still holds it, and requirement versions cannot be corrected by hand: change the spec file and send the specs.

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
