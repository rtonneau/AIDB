# Ticket 07: gps-import

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test gps` exited 0 (`.scratch/tests/2026-12-29__gps-spec-events/evidence/07-verify.log`).

```
unittests src/lib.rs   ok. 11 passed
tests/cli.rs           ok. 30 passed
tests/gps.rs           ok. 22 passed
tests/shared.rs        ok. 43 passed
tests/store.rs         ok. 17 passed
tests/gps.rs (again)   ok. 22 passed
EXIT 0
```

The built `aidb gps import` on a copy of this repository in a temporary directory, with `--db` there (`evidence/07-real-run.log`): 43 gps steps and 2 design decisions (cli-json-output, gps-spec-events); a second run added 0; `init --repo` there copied the 43 steps and 2 decisions and its import added 0.

Correction pass, the same command, exit 0 (`evidence/07-verify-fixes.log`): src/lib.rs 12, tests/cli.rs 30, tests/gps.rs 28 (both runs), tests/shared.rs 43, tests/store.rs 17 passed.

The temporary-copy run again (`evidence/07-real-run-fixes.log`): 43 gps steps and 2 design decisions, a second run added 0, `init --repo` copied them and its import added 0.

## Review Notes

Acceptance Criteria, with the tests in `tests/gps.rs`:

- backfill: `import_stores_what_the_sessions_hold_and_a_second_run_adds_nothing` (both databases).
- stored once: `a_step_that_is_recorded_and_imported_is_stored_once` (both orders, and two branches merged with real git).
- unreadable session: `a_session_that_cannot_be_read_is_named_and_the_others_are_imported`.
- `init --repo`: `init_repo_imports_the_sessions_and_says_how_much_it_added`.
- docs: the Import section of `docs/gps.md`.

Choices the ticket did not settle:

- Design: title from `# Session:`, reason from the resume's `Architecture & Approach` section. It goes, with size and spec changes, on the last `grill_written` step; a `spec_amended` step also gets the changes of its capability. A resume without size or section makes no decision.
- Spec changes and design are read as the files are now, so a later edit of a file whose step is stored is not imported (in `docs/gps.md`).
- Imported steps have no git commit, because the one of that time is not known.
- A session is all or nothing: one bad step leaves all of it out. The exit code stays 0.
- A session file that a link puts outside `.work/sessions/` is refused.
- `init --repo` imports after copying from the per-user database, and prints the counts even when they are 0.

Changed outside "Files to Touch": `README.md` (says what `init --repo` imports into the committed file), `tests/fixtures/cli-json-output/` (copy of the three files of that session that import reads).

### Correction pass: seven review findings

1. P1, private text across a markdown file: the resume and delta files are hidden as a whole before they are parsed, and the report says that text was left out. An unclosed `<private>` hides the rest of the file, as `secret::hide` does. `what_is_marked_private_in_a_session_file_is_hidden_before_it_is_read`. `.session-config.json` is not hidden as raw text, which would break its JSON: every value taken from it is hidden one by one by `gps::parse`, as for `record`.
2. P2, sessions without `history`: events are made as gps's `backfillHistory` does. Design, size and spec changes go on the first of `plan_started`, `ticket_started`, `session_finished`, `session_started` that there is. A config with neither history nor any of those times is reported. `a_session_without_a_history_is_imported_from_the_times_it_kept`.
3. P2, `init --repo`: the copy report and review warning come before the import; an import failure is reported with exit code not zero. `a_failed_import_does_not_hide_what_init_repo_copied`.
4. P2, fences close only on a bare fence of the same character and at least the opening length. `a_fence_closes_only_on_a_bare_fence_that_is_as_long` (src/gps.rs).
5. P3, a `.work/sessions` that leads out of the checkout is refused. `a_sessions_folder_that_leads_out_of_the_checkout_is_not_read` (a junction on Windows).
6. P3, a session id that holds a local folder is that session's error. `a_session_id_with_a_local_folder_leaves_out_only_that_session`. Changed `src/store.rs` and `src/shared.rs` so that import uses the same check as `append`.
7. P3, `scout-reports` is skipped silently. `the_reports_of_scouts_are_not_a_session`.

## Blockers / Challenges

None.

**Blocked (2026-12-29T12:41:25.229Z):** Re-review after the one correction pass finds 1 P2: mixed backfilled history imports without its design; needs a user decision

## Commits

- 826bcaa feat: import gps session history with aidb gps import (ticket 07)

## Time Spent

24m (ticket-start.js to ticket-complete.js)

## Parent review record (correction pass 1 of 1)

Independent review (opus) against base 9a171d9: 1 P1, 3 P2, 3 P3, all accepted: `<private>` spanning lines or sections is published; sessions without `history` are refused; an import error leaves `init --repo` halfway and hides its warnings; a nested code fence cuts off a design; a linked `.work/sessions` is followed out of the repository; a session id naming a local folder stops the import; `scout-reports` is reported as a failed session.

Re-review after the correction pass (opus, fresh): the seven findings are fixed; cargo test, clippy and fmt pass (12 unit, 30 cli, 28 gps, 43 shared, 17 store). Remaining: 1 P2 (src/gps.rs ~216), an older session that a newer gps has since touched (stored history with `backfilled` events and no `grill_written`) imports without its design, size and requirement changes, with no message. The correction pass is used up.

User decision: fix it. The parent applied the same fallback step to histories with `backfilled` events, with a test and the sentence in docs/gps.md. Verification: fmt, clippy clean; 12 unit, 30 cli, 29 gps, 43 shared, 17 store pass.
