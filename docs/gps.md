# gps steps and specs

gps runs spec-driven development. `aidb gps record` keeps one of its steps with the project's memory, so that `recall` finds it next to the decisions. `aidb gps record-specs` keeps the [living specs](#living-specs), what the project has to do now.

```
aidb gps record < step.json
```

It reads one JSON object from standard input. With a repo database the step is committed like a decision.

## Turn it on in gps

gps sends its steps by itself when the project's AIDB link is on. Run this once in the project, with `aidb` on the PATH:

```
/gps config --enable-aidb
```

It sets `aidb.enabled` in `.work/gps-config.json`. From then on gps:

- pipes every step of a session to `aidb gps record`
- commits the event files of a repo database in its own `chore(gps)` commits
- tells the agent to look up past decisions with `aidb recall` first: before it asks questions about new work, before it plans tickets and before it changes a ticket's files

When a step can't be stored, gps prints a warning and carries on. `aidb gps import` adds the step later. To turn the link off, set `aidb.enabled` to `false`.

This needs a grill-plan-ship newer than 4.3.1.

## Input

```json
{
  "schemaVersion": 1,
  "session": "2026-01-31__dark-mode",
  "event": "ticket_done",
  "at": "2026-01-31T09:30:00.125Z",
  "phase": "ship",
  "detail": { "ticket": "01-theme", "commit": "bc4a927" },
  "size": "Standard",
  "design": { "title": "Follow the system theme", "reason": "No setting to keep" },
  "spec": [
    {
      "capability": "appearance",
      "added": ["Dark mode"],
      "modified": [],
      "removed": [],
      "renamed": [{ "from": "Colours", "to": "Theme" }]
    }
  ]
}
```

| Field | Required | Meaning |
|---|---|---|
| `schemaVersion` | yes | `1` |
| `session` | yes | id of the gps session |
| `event` | yes | gps's name of the step. Names that aidb doesn't know are kept |
| `at` | yes | when it happened, as an RFC 3339 time |
| `phase` | yes | phase of the session after the step |
| `detail` | no | an object. `detail.ticket`, a text, says which ticket the step is about |
| `size` | no | `Small`, `Standard` or `High-risk`, spelled like that. A remark may follow the word after a space or `.`, `,`, `;`, `:`, `(` or a dash, as in `Standard. Both halves` |
| `design` | no | `{title, reason}` of the approved design |
| `spec` | no | changes to the requirements. Each has a `capability`, and may have the lists `added`, `modified` and `removed` of requirement names, and `renamed` with `{from, to}` |

A field that is not listed, a missing one or a wrong value stores nothing: the error names the field and the exit code is not zero.

## What is stored

A step is stored once. It is known by its session, event, time and ticket, so sending it again adds nothing, whatever its other fields say. When two branches stored the same step with different details, a merge keeps one of them, the same one in every clone.

The design of a `Standard` or `High-risk` session becomes one decision with topic `gps`. `Small` work, and a design without a size, make none.

A step amends that decision only when all of this holds:

- It was not recorded with a design before. Sending a step again never changes the decision, also with another design. The one exception is a step that was first recorded without a design: sending it with one counts.
- Its `at` is later than that of every step that had a design, so an older step that arrives late is stored and leaves the decision as it is.
- Its design differs from the one that gps gave the decision last, which is its first text or its latest amendment by gps. A correction that you made with `aidb record amend` therefore stays when gps sends the same design again, and a design that was lost when two branches each made the first decision comes back with a later step.

Two cases are not covered, and `aidb record amend` puts the decision right:

- A design that goes back to the text of an earlier amendment doesn't amend the decision again. This includes a merge of two branches that each amended it, where the decision can keep the older of the two designs.
- A design that is sent late for a step recorded without one keeps the time of that step only to the second. When times have fractions of a second, a repeat or a step from the same second can then replace it.

Secrets are replaced with `[private]` in every field, as for everything that aidb records. Texts are otherwise kept as written, and the answer says when one that will be committed names the checkout or your home folder.

The answer says what was added:

```
Recorded the step as #12. Recorded its design as decision #11
```

## Living specs

A living spec is the file `.work/specs/<capability>/spec.md`: a title, a purpose and requirements. The file is the original. `aidb gps record-specs` makes what is stored for the project equal to the specs that it is given.

