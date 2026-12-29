# Implementation Plan

**Session:** gps-spec-events
**Date:** 2026-12-29T09:15:47.388Z

## Strategy

First change how events are named in the interface, then build the repo database on it, then keep it in step with git, turn it on, merge it, and put gps activity on top.

## Tickets Overview

- **Ticket 1:** ids are strings everywhere (JSON schemaVersion 2)
- **Ticket 2:** the repo database: committed events, local file, stable ids, replay
- **Ticket 3:** changes made by git, and purge
- **Ticket 4:** `init --repo` turns it on and copies the history
- **Ticket 5:** `aidb merge` and its setup as git merge driver
- **Ticket 6:** `aidb gps record`: activity, design decisions, recall and overview
- **Ticket 7:** `aidb gps import`

## Sequencing Rationale

Tickets 2 to 5 are the storage that activity is kept in. Ticket 7 reuses ticket 6's ids and storage.

## Risks & Mitigation

- **Risk:** the per-user database is damaged → **Mitigation:** a backup before the schema upgrade and an upgrade test from 0.3.0.
- **Risk:** two clones get different states from the same events → **Mitigation:** replay by sequence and id, and tests that compare states.
- **Risk:** a merge loses events → **Mitigation:** union by id, tested with real git, a failed merge writes nothing, and the driver is set on first use.
- **Risk:** private data is published with the committed file → **Mitigation:** no paths or project key in it, byte-level tests, and `init --repo` says what it copied.

## Assumptions

- No new dependency is needed.
- Two clones never make the same 8-character random id.
