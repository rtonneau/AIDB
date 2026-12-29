# Session: close-spec-gaps

**Date:** 2026-12-29T23:00:52.750Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

The living specs leave out behaviour that aidb already has, and most of their scenarios are not tied to a test. The spec map (`.work/specs/MAP.md`) finds 8 of the 13 specs partial. 62 of the 122 scenarios have no `scenario:` marker, so nothing shows whether a test still proves them.

## Context & Constraints

- **Current behavior:** 13 living specs hold 122 scenarios, 60 of them traced. The gaps of the 8 partial specs are listed in `.work/specs/MAP.md`.
- **Pain point:** A change can break undocumented behaviour, such as deleting the copies made before an upgrade on a purge, without going against any spec. For 62 scenarios it is not visible which test proves them, if any.
- **Dependencies:** The specs describe what the code does now. Application behaviour stays as it is, except for small bugs found on the way.
- **Tech stack:** Rust 2024, integration tests in `tests/*.rs` and unit tests in `src/`. A marker is a comment `// scenario: <capability>/<scenario name>` above a test.

## Success Metrics

- `spec.js` shows all 155 scenarios (122 existing, 33 new) as traced or as a trace gap with a reason in `.work/specs/TRACE-GAPS.md`.
- Every marker is on a test that checks what the scenario says.
- `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check` pass.

## Architecture & Approach

A spec delta adds 33 scenarios to 8 capabilities, all of them describing current behaviour. The work on tests is split by area in three tickets: the specs of the database, those of the search and the agent side, and those of the project and gps.

A marker goes on an existing test only when that test really checks the scenario. Otherwise the test is extended or a new one is written. A scenario that no test can check on purpose goes in `.work/specs/TRACE-GAPS.md` with its reason and evidence.

When a test shows that the code does not do what a spec says, a clear, low-risk bug is fixed in this session together with its test. Anything that needs a product decision or a larger change is reported to the user and left out.

## Assumptions & Trade-offs

- The limits that `docs/gps.md` calls not covered, such as a design that goes back to an earlier text, stay out of the specs, so that they don't become promises.
- `command-line`, `session-hooks`, `overview`, `file-links` and `project-identity` get markers and tests but no new requirement.
- The spec map is not refreshed in this session.

## Open Questions

None.

## Notes

- Decided with the user: trace every scenario and not only the new ones, complete all 8 partial specs, and fix small mismatches while reporting the rest.
