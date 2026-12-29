# Ticket 02: repo-database

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test shared` passed: 10 unit, 30 cli, 14 shared, 17 store tests, no warnings (.scratch/tests/2026-12-29__gps-spec-events/evidence/02-verify.log). The store concurrency test and the whole shared suite then passed 6 more times in a row (02-repeat.log).

After the correction pass the same command passed again: 11 unit, 30 cli, 17 shared, 17 store tests, no warnings (evidence/02-verify-correction.log). The store concurrency test then passed 12 more times and the shared suite 4 more times (02-repeat-correction.log).

After the user's decision to keep texts as written, the same command passed again: 9 unit, 30 cli, 18 shared, 17 store tests, no warnings (evidence/02-verify-warning.log). The store concurrency test then passed 6 more times and the shared suite 3 more times (02-repeat-warning.log).

## Review Notes

Each criterion has a test in tests/shared.rs. Choices the ticket left open:

- The local file also keeps a copy of the authored events, so replay, search and reminders work as in the per-user database. The per-user schema is unchanged; the stable ids are in a table that only local.db has, and its views show them.
- Commit ids are the first 12 characters of the sha. Random ids start with a letter, so they never read as a number.
- The spec forbids the checkout path and home folder in the committed file, so they are also replaced in texts (`.` and `~`). The project key is not removed from texts, such as a link to an issue.
- The local file is refreshed when the number of committed events differs, which covers a new clone and a stop between the two writes. Other changes made by git are ticket 3 (marked `shortcut:` in src/shared.rs).
- `purge` is refused in a repo database until ticket 3, because clearing only the local file would leave the text in the committed one.
- `sync` as the first command in a clone reports 0 added, because opening the database already read the commits.

Correction pass after the independent review:

- 1 (P1) and 4 (P2): a folder is found when glued to other text and as Git Bash, Cygwin or WSL writes the drive. A folder whose name only starts the same (`app-old`, `app-wt`, `app.bak`) is kept. Limit: a folder of one name without a drive, such as `/app`, is still missed in `-I/app`, because `src/app` looks the same.
- 2 and 3 (P2): both files have their own `application_id`. `Store::open` refuses them before it changes anything, and a per-user database in the place of the committed file is refused too.
- 5 (P3): a session id that holds a local folder is refused.
- 6 (P3): local.db has a mark that is set after the commits were read, so a first use that failed is completed by the next one.
- 7 (P3): a decision replaced by an event that is not in the file shows as replaced by nothing, and can be corrected or replaced.
- 9 (P3): a failed replay names the stable id.
- 8: unchanged, the spec was reworded.

After the user's decision (this replaces what is said above about rewriting texts, and correction points 1 and 4):

- Texts are never changed. The rewriting and its tests are gone.
- Recording or correcting says when a text mentions the checkout path or the home folder, on the command line, in the tools and as `localPath` in `record --json` (docs/json.md). It is a plain search that ignores case and the direction of slashes, so other spellings, such as `/c/Users/me` or doubled backslashes, give no warning. A folder of one name, such as `/app`, gives none either.
- File paths stay as `normalize` writes them. Those outside the project are left out, and so are addresses such as `file:///C:/a`, which `normalize` takes for a path in the project.
- A session id that holds the checkout path or home folder is still refused.

## Blockers / Challenges

None open. One new test failed at first because it held the local file open while deleting it; the test was fixed.

**Blocked (2026-12-29T10:20:49.622Z):** Rewriting local paths inside free text corrupts ordinary paths and URLs; the user must decide how texts are treated

## Commits

- f55cab8 feat: a repo can keep its memory in .work/aidb (ticket 02)

## Time Spent

30m (ticket-start.js to ticket-complete.js)

## Parent review record (correction pass 1 of 1)

Independent review (opus) against base 18496a20: 1 P1, 3 P2, 5 P3.
Accepted for this pass: 1 (glued, WSL and escaped paths reach the committed file), 2 and 3 (mark both repo files and refuse them as a per-user database), 4 (sibling folders with a shared prefix are rewritten), 5 (session id published unchecked), 6 (commits not read after a failed first open), 7 (replaced_by pointing at a missing event), 9 (error names the local row, not the stable id).
8 (project key inside typed text): kept as is; the parent clarifies the spec wording instead.
Left to ticket 3 as planned: purge, same-count git changes.

## Second review (after correction pass 1)

Independent review (opus): all earlier findings fixed, but the fix for finding 1 rewrites ordinary relative paths, URLs and recorded project paths (P2, src/shared.rs:295 and 316-323). Also P3: some path spellings are still missed (Markdown emphasis, percent-encoded file URIs), and a sibling folder continuing with a non-ASCII letter is rewritten. Unresolved: the correction allowance is used up. Cause: finding local paths inside free text is guesswork in both directions, so how to treat text is a product decision.

## Resumed after a user decision

The user chose: texts are kept exactly as written and recording warns when one mentions a local path; aidb's own fields still hold none. The spec delta was amended. This replaces the ticket's criterion about leaving local paths out of texts.

## Acceptance

Third review (opus) of the diff after the user's decision: one P3 (a prefixed path such as @/home/... could pass the recorded-path filter on Unix), fixed by the parent with a test in tests/shared.rs; `cargo fmt --check`, clippy and `cargo test` pass (9 unit, 30 cli, 18 shared, 17 store; 02-final.log). Accepted limits: the text warning misses /c/, /mnt/c, doubled backslashes and one-segment roots; nothing was run on Linux or macOS. Purge in a repo database and same-count git changes are ticket 3's work.
