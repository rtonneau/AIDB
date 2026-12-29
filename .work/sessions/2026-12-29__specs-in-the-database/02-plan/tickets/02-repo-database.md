# Ticket 02: repo-database

**Model:** heavy
**Effort:** xhigh

**Acceptance Criteria:**
- [ ] In a repo database `aidb gps record-specs` stores Requirement versions, their replacements and withdrawals in the event files, under the rules that hold for other events: two sends with no commit between them are in the same event file (`shared-database/uncommitted file`), and a send after that file was committed is in a new one and the committed one is unchanged (`shared-database/committed file`).
- [ ] `.work/aidb/format` is raised from 1 to 2 before the first requirement line is written. A repo database without requirements keeps format 1 and stays as it is. This aidb reads formats 1 and 2 and refuses 3 with the existing "needs a newer aidb" message (`shared-database/requirements raise the format version`).
- [ ] The lines of one send are written to the event file together, after the whole input was checked and compared. A send that fails before that leaves the event files and `format` as they were.
- [ ] `aidb init --repo` in a project whose per-user database holds requirement versions copies them, with their links to the versions they replace, and writes format 2; the originals stay (`shared-database/opt in`).
- [ ] A fresh clone that has only the committed files shows the same requirements in force, replaced and withdrawn as the clone that stored them (`shared-database/fresh clone`).
- [ ] The views `requirements` and `specs` exist in a new and in an upgraded repo database, and show the ids that people see there, as `history` and `decisions` do.
- [ ] Two branches that stored the same version of a requirement hold it once after a merge (`gps-activity/specs stored on two branches`).
- [ ] Two branches that stored different versions of one requirement leave both after a merge; the next `record-specs` leaves exactly one version of that requirement in force, the same one in every clone (`gps-activity/changed on two branches`).
- [ ] `aidb compact` works on event files that hold requirement versions. `aidb purge` purges a version in its event file; the same text sent again is not stored again, and a changed text is stored as a new version.
- [ ] No event line that aidb writes for a requirement holds the checkout path, the home folder or the project key, and a requirement text that mentions a local folder is kept and reported (`shared-database/nothing local published`).
- [ ] These hold as before, and their tests pass unchanged: `shared-database/commits stay local`, `shared-database/repo without opting in`, `shared-database/unreadable line`.
- [ ] Each scenario named above is marked in a test with `// scenario: <capability>/<scenario>`.

**Files to Touch:**
- `src/shared.rs`
- `src/local.sql`
- `src/specs.rs`
- `src/init.rs`
- `tests/shared.rs`
- `tests/specs.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && for s in "shared-database/uncommitted file" "shared-database/committed file" "shared-database/requirements raise the format version" "shared-database/opt in" "shared-database/fresh clone" "shared-database/nothing local published" "shared-database/commits stay local" "shared-database/repo without opting in" "shared-database/unreadable line" "gps-activity/specs stored on two branches" "gps-activity/changed on two branches"; do grep -rqF "scenario: $s" tests src || echo "no marker: $s"; done
```

Expected:
All tests pass, with no clippy warning and no formatting difference, and no "no marker" line is printed.

**Notes:**

`Line::parse` in `src/shared.rs` lists the event kinds that event files keep, and `check_format` reads the format version; `VERSION` is 1 today. `Repo::publish` saves the event file once per event, before the SQLite transaction commits: a send of 13 capabilities would read the log and call git about 50 times and could leave half of itself behind, so write its lines in one `push` and `save`, as `shared::add` does. Say in a comment why the format is raised only with the first requirement (repositories without specs stay readable by aidb 0.4.0). `src/local.sql` makes `history` and `decisions` again with stable ids; the two new views need the same. `Log::redact` redacts every line that shares the id of a purged line, which is what keeps a purged version from coming back. The tests of merges in `tests/shared.rs` show how two branches are simulated. When a requirement has two versions in force after a merge, one becomes the version that the others are replaced by, chosen so that every clone picks the same.
