# Adding a migration

For people who change aidb. A database keeps its schema version in SQLite's `user_version`. When aidb opens a database of an older version, it upgrades it in place, step by step, in `Store::create_schema` (`src/store.rs`):

- a new database (version 0) is made at once from the SQL files and gets `SCHEMA_VERSION`
- an older one runs the steps of `MIGRATIONS` whose version is above its own, oldest first
- a newer one is refused: it needs a newer aidb

Before an upgrade, the per-user database is copied next to itself as `aidb.db.v<old>.bak`. The local file of a repo database gets no copy, because it can be made again from the event files.

All steps, the rebuild that they may ask for and the `user_version` update run in one transaction. When a step fails, nothing is changed, the database keeps its old version, and the error names the step and asks the user to report it.

## When you need one

Raise `SCHEMA_VERSION` and add a step when a release:

- changes the schema: a table, a column, an index, a view or a trigger
- changes how `apply()` turns an event into state, so that the state of an older database is no longer what a rebuild gives

## Add the step

Add one `Migration` at the end of `MIGRATIONS`, with the new `SCHEMA_VERSION` as its version and a short name that the error can show:

```rust
Migration {
    version: 6,
    name: "topics of notes",
    run: |tx, in_repo| {
        tx.execute_batch(TOPICS)?;
        Ok(false)
    },
},
```

`run` gets the transaction and whether the database is the local file of a repo database, which has `stable_id`, `progress` and the views of `local.sql`. It gives `true` to ask for one full rebuild after the chain.

A step never touches the `event` table or the triggers of `guard.sql`: the events stay as they were written.

## Replay or rebuild

Choose the smallest step that makes the state equal to what `rebuild()` gives:

- **SQL only**, giving `false`, when the new schema needs no state that the events make, such as a new index or view, or a column that is empty at first.
- **Targeted replay**, giving `false`, when `apply()` changes for a few kinds of events. Clear the rows that these events make, then call `replay(tx, in_repo, Some(&[...]))` with their kinds. It applies them again in replay order: `event.id` in a per-user database, `stable_id.turn` in a repo one. For example, to make the summaries of sessions again:

  ```rust
  tx.execute_batch(
      "DELETE FROM entry_text WHERE rowid IN
           (SELECT id FROM entry WHERE kind = 'session_summary');
       DELETE FROM entry WHERE kind = 'session_summary';
       DELETE FROM session;",
  )?;
  replay(tx, in_repo, Some(&["session_started", "session_ended", "session_summary"]))?;
  Ok(false)
  ```

  Only replay kinds whose state doesn't depend on events of other kinds. The rows of a session, for instance, carry the project that a later `project_linked` event may have changed: add `project_linked` to the kinds when the replayed rows carry a project and the project can have been linked.
- **Full rebuild**, giving `true`, when the change touches many kinds, or when a replay would have to know too much about the others. The rebuild runs once, after the last step, however many steps ask for it. It reads every event, so it is slow on a large database.

## Test it

- Keep `cargo test` green: the unit tests in `src/store.rs` check that `MIGRATIONS` ends at `SCHEMA_VERSION`.
- Write a test that opens a database of the previous version and checks the state after the upgrade.

## At release

When a release raises `SCHEMA_VERSION`, commit fixtures of the new version, so that the next release tests its migration from it:

```
cargo test --test migrations regenerate_fixture -- --ignored
```

It writes `tests/fixtures/db/v<SCHEMA_VERSION>/`, with a per-user database (`aidb.db`) and a repo one (`repo/.work/aidb/`), and refuses a folder that exists. Never make a fixture of a released version again: it has to hold the state as that release left it.

`tests/migrations.rs` opens every fixture with the current aidb and fails when its state is not what a rebuild gives, so that a change of `apply()` without a migration shows. The events of the fixtures are in `record_events` there. When `apply()` gets a new branch, add an event for it, so that the next fixture has it.
