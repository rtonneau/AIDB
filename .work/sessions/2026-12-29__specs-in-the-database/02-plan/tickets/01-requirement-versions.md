# Ticket 01: requirement-versions

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `aidb gps record-specs` reads one JSON object from standard input: `schemaVersion` (1), optional `session` and `at` (RFC 3339, the current time when absent), and `specs`, a list of `{capability, title, purpose, requirements: [{name, text}], renamed: [{from, to}]}` where `renamed` is optional. It prints what it stored, and says when text was hidden (`command-line/specs from standard input`).
- [ ] An unknown field, a missing one, a wrong value, an empty requirement name, a capability name that is not one folder name (empty, `.`, `..`, or with `/` or `\`), or a capability or requirement name given twice stores nothing; the error names the field and the exit code is not zero (`gps-activity/invalid specs`).
- [ ] Sent for a project with nothing stored, each requirement becomes an entry of kind `requirement` in force with title `<capability>: <name>`, its text as body, the capability as topic and the path `.work/specs/<capability>/spec.md`; each capability becomes an entry of kind `capability` in force with title `<capability>: <title>`, its purpose as body, and the same topic and path (`gps-activity/first time`).
- [ ] The same specs sent again store nothing, also when the second input has CRLF line endings or other outer whitespace, and when a text holds a secret that is stored hidden (`gps-activity/nothing changed`).
- [ ] A requirement whose text differs gets a new version in force; the earlier one is `replaced` and names the new one, as a replaced decision does. A changed title or purpose of a capability is handled the same way (`gps-activity/changed requirement`).
- [ ] A stored requirement that is not in what is sent becomes `withdrawn` with a note that says it was removed from the spec; a capability that is not sent is withdrawn with all its requirements. Sending it again later stores it in force as a new version (`gps-activity/removed requirement`).
- [ ] With `renamed`, the version under the new name replaces the one under the old name; without it the old one is withdrawn and the new one added (`gps-activity/renamed requirement`).
- [ ] With `session`, every entry stored by the call has that session; without it they have none (`gps-activity/session known`).
- [ ] All of a call is stored in one transaction: a test makes a later insert fail with a trigger in its database and finds nothing of the call stored.
- [ ] `aidb purge <id> --yes` on a requirement version removes its capability, name and text, and the version is no longer in force. Sending the same text again stores nothing; sending a changed text stores a new version in force (`gps-activity/purged version`).
- [ ] `aidb record amend`, `withdraw` and `replace`, and the MCP correction tool, refuse a requirement or capability entry as they refuse a gps step today.
- [ ] Recall shows requirement and capability entries in a group of their own, "Requirements", after "Decisions" and "Other", with the limit applied to each group; `recall --json` has them in a new list `requirements` and no longer in `others`. They are found by a word of their text and by `--path .work/specs/<capability>/spec.md`; in a path lookup replaced and withdrawn versions come last.
- [ ] The schema version is 4, added by a new SQL file as versions 2 and 3 were; `src/schema.sql` stays as it is. Opening a version 3 per-user database copies it to `aidb.db.v3.bak`, upgrades it and rebuilds its state; its entries are the same before and after. A repo database made by aidb 0.4.0 opens with this build: its local file is upgraded without a copy and shows the same entries.
- [ ] The view `requirements` has the columns `id, at, project, capability, name, text, in_force, status, status_note, replaced_by, session, paths`, one row per requirement version; the view `specs` has `project, capability, title, purpose, requirements`, one row per capability in force with its number of requirements in force. Both exist in a new and in an upgraded per-user database (`event-log/requirements in force`).
- [ ] The decisions view is unchanged; a test that reads it carries the marker of `event-log/decisions in force`.
- [ ] In a repo database the command stores nothing and fails with the existing message that such events are not kept in event files; ticket 2 lifts this. `aidb compact` behaves as before (`command-line/compact from the command line`).
- [ ] Each scenario named above is marked in a test with `// scenario: <capability>/<scenario>`.

**Files to Touch:**
- `src/event.rs`
- `src/specs.rs`
- `src/specs.sql`
- `src/lib.rs`
- `src/store.rs`
- `src/shared.rs`
- `src/recall.rs`
- `src/report.rs`
- `src/main.rs`
- `tests/specs.rs`
- `tests/store.rs`
- `tests/gps.rs`
- `tests/cli.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && for s in "command-line/specs from standard input" "command-line/compact from the command line" "gps-activity/invalid specs" "gps-activity/first time" "gps-activity/nothing changed" "gps-activity/changed requirement" "gps-activity/removed requirement" "gps-activity/renamed requirement" "gps-activity/session known" "gps-activity/purged version" "event-log/requirements in force" "event-log/decisions in force"; do grep -rqF "scenario: $s" tests src || echo "no marker: $s"; done
```

Expected:
All tests pass, with no clippy warning and no formatting difference, and no "no marker" line is printed.

**Notes:**

Design in `01-grill/resume.md`, ADR `.work/adr/0003-spec-files-are-the-original.md`, terms Requirement version and Spec link in `.work/GLOSSARY.md`. Model the event on `Event::Decision` (a `replaces` link, so the relinking of `src/shared.rs` `LINKS` applies in ticket 2) and reuse `Correction` with `Withdraw` and `ReplacedBy` for removals; do not add a table. Give each stored event a derived id (`shared::derived`, `find_derived`, `append_derived` as `record_step` in `src/gps.rs` does) made from the capability, the name, the text and the version it follows, so that the same version is stored once, a text that comes back after a change or a removal is a new version, and a purged version keeps its id and so does not come back with the same text. `src/gps.rs` is already 970 lines: put the new input and the comparison in `src/specs.rs`. The global `--json` flag stays refused for this command. Every exhaustive `match` on `Event` needs the new variants: `kind`, `validate`, `texts`, `redact`, `apply`, and `Repo::append` in `src/shared.rs`, whose arm gives the refusal in a repo database. `tests/gps.rs` asserts the schema versions of a database and its copy (now 4 and 3) and builds its "0.3" database from `src/schema.sql`. The function that turns a capability into its spec file path is shared with ticket 3. Tests open databases in temporary folders only; never the per-user database of the machine.
