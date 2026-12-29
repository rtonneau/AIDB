# Ticket 05: docs-and-live

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `docs/gps.md` documents `aidb gps record-specs` (the input with an example and a field table, what is stored, when a version is replaced or withdrawn, renames, that a purged version does not come back until its text changes in the spec file, that requirement versions are not corrected by hand), `aidb gps specs`, the Spec link of steps, and that `aidb gps import` does not read `.work/specs/`.
- [ ] `docs/gps.md` says what the upgrade does: the copy `aidb.db.v3.bak` and how to go back, and format 2 of a repo database with how to go back (revert the commits that added those event lines).
- [ ] `docs/json.md` documents the JSON of `aidb gps specs`, the `requirements` list of recall with the kinds `requirement` and `capability`, and the `specs` field of the overview, and its first line names `gps specs`. `README.md` names the two commands, the two views, the commands that accept `--json`, and requirement versions in what a repo database publishes and what `init --repo` copies.
- [ ] A script in `.scratch/tests/2026-12-29__specs-in-the-database/` runs the release build by its path, with `AIDB_PATH` set to a file named `aidb.db` in a folder of its own there for each case, on scratch clones, and writes its output to `evidence/05-live.txt` there. It takes the folder of the grill-plan-ship checkout as an argument and uses its `skills/gps/scripts/lib/spec.js` to turn the `.work/specs/*/spec.md` files into the input. It stops unless the `aidb` on the PATH reports 0.4.0.
- [ ] The evidence shows, for the per-user database and a scratch clone of this repository: the 13 capabilities loaded with every requirement in force; a second send that stores nothing; one requirement changed in the clone and sent with a session, giving one version in force with that session and one replaced; `recall --path .work/specs/<capability>/spec.md` with the default limit showing a step and the requirements; `gps specs` and `gps specs <capability>`; the overview line.
- [ ] The evidence shows, for a repo database (`aidb init --repo` in a second scratch clone, with an empty database): format 1 before the first send and 2 after it, a second send that stores nothing, one requirement changed and sent giving two versions, a clean `git status` after the event files are committed, and the aidb 0.4.0 of the PATH refusing the database with "needs a newer aidb".
- [ ] The evidence shows the upgrade on a history stored by aidb 0.4.0: the sessions of the clone of this repository, and those of a scratch clone of grognon, are imported with the aidb 0.4.0 of the PATH into scratch databases; this build then opens each, `aidb.db.v3.bak` is written, the entries are the same before and after apart from the new paths, and a step that changed a capability has its Spec link.
- [ ] Nothing is installed, and no command runs without `AIDB_PATH` pointing into `.scratch/`.

**Files to Touch:**
- `docs/gps.md`
- `docs/json.md`
- `README.md`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && cargo build --release && node .scratch/tests/2026-12-29__specs-in-the-database/05-live.js "$DEV_DIR/AICODE/grill-plan-ship" "$DEV_DIR/RUST/grognon"
```

Expected:
All tests pass, with no clippy warning and no formatting difference; the script ends with "All checks passed" and `evidence/05-live.txt` holds the output.

**Notes:**

`.scratch/` is git-ignored, so the script and its evidence are not committed: quote the lines that matter in the commit log. The grill-plan-ship checkout may be on any branch; `lib/spec.js` exports `parseSpec` and `renderSpec`. grognon is a gps project with sessions and no `.work/specs/`: clone it with `git clone` into scratch and never change the original. Read `DEV_DIR` from the environment and stop if it is unset; never write its value into a tracked file. Write the docs in the plain style of the existing pages.
