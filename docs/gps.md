# gps steps

gps runs spec-driven development. `aidb gps record` keeps one of its steps with the project's memory, so that `recall` finds it next to the decisions.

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

## Import

`aidb gps import` adds the steps of the sessions in `.work/sessions/` that are not stored yet, such as those from before gps sent them. `aidb init --repo` runs it too. Running it again adds nothing, and a step that was also sent with `record` is stored once.

For each session folder it reads these files and no others:

| File | What it gives |
|---|---|
| `.session-config.json` | the session id and its history, one step for each event |
| `01-grill/resume.md` | the size on the `**Size:**` line, and the design: its title is that of `# Session:`, its reason is the section `Architecture & Approach` |
| `01-grill/spec/<capability>.md` | the names of the requirements that change |

A session of an older gps has no history. Its steps are made from `created_at`, `usage.*.startedAt` and `finished_at`, as gps does. Such a history, also after a newer gps added to it, doesn't say when the grill was written: the design, the size and the requirement changes then go with the first of `plan_started`, `ticket_started`, `session_finished` and `session_started` that there is.

In the two markdown files, what is marked private or looks like a secret is left out of the whole file before it is read, so a `<private>` that is never closed leaves out the rest of the file.

The design, the size and the requirement changes go with the last `grill_written` step, and a `spec_amended` step has those of its capability. They are read as the files are now, so a change to a file after its step was stored is not imported.

A session that can't be read, or that has a step which is not as documented, is named on standard error and nothing of it is stored. The others are imported. A file that a link puts outside `.work/sessions/` is not read, nothing is when `.work/sessions/` itself leads out of the checkout, and `scout-reports/` is not a session.

With a repo database, what is imported is committed with the repository, designs included. Secrets are replaced and other text is kept as written; the command says how many steps mention a local folder. Review it before you commit.

Decisions and notes that somebody recorded by hand are not in the session files, so import can't recover them.

## Finding steps

`recall` finds a step by its session, ticket, capability or requirement name. Steps are entries of the kind `activity`.

The overview lists the sessions that have no step saying that they are finished, with their phase. Steps of tickets are left out of its latest entries.

`aidb purge <id> --yes` removes the `detail`, `size` and `spec` of a step. Its event name, phase, time and session stay. The decision that holds a design is a separate entry, which you purge by its own id.

## The per-user database

The first use of this version copies your per-user database before it upgrades it, to `aidb.db.v2.bak` next to it (`aidb path` shows where), because an older aidb refuses the upgraded one. To go back, close your sessions, delete `aidb.db`, `aidb.db-wal` and `aidb.db-shm`, and rename the copy to `aidb.db`. What was recorded since is then lost.

`aidb purge` deletes the copy, which could still hold the purged text, and says so.
