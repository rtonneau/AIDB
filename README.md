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

## Keep the memory in the repository

A project can keep its memory in git, so that other clones and branches have it too:

```
aidb init --repo
```

It does what `aidb init` does, and also:

- creates `.work/aidb/aidb.db`, which you commit
- copies this project's decisions, notes, corrections and session summaries there from your per-user database, which stays as it is
- imports the [gps sessions](docs/gps.md#import) in `.work/sessions/`: their steps, the approved designs and the names of the changed requirements, which are then in the committed file too
- adds `.work/aidb/local.db*` and `.work/aidb/aidb.db-journal` to `.gitignore`
- adds `.work/aidb/aidb.db -text merge=aidb` to `.gitattributes`, and tells git how to [merge the file](#merge-branches)

Commit `.gitignore` and `.gitattributes` too.

From then on every aidb command in that checkout uses the repo database instead of the per-user one, except `recall --all`. `local.db` holds the commits, the session times and the search index, and `aidb path` shows where it is. Ids are eight letters and digits, such as `k3v9qa2m`.

It works only in a git repository, and not when git ignores `.work/aidb/aidb.db`. You can run it again: it copies only what is not there yet.

### What is published

Everyone who can read the repository can read `aidb.db` once you push it. For each decision, note, correction and summary, it holds:

- the text: titles, reasons, details and topics
- the time, the session id and the git commit that was checked out
- the files that it is about, as paths inside the project

It holds no commits or session start and end times, and aidb writes neither your folders nor the project's address into it. Texts are kept exactly as you wrote them, so one can name a folder such as your home folder. aidb says so when you record it, and `init --repo` says how many copied entries do.

Review what was copied before your first commit. `aidb purge <id> --yes` removes a text from the file, but a commit that already holds it keeps it, here and in every clone. The original of a copied text also stays in your per-user database. To remove it there too, find its number with `aidb recall --all <words>` and run `aidb -C <a folder with no repo database> purge <number> --yes`. An entry that is already purged there is copied as purged, so corrections of it are copied without their text too.

### Merge branches

When two branches each recorded something, `git merge` and `git rebase` keep the events of both. Git runs `aidb merge` for this, so `aidb` must be on the PATH. An event that was purged on one branch is purged in the result, and corrections of it lose their text too.

Every clone needs the git setting `merge.aidb.driver` for this, because git doesn't share settings. The first aidb command in a clone sets it, if it is not there yet. Run one, such as `aidb overview`, before you merge in a new clone.

Without the setting, or when `aidb merge` can't read one of the files, git reports a conflict in `.work/aidb/aidb.db` and leaves the file of one side there. Don't commit that file, because the events of the other side are then missing.

**The merge is not committed yet.** Stop it, set the driver and merge again:

```
git merge --abort            # or: git rebase --abort
aidb overview
git merge <branch>           # or: git rebase <branch>
```

Stopping also drops what was recorded since the conflict. To keep that during a merge, do the steps below for `HEAD` and again for `MERGE_HEAD`, then `git add .work/aidb/aidb.db` and finish the merge.

**The merge is already committed with one side.** Add the events of each side to the file you have now. Nothing that was recorded since is lost. In the top folder of the repository, do this for `<merge>^1` and again for `<merge>^2`, where `<merge>` is the merge commit:

```
git worktree add --detach ../side <commit>
aidb merge ../side/.work/aidb/aidb.db .work/aidb/aidb.db ../side/.work/aidb/aidb.db
git worktree remove ../side
```

Then commit `.work/aidb/aidb.db`. After a rebase, do it for two commits: the last one of the branch from before the rebase, which `git reflog` shows, and the one the branch was rebased onto. Doing a side that the file already has changes nothing.

**GitHub shows a conflict.** GitHub doesn't run `aidb merge`, so a pull request shows a conflict in `.work/aidb/aidb.db` when both branches recorded something. Merge the main branch in your clone, on the branch of the pull request, and push:

```
aidb overview
git fetch origin
git merge origin/main
git push
```

### Leave it

Remove `.work/aidb/aidb.db` from git, delete the `.work/aidb` folder, take the two lines out of `.gitignore` and the one out of `.gitattributes`, and commit. `git config --unset merge.aidb.driver` removes the setting from a clone. aidb then uses your per-user database again. What was recorded since you opted in is not copied back to it, and the git history still holds the committed file.

`aidb init --undo` only disconnects Claude Code: it leaves `.work/aidb/` in place, so the project keeps using the repo database. It also removes `merge.aidb.driver`, which the next aidb command in the project sets again.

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
