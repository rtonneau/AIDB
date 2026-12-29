# Implementation Plan

**Session:** close-spec-gaps
**Date:** 2026-12-29T23:03:28.702Z

## Strategy

Go through the capabilities area by area. For each scenario, read the test that seems to cover it, add its marker when the test really checks the scenario, and extend it or write a new test when it does not. The tests need no new helpers: `tests/store.rs` works on the store, `tests/cli.rs` on the program and its tools, `tests/shared.rs`, `tests/gps.rs` and `tests/specs.rs` on their areas.

## Tickets Overview

- **Ticket 1:** Trace the specs of the database: event-log, decisions-and-notes and shared-database.
- **Ticket 2:** Trace the specs of the search and the agent side: recall, file-links, claude-tools, secret-filtering and overview.
- **Ticket 3:** Trace the specs of the project and gps: gps-activity, project-connection, project-identity, session-hooks and command-line.

## Sequencing Rationale

The database comes first because the other areas build on it, and a bug found there could change what the later tests expect. The tickets are otherwise independent.

## Risks & Mitigation

- **Risk:** A marker is put on a test that does not check the scenario → **Mitigation:** read each test against the WHEN and THEN before marking it, and extend it when a part is missing.
- **Risk:** A new test uncovers a bug → **Mitigation:** fix it when it is small and clear, otherwise report it and leave it out.
- **Risk:** Some conditions are hard to produce on Windows, such as links and the home folder → **Mitigation:** use a condition that works on each system, or record a trace gap with its reason.

## Assumptions

- The delta scenarios are merged into the living specs at finish, so `spec.js` shows them as traced only then. `spec.js coverage` and a search for the markers check them before.
