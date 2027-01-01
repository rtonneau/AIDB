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
aidb recap                                  # what happened since the latest session ended
aidb recap --since 7d                       # also: --since 2026-01-31, --until 2026-02-07
aidb gps specs                              # the living specs, stored by: aidb gps record-specs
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
| `.mcp.json` | The tools `record`, `correct`, `recall`, `overview` and `recap` |
| `CLAUDE.md` | A short instruction to use them |

Start a new session and approve the `aidb` server when Claude Code asks. The first time Claude uses a tool, it asks for permission as for any other tool.

Claude gets the reminder when you send a message or when it makes a git commit, but only if nothing was recorded in the last 10 minutes. After a commit it is also reminded to record a session summary when none was recorded in the last 10 minutes, even if a decision was. It is reminded at most once every 10 minutes, and you don't see it in the conversation.

The three files belong to the project, so commit them if you want worktrees and other checkouts to be connected too. They call `aidb` by name, so it must be on the PATH there.

After you install a newer aidb, run `aidb init` again in each project to get its new hooks.

`aidb init --undo` takes it all out again. The recorded history stays.

To install a newer version of aidb on Windows, first close your Claude Code sessions, because Windows can't replace a program that is running.

Upgrades after aidb 0.6.0 migrate your database in place on first use, and copy the per-user one first. See [Upgrading](docs/gps.md#upgrading).

## Keep the memory in the repository

A project can keep its memory in git, so that other clones and branches have it too:

```
aidb init --repo
```

It does what `aidb init` does, and also:

- creates `.work/aidb/format`, which marks the project's repo database
- copies this project's decisions, notes, corrections, session summaries and requirement versions from your per-user database to event files in `.work/aidb/events/`. The per-user database stays as it is
- imports the [gps sessions](docs/gps.md#import) in `.work/sessions/`: their steps, the approved designs and the names of the changed requirements, which are then in the event files too
- adds `.work/aidb/local.db*` to `.gitignore`
- adds `.work/aidb/events/*.jsonl -text -filter` to `.gitattributes`, so that git leaves the files as aidb wrote them

Commit `.work/aidb`, `.gitignore` and `.gitattributes`.

From then on every aidb command in that checkout uses the repo database instead of the per-user one, except `recall --all`. An event file holds one event per line, as JSON. aidb adds to a file only until it is committed, then starts another. The git-ignored `local.db` reads all the files and answers every query. It also holds the commits, the session times and the search index, and `aidb path` shows where it is. Ids are eight letters and digits, such as `k3v9qa2m`.

It works only in a git repository, and not when git ignores the format file or the event files. You can run it again: it copies only what is not there yet.

### What is published

Everyone who can read the repository can read the event files once you push them. For each decision, note, correction, summary and requirement version of the [living specs](docs/gps.md#living-specs), they hold:

- the text: titles, reasons, details and topics
- the time, the session id and the git commit that was checked out
- the files that it is about, as paths inside the project

They hold no commits or session start and end times, and aidb writes neither your folders nor the project's address into them. Texts are kept exactly as you wrote them, so one can name a folder such as your home folder. aidb says so when you record it, and `init --repo` says how many copied entries do.

Review what was copied before your first commit. `aidb purge <id> --yes` removes a text from every event file, but a commit that already holds it keeps it, here and in every clone. The original of a copied text also stays in your per-user database. To remove it there too, find its number with `aidb recall --all <words>` and run `aidb -C <a folder with no repo database> purge <number> --yes`. An entry that is already purged there is copied as purged, so corrections of it are copied without their text too.

### Merge branches

Branches only add event files, so `git merge`, `git rebase` and squash merges keep the events of all of them without conflicts, on GitHub too. No clone needs any setup.

A purge and a compaction change committed files, so they can conflict:

- **Two branches purged different events in one file.** Git reports a conflict in that file only when the purged lines are next to each other; otherwise it merges both purges without one. On a conflict, keep the purged version of each line, the one with `[purged]`, and remove the conflict markers. aidb refuses to read the file until you do, and names the line.
- **A branch purged an event in a file that was compacted.** Git reports a conflict in the file that was removed, or in the compacted one. Keep the purged text: keep the file that the branch purged (`git add <file>`), or the purged lines of the compacted file. Do not just take the side without the purge, because the text would come back. An event that is then in two files counts once, the purged copy wins, and the next use removes its text from the other files. Commit what that changes.
- **Two clones compacted.** Git reports a rename conflict when it sees both compacted files as renames of the same old file; otherwise it merges without one and keeps both. On a conflict, keep both new files. Events count once either way.

### Compact

The number of event files grows with your commits. If that bothers you, combine them:

```
aidb compact
git commit -m "chore: compact the aidb event files"
```

`compact` works only on the default branch (the one `origin/HEAD` names, otherwise `main` or `master`) and only when every event file is committed. It writes all events to one file, removes the others and stages the change. You commit it.

### Leave it

Remove `.work/aidb` from git and delete the folder, take the line out of `.gitignore` and the one out of `.gitattributes`, and commit. aidb then uses your per-user database again. What was recorded since you opted in is not copied back to it, and the git history still holds the event files.

`aidb init --undo` only disconnects Claude Code: it leaves `.work/aidb/` in place, so the project keeps using the repo database.

## Keep secrets out

Events can't be edited later, so aidb replaces secrets with `[private]` before it saves anything:

- text between `<private>` and `</private>`
- well-known formats: private keys, the usual tokens of AWS, GitHub, GitLab, npm, Slack, Google, Stripe, OpenAI and Anthropic, signed web tokens, passwords in web addresses, and values such as `PASSWORD=...`

It can't recognize a password in an ordinary sentence. If one gets in anyway, use `aidb purge`.

For scripts, `record`, `recall`, `sync`, `overview`, `recap` and `gps specs` accept `--json`. See [JSON output](docs/json.md).

## Query it from outside

`aidb path` prints where the database is. Set `AIDB_PATH` to keep it elsewhere. Any SQLite client can read these views (in a repo database, of `local.db`):

| View | One row for each |
|---|---|
| `projects` | project, with its number of events and dates |
| `history` | commit, decision, note and session summary, the latest of each session |
| `decisions` | decision, with `in_force` and what replaced it |
| `activity` | project, month and kind |
| `requirements` | version of a requirement, with `in_force`, its session and its spec file in `paths` |
| `specs` | capability in force, with its purpose and the number of requirements in force |

```sql
SELECT project, at, title FROM decisions WHERE in_force = 1 ORDER BY at DESC;
```

Open the database read-only from other programs. The events refuse changes, but the other tables do not.

## Test

`cargo test` runs the tests. `examples/trial.rs` measures the overview and recall on a real project history.
