# Ticket 02: stable-content-hash

**Status:** ✅ Done

## Local Test Result

`cargo test` (exit 0; full output in `.scratch/tests/2027-01-01__aidb-must-have-a-migration-mechanism-when-db-schema-is-updated/evidence/cargo-test-02.txt`):

- unittests src/lib.rs: 17 passed
- tests/cli.rs: 42 passed
- tests/gps.rs: 35 passed
- tests/shared.rs: 67 passed (2 new)
- tests/specs.rs: 25 passed
- tests/store.rs: 35 passed
- 0 failed. `cargo clippy --all-targets` clean (`evidence/clippy-02.txt`), `cargo fmt --check` clean. Build output is in the default `target/`.

## Review Notes

Parent: base cfb326a (full sha below); only gps session files changed before the ticket. Mode: delegate (gps-implementer, sonnet, high). Recovery count: 0.

Checked against the Acceptance Criteria:

- Stable hash: `hash_files` (all event files, for `progress.content`) and `hash` (one file, for `progress.written`) are FNV-1a over explicit bytes. `hash_files` takes, for each file in name order, the name, a 0, the length as 8 little-endian bytes and the content, so it does not depend on how std implements `Hash` or on the platform. `fnv` is shared with `fingerprint`, so ids are unchanged.
- In place: `refresh()` calls `rehash`, which replaces `content` and `written` only where they equal the `DefaultHasher` value of what is on disk now, then commits. Test `an_old_hash_of_the_same_files_is_replaced_without_copying_them`: a changed title in `entry` survives (no copy or rebuild), and the next decision goes to the same event file.
- Changed files: the same test brings an event file and removes it again with old hashes stored; both times the files are copied again.
- Pinned: `the_hash_of_the_event_files_is_the_same_in_every_build` checks `progress.content` for a fixed file; the constant was worked out in Python, apart from the Rust code.
- Other uses: `written` in `Log::push` and `Log::save` uses the stable hash. `to_scrub` holds a copy of `content` that is only compared with itself, so it needs no rewrite. The earlier tests in tests/shared.rs are unchanged.
- No schema change.

Independent review (gps-reviewer, opus, high, base cfb326a): one P3, `progress.written` had no pinned hash. Parent fixed it inline in tests/shared.rs: a separate `fnv1a` helper and an assertion that `written` equals FNV-1a of the event file's bytes. Re-review: no findings. Evidence: cargo-test-02-fix.txt (all pass) and fmt-clippy-02-fix.txt (clean). Line endings of tests/shared.rs restored to LF. Accepted: all criteria met.

## Blockers / Challenges

None.

Known limits: the old value only matches while the new build's `DefaultHasher` gives what the storing build's gave (a `shortcut:` comment says so), otherwise the files are copied once more, as before. An aidb 0.6.0 or older that uses the same local.db afterwards does not know the new hash, so it copies the files again and starts another event file.

Outside the ticket, not changed: CHANGELOG.md has no entry for this.

## Commits

- 819c34a fix: hash the event files the same way in every aidb build, so an upgrade does not re-copy them (ticket 02)

## Time Spent

8m (ticket-start.js to ticket-complete.js)
