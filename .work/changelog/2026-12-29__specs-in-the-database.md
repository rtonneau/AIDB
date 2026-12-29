---
bump: minor
floor: minor
---
- `aidb gps record-specs` stores the living specs of a project (`.work/specs/<capability>/spec.md`): one version for each text a requirement had, and one for each title and purpose of a capability. The spec files stay the original; sending the same specs again stores nothing.
- `aidb gps specs` lists the capabilities in force, and `aidb gps specs <capability>` shows one with its requirements and the session that stored each. Both accept `--json`.
- `recall` finds requirements and lists them in a group of their own. `aidb recall --path .work/specs/<capability>/spec.md` shows the gps steps and decisions that changed a capability next to its requirements.
- A gps step that names a capability is linked to its spec file, also for steps stored before this version.
- The overview has one line with the number of capabilities and requirements in force.
- The per-user database is upgraded on first use, after a copy of it is made next to it (`aidb.db.v3.bak`). An older aidb no longer opens it.
- A repo database keeps requirement versions in its event files. Storing the first one raises `.work/aidb/format` to 2, and an older aidb then refuses the database and says a newer aidb is needed. An older aidb also no longer opens a `local.db` that this version has opened: delete that git-ignored file to go back.
- A purged requirement text is not stored again while the spec file still holds it, and requirement versions cannot be corrected by hand: change the spec file and send the specs.