```
aidb gps record-specs < specs.json
```

It reads one JSON object from standard input. aidb does not read the spec files itself: the caller, such as gps, sends them.

```json
{
  "schemaVersion": 1,
  "session": "2026-01-31__dark-mode",
  "at": "2026-01-31T09:30:00Z",
  "specs": [
    {
      "capability": "appearance",
      "title": "Appearance",
      "purpose": "How the application looks.",
      "requirements": [
        { "name": "Dark mode", "text": "The application SHALL follow the system theme." }
      ],
      "renamed": [{ "from": "Colours", "to": "Theme" }]
    }
  ]
}
```

| Field | Required | Meaning |
|---|---|---|
| `schemaVersion` | yes | `1` |
| `session` | no | id of the gps session that what is stored belongs to |
| `at` | no | when, as an RFC 3339 time. The default is now |
| `specs` | yes | every capability of the project. One that is not here is taken as removed |
| `specs[].capability` | yes | the name of the folder of the spec file, without `/` or `\`. No two are the same |
| `specs[].title`, `specs[].purpose` | yes | the title and the purpose of the capability |
| `specs[].requirements` | yes | every requirement of the capability, each with a `name`, which must not be empty or occur twice, and a `text` |
| `specs[].renamed` | no | requirements that got a new name, as `{from, to}` |

A field that is not listed, a missing one or a wrong value stores nothing: the error names the field and the exit code is not zero. Secrets are replaced with `[private]` in every field, and the answer says when a text that will be committed names the checkout or your home folder. Runs of spaces in a name or a title become one, and a text is kept without the spaces and line breaks around it.

### What is stored

Each text that a requirement had is one version of it, and so is each title and purpose that a capability had. Only what differs from what is in force is stored, so sending the same specs again stores nothing. The answer counts the requirements and capabilities that were added, changed and removed, or says `The specs were already stored`.

- A **new** requirement or capability gets a version in force.
- A version is **replaced** when another text (for a capability, another title or purpose) is sent under its name: the new version is in force and the earlier one is kept.
- A version is **withdrawn**, with the reason `Removed from the spec`, when its requirement or capability is not in what is sent. A text that comes back later is a new version.
- A **rename** in `renamed` makes the version under `to` replace the one under `from`. It counts only while `from` has a version in force, `to` is sent and has none, and `from` is not sent again with the text that it has. So an input that names a rename again, as the next send of the same session can, changes nothing. A rename that doesn't apply is ignored, not refused.

A version is an entry of the kind `requirement` or `capability`. Its title is `<capability>: <name>`, its text is what `recall` searches, and it is about the spec file of the capability.

When two branches stored the same version, it is there once after a merge. When they stored different versions of one requirement, both are in force until the next send, which leaves one.

### Purge and correct

`aidb purge <id> --yes` removes the capability, the name and the text of a version for good. That text does not come back: a send that holds it again under the same requirement doesn't store it, also when another text was stored in between. While the spec file still has a purged text, that requirement has no version in force, so change or remove the text there too. A purged text that is sent under another requirement name is stored again.

Requirement and capability versions are not corrected by hand: `aidb record` refuses to amend, withdraw or replace one. Change the spec file and send the specs.

In a repo database, the versions are in the event files like decisions, and `aidb init --repo` copies those of the per-user database. If the project changed its identity (for example a remote was added later, and two projects became one), the per-user database can hold a version twice, and `init --repo` can copy the unpurged copy of a purged one. Purge each stored copy before `init --repo`.

## Reading the specs

```
aidb gps specs                  # the capabilities
aidb gps specs appearance       # one, with its requirements
```

The list gives each capability with its title, the first line of its purpose and the number of requirements in force. With the name of a capability you get its purpose and the text of each requirement in force, with the session that stored it. A capability that is not in force is an error. Both accept `--json`, see [JSON output](json.md#gps-specs).

A capability whose title and purpose were purged and that still has requirements in force is listed with `[purged]`, and with empty texts in JSON. Known limit: in a repo database, merging a branch that removed a capability with one that added a requirement to it shows the same until the next send.

The overview has one line with the number of capabilities and requirements in force, and leaves requirements out of its lists.

## Import

`aidb gps import` adds the steps of the sessions in `.work/sessions/` that are not stored yet, such as those from before gps sent them. `aidb init --repo` runs it too. Running it again adds nothing, and a step that was also sent with `record` is stored once.

For each session folder it reads these files and no others:

| File | What it gives |
|---|---|
| `.session-config.json` | the session id and its history, one step for each event |
| `01-grill/resume.md` | the size on the `**Size:**` line, and the design: its title is that of `# Session:`, its reason is the section `Architecture & Approach` |
| `01-grill/spec/<capability>.md` | the names of the requirements that change |

