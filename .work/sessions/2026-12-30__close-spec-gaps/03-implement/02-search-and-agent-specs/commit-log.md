# Ticket 02: search-and-agent-specs

**Status:** ✅ Done

## Local Test Result

`cargo test`, with the test binaries run side by side: 12 unit, 36 cli, 35 gps, 65 shared, 25 specs and 24 store tests passed, none failed in the end. The cli tests were run again alone after two of the new ones were fixed; nothing else changed after the full run. `spec.js`: claude-tools, file-links, overview, recall and secret-filtering have no untraced scenario.

## Review Notes

Base 4ce279b9983ce6ee02ca9f0006e45c282c7b0216, with no changes of others in the working tree. Read each marked test against the WHEN and THEN of its scenario. Extended four tests (the project named in a search of all projects, a path given from a subfolder, a lookup by the old name, the newest decisions and the count by topic) and added six. In src only comments with markers were added. No independent review: only tests change and the verification passed.

## Blockers / Challenges

Two new tests read JSON without asking for it, which was a mistake in the tests.

## Commits

- f3f221e test: trace the specs of search and the agent side (ticket 02)

## Time Spent

2m (ticket-start.js to ticket-complete.js)
