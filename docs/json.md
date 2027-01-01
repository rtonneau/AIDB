# JSON output

Add `--json` to `record`, `recall`, `sync`, `overview` or `gps specs` to get one JSON object on standard output, for scripts. The other commands refuse it.

## Version

Every object starts with `schemaVersion`, now `2`. A new field keeps the version. Renaming or removing a field, or changing its type or what it means, raises it.

Version 2 writes every id as a string, such as `"7"`. Version 1 wrote it as a number. Where a command or tool takes an id, give it as text, with or without a leading `#`; a number still works.

## Errors

A failure prints nothing on standard output. The message is text on standard error, and the exit code is not zero.

## record

Every `record` subcommand prints the same object.

```json
{"schemaVersion":2,"id":"2","hidden":false,"localPath":false,"related":[{"id":"1","title":"Use Postgres"}]}
```

| Field | Meaning |
|---|---|
| `id` | the id of the new event |
| `hidden` | text that was marked private or looks like a secret was left out |
| `localPath` | a text mentions the folder of the checkout or your home folder, and will be published with the event files of a repo database. The text is kept as written. Always `false` in the per-user database |
| `related` | up to three decisions in force that a new decision might replace. Empty for everything else, and for a decision recorded with `--replaces` |

## recall

```json
{"schemaVersion":2,"project":"github.com/owner/repo","decisions":[{"id":"2","project":"github.com/owner/repo","at":"2026-01-31T09:30:00Z","session":null,"kind":"decision","noteType":null,"title":"Use SQLite","body":"Local and open to any client","topic":"storage","status":"in force","statusNote":null,"replacedBy":null,"paths":[{"path":"src/db.rs","now":"src/store.rs","exists":true}]}],"others":[],"requirements":[{"id":"5","project":"github.com/owner/repo","at":"2026-01-31T09:30:00Z","session":null,"kind":"requirement","noteType":null,"title":"storage: Local data","body":"The application SHALL keep its data in one local file.","topic":"storage","status":"in force","statusNote":null,"replacedBy":null,"paths":[{"path":".work/specs/storage/spec.md","now":null,"exists":true}]}],"truncated":false}
```

| Field | Meaning |
|---|---|
| `project` | the project that was searched, or `null` with `--all` |
| `decisions`, `others`, `requirements` | the matches. `--limit` applies to each list. `requirements` holds the versions of the requirements and capabilities of the [living specs](gps.md#living-specs), also those that are replaced or withdrawn |
| `truncated` | one of the lists had more matches than the limit |

Each entry:

| Field | Meaning |
|---|---|
| `id`, `project`, `at` | id, project key and UTC time |
| `session` | the session that recorded it, or `null` |
| `kind` | `decision`, `note`, `commit`, `session_summary` or `activity`, a [gps step](gps.md). Of each session, only the latest summary is found. In `requirements`: `requirement` or `capability` |
| `noteType` | `finding`, `problem` or `question` for a note, otherwise `null` |
| `title`, `body`, `topic` | complete text. `body` is a decision's reason, a note's details, a whole session summary or the fields of a gps step, and empty for a commit. The `title` of a session summary is its first line, cut at 100 characters. `topic` can be `null`. A requirement or capability has `<capability>: <name or title>` as its title, its text or purpose as `body` and the capability as `topic` |
| `status` | `in force`, `replaced`, `withdrawn`, `resolved`, `open`, `noted` or `done` |
| `statusNote` | why it was withdrawn or resolved, or `null` |
| `replacedBy` | `{id, title}` of the newer decision, or `null` |
| `paths` | every file and folder it is about. `path` is as recorded, `now` is where git moved it or `null`, and `exists` says whether it is there now, `null` with `--all` |

## sync

```json
{"schemaVersion":2,"project":"github.com/owner/repo","added":3}
```

| Field | Meaning |
|---|---|
| `project` | the key that the history is stored under |
| `added` | the number of commits that were new |

## overview

The sections of the text overview, with nothing left out or shortened. Text in every field is complete, and every time is UTC.

```json
{"schemaVersion":2,"project":"github.com/owner/repo","events":{"count":2,"first":"2026-01-30T08:00:00Z","last":"2026-01-31T09:30:00Z"},"specs":{"capabilities":1,"requirements":3},"periods":[{"period":"2026-01","events":2}],"lastSession":{"at":"2026-01-31T10:00:00Z","summary":"Set up storage"},"recentSessions":[{"session":"6f1c","at":"2026-01-31T10:00:00Z","summary":"Set up storage","digest":"1 commit; decided: Use SQLite"}],"gpsSessions":[{"session":"2026-01-31__dark-mode","phase":"ship","at":"2026-01-31T09:45:00Z"}],"latest":[{"id":"2","at":"2026-01-31T09:30:00Z","kind":"decision","title":"Use SQLite"}],"decisionsInForce":[{"id":"2","at":"2026-01-31T09:30:00Z","title":"Use SQLite","topic":"storage"}],"notInForce":[],"open":[]}
```

| Field | Meaning |
|---|---|
| `project` | the project key |
| `events` | number of decisions, notes, commits and gps steps, and the times of the first and last. The times are `null` when the count is 0 |
| `specs` | `{capabilities, requirements}`, the numbers in force of the [living specs](gps.md#living-specs), or `null` when no requirement is in force. Requirements are in none of the other fields |
| `periods` | `{period, events}` for every month when the history is within one year, otherwise every year. Newest first |
| `lastSession` | `{at, summary}` of the latest session with a summary, or `null` |
| `recentSessions` | the 3 latest sessions: `{session, at, summary, digest}`. `at` is when it ended, or started when it has not. `summary` is `null` when none was recorded. `digest` is one line on the commits made while it ran (until now while it is open) and the decisions, notes, corrections and [gps](gps.md) steps recorded in it, or `no recorded activity`. It is worked out when asked and never stored. The text overview shows the summary, or else the digest, cut at 250 characters |
| `gpsSessions` | every unfinished gps session: `{session, phase, at}`, with the phase and time of its latest step. The text overview lists up to 5 |
| `latest` | the 8 newest entries: `{id, at, kind, title}`. Steps of gps tickets are left out |
| `decisionsInForce` | every decision in force: `{id, at, title, topic}` |
| `notInForce` | every replaced or withdrawn decision: `{id, at, title, status, replacedBy}`, where `replacedBy` is `{id, title}` or `null` |
| `open` | every open problem and question: `{id, at, noteType, title}` |

The lists are newest first.

## gps specs

Without a capability, the capabilities of the project, by name.

```json
{"schemaVersion":2,"project":"github.com/owner/repo","capabilities":[{"capability":"storage","title":"Storage","purpose":"Where the data is.","requirements":3}]}
```

| Field | Meaning |
|---|---|
| `project` | the project key |
| `capabilities` | `{capability, title, purpose, requirements}` for each capability in force, where `requirements` is the number in force. Empty when no specs are stored. A purged title and purpose are empty texts |

With a capability, `aidb gps specs <capability>`, that one with its requirements in force, by name.

```json
{"schemaVersion":2,"project":"github.com/owner/repo","capability":"storage","title":"Storage","purpose":"Where the data is.","requirements":[{"id":"5","name":"Local data","text":"The application SHALL keep its data in one local file.","at":"2026-01-31T09:30:00Z","session":"2026-01-31__dark-mode"}]}
```

| Field | Meaning |
|---|---|
| `project`, `capability`, `title`, `purpose` | as above |
| `requirements` | `{id, name, text, at, session}` for each requirement in force. `at` is when the version was stored, and `session` is the gps session that stored it or `null` |
