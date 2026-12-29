# Implementation Plan

**Session:** specs in the database
**Date:** 2026-12-29T20:13:07.415Z

## Strategy

Store first, link second, read third. Ticket 1 adds the Requirement version as an event and entry, the `gps record-specs` command, the recall group and the schema upgrade, in the per-user database only. Ticket 2 lets event files hold these events and raises the format version, which is the part that is hard to undo and gets its own review. Ticket 3 gives gps steps their Spec link. Ticket 4 adds the reading side: `gps specs` and the overview line. Ticket 5 documents all of it and runs the live check on scratch copies of this repository and of grognon.

## Tickets Overview

- **Ticket 1:** `aidb gps record-specs` stores the living specs as Requirement versions in the per-user database, with the schema upgrade, the SQL views and their own group in recall.
- **Ticket 2:** A repo database keeps Requirement versions in its event files, raises its format version, and merges them.
- **Ticket 3:** gps steps, stored before or from now on, are linked to the spec files of the capabilities they change.
- **Ticket 4:** `aidb gps specs` lists and shows the stored specs, and the overview counts them.
- **Ticket 5:** Docs for the new commands and the upgrade, and a live run with evidence.

## Sequencing Rationale

Ticket 1 defines the event and the one schema upgrade (version 4), which rebuilds the state of both kinds of database; tickets 2 to 4 rely on both. Ticket 2 comes right after it because the event-file format depends on the final shape of the event. Ticket 3 only needs the rebuild of the upgrade and the recall group of ticket 1. Ticket 4 reads what tickets 1 and 2 store. Ticket 5 needs every command to exist.

## Risks & Mitigation

- **Risk:** Requirement events reach committed event files and an older aidb fails on a line it cannot read → **Mitigation:** `.work/aidb/format` is raised to 2 before the first requirement line is written, which aidb 0.4.0 already refuses with "needs a newer aidb"; checked live with the installed 0.4.0 in ticket 5.
- **Risk:** The schema upgrade damages the user's per-user database → **Mitigation:** it is copied to `aidb.db.v3.bak` before the upgrade, as version 3 did; a test opens a version 3 database and compares its entries before and after, and ticket 5 does the same on the imported history of grognon.
- **Risk:** The same specs produce new versions on every send (line endings, hidden secrets, order) → **Mitigation:** texts are compared as they are stored, after line endings, outer whitespace and secrets are handled; "nothing changed" is tested with CRLF input and with a secret.
- **Risk:** A wrong send withdraws every requirement → **Mitigation:** nothing is deleted: withdrawn versions stay, and the next correct send stores them again in force.
- **Risk:** A send that fails part of the way leaves half of it in committed files → **Mitigation:** in a repo database the lines of a send are written together after everything was checked (ticket 2).
- **Risk:** Live checks touch the user's real database → **Mitigation:** every live command sets `AIDB_PATH` to a file in `.scratch/`, uses the built binary by path, and nothing is installed.

## Assumptions

- gps sends requirement text that it rendered itself, so aidb treats it as opaque markdown.
- Capability names are folder names of `.work/specs/`.
- `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` are the project's checks; there is no CI workflow in this repository.
- The version stays 0.4.0 in this session; `/gps release` sets 0.5.0.
- The plan check added two scenarios to the `gps-activity` delta (`many requirements`, `purged version`) and a MODIFIED `JSON output` requirement to the `command-line` delta; they refine the approved design and are shown with the tickets.
