# Ticket 02: json-recall

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` passed: 9 unit, 27 cli, 17 store tests, no clippy warnings (.scratch/tests/2026-12-29__cli-json-output/02-verify.log).

## Review Notes

Base 00677733772d5ec679f78d21a3039df34a238907. The text pin test passed before the change and still passes. The text-query path now fetches one extra row and cuts to the limit inside find, so no new 'more' line can appear. Diff checked against every criterion. Inline run, so no independent reviewer.

## Blockers / Challenges

None

## Commits

- 08e6692 feat: JSON output for recall (ticket 02)

## Time Spent

1m (ticket-start.js to ticket-complete.js)
