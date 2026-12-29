# JSON output

Add `--json` to `record` or `sync` to get one JSON object on standard output, for scripts. The other commands refuse it.

## Version

Every object starts with `schemaVersion`, now `1`. A new field keeps the version. Renaming or removing a field, or changing what it means, raises it.

## Errors

A failure prints nothing on standard output. The message is text on standard error, and the exit code is not zero.

## record

Every `record` subcommand prints the same object.

```json
{"schemaVersion":1,"id":2,"hidden":false,"related":[{"id":1,"title":"Use Postgres"}]}
```

| Field | Meaning |
|---|---|
| `id` | the number of the new event |
| `hidden` | text that was marked private or looks like a secret was left out |
| `related` | up to three decisions in force that a new decision might replace. Empty for everything else, and for a decision recorded with `--replaces` |

## sync

```json
{"schemaVersion":1,"project":"github.com/owner/repo","added":3}
```

| Field | Meaning |
|---|---|
| `project` | the key that the history is stored under |
| `added` | the number of commits that were new |
