# Ticket 04: read-specs

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `aidb gps specs` lists the capabilities in force of the project by name, each with its title, the first line of its purpose and its number of requirements in force, which can be 0; a project without stored specs says so and exits with 0 (`gps-activity/list of capabilities`).
- [ ] `aidb gps specs <capability>` prints the title, the purpose and each requirement in force with its name, its text and the session that made the version, when there is one (`gps-activity/one capability`).
- [ ] A capability that is not in force for the project prints an error that names it and exits with a code that is not zero (`gps-activity/unknown capability`).
- [ ] With `--json` the list prints `{schemaVersion, project, capabilities: [{capability, title, purpose, requirements}]}` where `requirements` is the number in force, and one capability prints `{schemaVersion, project, capability, title, purpose, requirements: [{id, name, text, at, session}]}` with `id` as a string and `session` null when there is none. `schemaVersion` stays 2 (`gps-activity/specs as JSON`).
- [ ] `--json` is still refused for every other command, `gps record`, `gps record-specs` and `gps import` included, before anything is done; its message names `gps specs` among the commands that take it (`command-line/unsupported command`). The other JSON scenarios hold as before and keep their markers: `command-line/recall as JSON`, with the `requirements` list of ticket 1 asserted in its test, `command-line/record as JSON`, `command-line/sync as JSON`, `command-line/overview as JSON`, `command-line/failure with JSON`.
- [ ] The overview of a project with requirements in force has one line with the number of capabilities and of requirements in force, which names `aidb gps specs`; its JSON has the new field `specs: {capabilities, requirements}`. Requirement and capability entries are not among its latest events or its other lists and are not counted in its event count or its periods, and the page stays within its 4,000 characters (`overview/project with specs`).
- [ ] The overview of a project without stored requirements has no such line, and `specs` is null in its JSON (`overview/project without specs`).
- [ ] The command works in a per-user and in a repo database and changes nothing in either.
- [ ] Each scenario named above is marked in a test with `// scenario: <capability>/<scenario>`.

**Files to Touch:**
- `src/specs.rs`
- `src/main.rs`
- `src/overview.rs`
- `src/report.rs`
- `tests/specs.rs`
- `tests/cli.rs`
- `tests/gps.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && for s in "gps-activity/list of capabilities" "gps-activity/one capability" "gps-activity/unknown capability" "gps-activity/specs as JSON" "command-line/unsupported command" "command-line/recall as JSON" "command-line/record as JSON" "command-line/sync as JSON" "command-line/overview as JSON" "command-line/failure with JSON" "overview/project with specs" "overview/project without specs"; do grep -rqF "scenario: $s" tests src || echo "no marker: $s"; done
```

Expected:
All tests pass, with no clippy warning and no formatting difference, and no "no marker" line is printed.

**Notes:**

`report::to_json` wraps JSON output with its schema version, and `docs/json.md` says that a new field keeps the version. The JSON shapes are asserted inline in `tests/cli.rs`, where the refusal message of `--json` is pinned too; `tests/fixtures/cli-json-output` is a gps session used by the import tests and is not touched. The overview tests of gps sessions are in `tests/gps.rs`. Read through the `requirements` and `specs` views where that is enough.
