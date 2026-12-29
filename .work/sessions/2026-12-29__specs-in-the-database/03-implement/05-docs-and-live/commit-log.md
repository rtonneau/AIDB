# Ticket 05: docs-and-live

**Status:** ✅ Done

## Local Test Result

The Verification Step command of the ticket, run in full: exit 0. 182 tests pass (12 unit, 30 cli, 33 gps, 65 shared, 25 specs, 17 store), no clippy warning, no formatting difference, the release build had nothing to rebuild, and the live script ends with "All checks passed". Output: `.scratch/tests/2026-12-29__specs-in-the-database/evidence/05-verification.txt`, the live run alone in `evidence/05-live.txt`. After that run only `docs/gps.md` changed (two sentences moved or removed).

Lines of the live run (script `05-live.js`):

- `the aidb of the PATH is 0.4.0`
- Per-user database: `Requirements: 40 added ... Capabilities: 13 added`, `every requirement in force`, `The specs were already stored`, `Requirements: 0 added, 1 changed, 0 removed`, versions of "Recording a step": one `replaced`, one `in force` with session `2026-12-29__specs-in-the-database`; recall by spec file shows steps, decisions and requirements; `Specs in force: capabilities 13, requirements 40`.
- Repo database: format 1 before the first send and 2 after it, second send stores nothing, two versions of the changed requirement, `git status --porcelain: ""`, 0.4.0: `format has version 2, which needs a newer aidb`; after `git revert` of the specs commit format is 1; 0.4.0 still says `the database has version 4, which needs a newer aidb` until `local.db*` is deleted, then opens it; no specs are left.
- Upgrade, this repository: 120 entries, the same apart from paths, `aidb.db.v3.bak` holds the old ones, paths changed only on 12 steps, all 12 of 83 steps that change a capability have their Spec link.
- Upgrade, grognon: 471 entries, the same, `aidb.db.v3.bak` written; none of its 295 steps changes a capability, so no Spec link is expected there.

## Review Notes

Parent, before implementation: base `481d6a6f0d5a8d3308c7fd21dcb095dcf5b9116f` on `feat/specs-in-the-database`. Pre-existing changes are gps's own session files only. Mode: delegate, requested model sonnet (hint medium), effort medium. The release build `target/release/aidb.exe` was built by the parent from the tree of ticket 4 and prints `aidb 0.4.0` (the version is set by the release); the aidb of the PATH is the released 0.4.0. Another agent runs a live script of grill-plan-ship that uses this release build at the same time: change no source file, so that `cargo build --release` has nothing to rebuild.

Parent, behaviour that tickets 1 to 4 decided and that `docs/gps.md` must state (read the commit logs of tickets 1 to 4 for the details, and check each against the code before writing it):

- Purge: a purged requirement text does not come back, also after another text was stored in between; while the spec file still holds a purged text, that requirement has no version in force; the same text sent under another requirement name is stored again. This is stricter than the wording of the first criterion ("until its text changes in the spec file"): document what the code does.
- A capability whose title and purpose were purged and that still has requirements in force is listed by `aidb gps specs` with `[purged]` (empty in JSON). Known limit: in a repo database, merging a branch that removed a capability with one that added a requirement to it shows the same until the next send.
- Known limit: `aidb init --repo` after a project changed its identity (two projects that became one) can copy an unpurged earlier copy of a purged version: purge each stored copy of a version before `init --repo`.
- `aidb init --repo` prints the number of requirement versions it copied.
- `aidb gps record-specs` reports the local folder it read; a failed write of an event file leaves the repo database at format 2.
- Hand corrections of requirement and capability entries are refused.
- The upgrade writes `aidb.db.v3.bak` for a per-user database only; a repo database stays at format 1 until specs are first stored.

Implementer: the docs of criteria 1 to 3 are written in `docs/gps.md`, `docs/json.md` and `README.md`; criteria 4 to 8 are covered by `05-live.js` and its evidence. Every `aidb` call of the script goes through one function that asserts `AIDB_PATH` is an `aidb.db` under its scratch folder. No source file was changed; grill-plan-ship and grognon were only read and cloned.

Where the docs state what the code does rather than the wording of a note:

- Purge: as the parent's note says. The rename limit after a purge, recorded in the log of ticket 1, is not documented: ticket 2 closed it (`take_renamed` skips a rename whose old name is in use).
- Found in the live run, not changed: a repo database whose `local.db` was opened by this build (schema 4) is refused by aidb 0.4.0 with "needs a newer aidb", also at format 1 and also after the specs commits are reverted. Deleting the git-ignored `local.db*` puts it right; `docs/gps.md` says so. A fresh clone without specs stays readable by 0.4.0. Whether "a repository without stored requirements stays readable by aidb 0.4.0" (grill) has to hold for such a checkout too is for the parent.

Parent, acceptance: the Verification Step run again by the parent passes (182 tests, clippy and fmt clean, the release build has nothing to rebuild, the live script ends with "All checks passed"; the parent's run is in the scratch `evidence/05-parent-run.txt`). The parent read the whole diff of `docs/gps.md` and `README.md` against the criteria and against the notes above: each point is there. No independent reviewer: the ticket changes documentation only, no source file, and the verification was seen passing.

Finding of the implementer, decided by the parent: once this build opened the `local.db` of a repo database, aidb 0.4.0 refuses that checkout, also at format 1. **Accepted as documented, no code change.** The grill's sentence "a repository without stored requirements stays readable by aidb 0.4.0" holds for what git tracks and for every other clone; `local.db` is git-ignored and made again, and going back to aidb 0.4.0 in the same checkout means deleting it (the start and end times of sessions are lost), like going back in the per-user database means restoring the copy. `docs/gps.md` says so. Reported to the user at the end of the session.

## Blockers / Challenges

None that blocks. See the note on `local.db` above.

## Commits

- 04ff45e docs: document gps record-specs, gps specs, Spec links and the upgrade (ticket 05)

## Time Spent

11m (ticket-start.js to ticket-complete.js)
