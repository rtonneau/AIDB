# Ticket 01: database-specs

**Status:** ✅ Done

## Local Test Result

`cargo test`, with the test binaries run side by side: 12 unit, 31 cli, 35 gps, 65 shared, 25 specs and 23 store tests passed, none failed. `spec.js`: event-log 11 of 11 and decisions-and-notes 13 of 13 scenarios traced.

## Review Notes

Base e5577c733357886fe4a0ada1cc5a5b8bc48f6ac2, with no changes of others in the working tree. Read each marked test against the WHEN and THEN of its scenario. Extended seven tests where a part was missing (the message for a newer database, the title and files of a purged event, a purge of an unknown id, the reason of a withdrawal, a replacement in another project, three related decisions at most, a session end that cannot be purged) and added nine tests. No independent review: only tests change and the verification passed. No application code changed.

## Blockers / Challenges

The first version of the test for a failed copy compared the bytes of the database, which switch to WAL mode when it is opened. It compares the stored state now.

## Commits

- be17431 test: trace the specs of the database (ticket 01)

## Time Spent

7m (ticket-start.js to ticket-complete.js)
