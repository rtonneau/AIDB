# Session: cli-json-output

**Date:** 2026-12-29T08:20:41.857Z
**Status:** Grill phase complete
**Size:** High-risk

## Problem Statement

The command line prints text meant for people, so a script (the planned gps integration first) has to parse it. There is no stable machine-readable output.

## Context & Constraints

- **Current behavior:** every command prints plain text (`src/main.rs`); recall and overview build their text in `src/report.rs` and `src/overview.rs`, and record returns one sentence.
- **Pain point:** parsing that text breaks whenever the wording changes.
- **Dependencies:** text output without `--json`, the MCP tools, the hooks and the database stay as they are.
- **Tech stack:** Rust 2024, clap, serde and serde_json (already dependencies).

## Success Metrics

- `recall`, `record` (every subcommand), `sync` and `overview` accept `--json` and print one JSON object with `schemaVersion: 1`.
- Every other command refuses `--json` before doing anything.
- Text output and failures are unchanged, and `cargo test` passes.
- The contract is documented in `docs/json.md`.

## Architecture & Approach

A global `--json` flag. On success, one object on stdout with camelCase keys. Failures stay as text on stderr with a non-zero exit code.

- `recall`: `project` (null with `--all`), `decisions[]`, `others[]`, `truncated`. Each entry: `id, project, at, kind, noteType, title, body, topic, status, statusNote, replacedBy{id,title}, paths[{path, now, exists}]`, with complete bodies.
- `record`: `id`, `hidden` (a secret or private text was removed), `related[{id,title}]`.
- `sync`: `project`, `added`.
- `overview`: `project`, `events{count,first,last}`, `periods[]`, `lastSession`, `latest[]` (8), and complete, unclipped `decisionsInForce[]`, `notInForce[]`, `open[]`.

The text and JSON forms share the same queries, so they can't disagree about what is found.

## Assumptions & Trade-offs

Adding a field keeps `schemaVersion`; renaming or removing one raises it (the rule of gps's STATUS-JSON). Not included: JSON for `rebuild`, `purge`, `path`, `init`; JSON over MCP; anything on the gps side. Rollback: nothing in the database changes, so reverting the commits is enough.

## Open Questions

None.

## Notes

The design was approved with "Approve and run all" (`/gps auto`).