It does not read `.work/specs/`: the living specs are stored by `record-specs` only.

A session of an older gps has no history. Its steps are made from `created_at`, `usage.*.startedAt` and `finished_at`, as gps does. Such a history, also after a newer gps added to it, doesn't say when the grill was written: the design, the size and the requirement changes then go with the first of `plan_started`, `ticket_started`, `session_finished` and `session_started` that there is.

In the two markdown files, what is marked private or looks like a secret is left out of the whole file before it is read, so a `<private>` that is never closed leaves out the rest of the file.

The design, the size and the requirement changes go with the last `grill_written` step, and a `spec_amended` step has those of its capability. They are read as the files are now, so a change to a file after its step was stored is not imported.

A session that can't be read, or that has a step which is not as documented, is named on standard error and nothing of it is stored. The others are imported. A file that a link puts outside `.work/sessions/` is not read, nothing is when `.work/sessions/` itself leads out of the checkout, and `scout-reports/` is not a session.

With a repo database, what is imported is committed with the repository, designs included. Secrets are replaced and other text is kept as written; the command says how many steps mention a local folder. Review it before you commit.

Decisions and notes that somebody recorded by hand are not in the session files, so import can't recover them.

## Finding steps

`recall` finds a step by its session, ticket, capability or requirement name. Steps are entries of the kind `activity`.

A step whose `spec` names a capability is linked to its spec file, `.work/specs/<capability>/spec.md`, and so is the decision that such a step brings. `aidb recall --path .work/specs/appearance/spec.md`, or `--path .work/specs`, then finds the steps and decisions that changed it, and lists the requirements apart, each list with its own limit. Steps stored by an older aidb get the link at the upgrade. A decision stored before it keeps the files that it had. A capability whose name can't be a folder gets no link.

The overview lists the sessions that have no step saying that they are finished, with their phase. Steps of tickets are left out of its latest entries.

`aidb purge <id> --yes` removes the `detail`, `size` and `spec` of a step. Its event name, phase, time and session stay. The decision that holds a design is a separate entry, which you purge by its own id.

## Upgrading

Upgrades after aidb 0.6.0 (database version 5) migrate the database in place, the per-user one and `local.db` alike. On first use, aidb runs the steps above the version of the database and changes only the state that differs. When a step fails, nothing is changed, the database keeps its version and the error names the step. The per-user database is still copied first, as below. See [Adding a migration](migrations.md).

### The per-user database

The first use of this version copies your per-user database before it upgrades it, because an older aidb refuses the upgraded one. The copy is next to it (`aidb path` shows where) and is named after the old schema version: `aidb.db.v3.bak` when you come from aidb 0.4.0. To go back, close your sessions, delete `aidb.db`, `aidb.db-wal` and `aidb.db-shm`, and rename the copy to `aidb.db`. What was recorded since is then lost.

`aidb purge` deletes the copy, which could still hold the purged text, and says so.

### A repo database

The upgrade changes nothing that git tracks, and makes no copy: `local.db` can be made again. The event files stay at format 1, which aidb 0.4.0 reads, until specs are first stored there. `.work/aidb/format` then becomes 2, and an older aidb refuses the database and says that a newer aidb is needed. When writing the event file fails after that, the format stays at 2.

The upgraded `local.db` is not read by aidb 0.4.0, whatever the format. To use aidb 0.4.0 again in a checkout where this version ran, delete `.work/aidb/local.db`, `local.db-wal` and `local.db-shm`. Only the start and end times of sessions are then lost.

To go back to format 1, revert the commits that added requirement and capability lines to the event files, which also hold the change of `.work/aidb/format`, and delete `local.db` as above. The specs that were stored are then gone from the repo database. A revert of a commit that also changed spec files takes those changes back too.
