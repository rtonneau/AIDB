# Ticket 03: spec-links

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] The entry of a gps step whose `spec` names capabilities has the path `.work/specs/<capability>/spec.md` for each of them, whether the step came from `gps record` or `gps import`; `aidb recall --path` with that file, with `.work/specs/<capability>` or with `.work/specs` finds it (`gps-activity/lookup by spec file`).
- [ ] The link is worked out from the stored step when its entry is made: a step stored by aidb 0.4.0, in a per-user database and in the event files of a repo database, has it after the upgrade, and after `aidb rebuild` (`gps-activity/steps stored before`).
- [ ] The decision recorded from the design of a step that names capabilities has the same paths (`gps-activity/design decision`). Decisions already stored are left as they are, and an amendment that gps makes to a design decision carries no paths, so it leaves the paths of the decision as they are.
- [ ] For a capability with five or more requirements in force, `aidb recall --path .work/specs/<capability>/spec.md` with the default limit shows the step that changed it under "Other" and the requirements under "Requirements" (`gps-activity/many requirements`).
- [ ] A capability name that is not one folder name gives no link, and the step is stored as before.
- [ ] A step without `spec` has no paths, as today. No event file line and no stored event changes: only the derived entry does.
- [ ] Each scenario named above is marked in a test with `// scenario: <capability>/<scenario>`.

**Files to Touch:**
- `src/gps.rs`
- `src/store.rs`
- `tests/gps.rs`
- `tests/shared.rs`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && for s in "gps-activity/lookup by spec file" "gps-activity/steps stored before" "gps-activity/design decision" "gps-activity/many requirements"; do grep -rqF "scenario: $s" tests src || echo "no marker: $s"; done
```

Expected:
All tests pass, with no clippy warning and no formatting difference, and no "no marker" line is printed.

**Notes:**

`apply` in `src/store.rs` makes the entry of an `Event::Activity`; both `append` and `rebuild` go through it, which keeps them equal. The upgrade of ticket 1 rebuilds the state of both kinds of database. `record_step` in `src/gps.rs` uses one `Context` for the decision, the amendment and the step, and an `Amend` with paths replaces the paths of its target (`src/store.rs`, `apply`): give the amendment a context without paths. Use the path function of ticket 1.
