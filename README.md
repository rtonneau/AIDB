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

`aidb purge <id> --yes` removes the text of an event for good, for example a password. `aidb rebuild` works out the state again from the events.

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
