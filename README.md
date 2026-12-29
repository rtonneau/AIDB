# AIDB

Local project memory for coding agents: the history and decisions of all your projects in one SQLite database. An agent reads a one-page overview at the start of a session and looks up past decisions when it needs them.

Everything is stored as an event that is never edited. The current state, such as which decisions are in force, is worked out from those events.

## Build

```
cargo install --path .
```

The SQLite code is compiled in, so this needs a C compiler (on Windows, the Visual Studio Build Tools that Rust already uses). Git must be on the PATH.

## Use

Run it in a project folder, or point to one with `-C <folder>`.

```
aidb sync                                   # add the git commits that are not recorded yet
aidb record decision "Use SQLite" --reason "Local and open to any client" --topic storage
aidb record decision "Use WAL mode" --reason "Sessions write at once" --replaces 12
aidb record problem "Slow start"            # also: finding, question
aidb record resolve 14 --reason "Cached"    # also: amend, withdraw, replace
aidb recall why sqlite                      # decisions first, then everything else
aidb overview
```

### Decisions about a file

```
aidb record decision "Cap the buffer" --reason "Large files" --path src/buffer.rs
aidb recall --path src/buffer.rs            # what was decided about this file
aidb recall --path src                      # about a folder and what is in it
aidb record amend 12 --path src/buffer.rs   # set the files of an earlier decision
```

Looking up a file also finds decisions about the folders that hold it. When git has renamed a file or a folder since the decision, both the old and the new name find it. A rename counts once it is committed.


`aidb purge <id> --yes` removes the text of an event for good, for example a password. `aidb rebuild` works out the state again from the events.

## Connect it to Claude Code

Run this once in each project:

```
aidb init
```

It adds the following, and keeps everything else in those files:

| File | What is added |
|---|---|
| `.claude/settings.json` | Hooks that show the overview when a session starts or is compacted, record the session's end and new commits, and remind Claude to record decisions |
| `.mcp.json` | The tools `record`, `correct`, `recall` and `overview` |
| `CLAUDE.md` | A short instruction to use them |

Start a new session and approve the `aidb` server when Claude Code asks. The first time Claude uses a tool, it asks for permission as for any other tool.

Claude gets the reminder when you send a message or when it makes a git commit, but only if nothing was recorded in the last 10 minutes. You don't see it in the conversation.

The three files belong to the project, so commit them if you want worktrees and other checkouts to be connected too. They call `aidb` by name, so it must be on the PATH there.

After you install a newer aidb, run `aidb init` again in each project to get its new hooks.

`aidb init --undo` takes it all out again. The recorded history stays.

To install a newer version of aidb on Windows, first close your Claude Code sessions, because Windows can't replace a program that is running.

## Keep secrets out

Events can't be edited later, so aidb replaces secrets with `[private]` before it saves anything:

- text between `<private>` and `</private>`
- well-known formats: private keys, the usual tokens of AWS, GitHub, GitLab, npm, Slack, Google, Stripe, OpenAI and Anthropic, signed web tokens, passwords in web addresses, and values such as `PASSWORD=...`

It can't recognize a password in an ordinary sentence. If one gets in anyway, use `aidb purge`.

For scripts, `record`, `recall`, `sync` and `overview` accept `--json`. See [JSON output](docs/json.md).

## Query it from outside

`aidb path` prints where the database is. Set `AIDB_PATH` to keep it elsewhere. Any SQLite client can read these views:

| View | One row for each |
|---|---|
| `projects` | project, with its number of events and dates |
| `history` | commit, decision and note |
| `decisions` | decision, with `in_force` and what replaced it |
| `activity` | project, month and kind |

```sql
SELECT project, at, title FROM decisions WHERE in_force = 1 ORDER BY at DESC;
```

Open the database read-only from other programs. The events refuse changes, but the other tables do not.

## Test

`cargo test` runs the tests. `examples/trial.rs` measures the overview and recall on a real project history.
