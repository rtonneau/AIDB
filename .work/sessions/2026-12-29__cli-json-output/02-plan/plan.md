# Implementation Plan

**Session:** cli-json-output
**Date:** 2026-12-29T08:23:11.162Z

## Strategy

Add the flag and the shared envelope with the two simplest outputs (record, sync), then recall, then overview. Each ticket leaves the commands it covers working and documented, and every command without JSON support yet refuses the flag.

## Tickets Overview

- **Ticket 1:** the `--json` flag, its refusal elsewhere, and JSON for `record` and `sync`
- **Ticket 2:** JSON for `recall`
- **Ticket 3:** JSON for `overview`

## Sequencing Rationale

Ticket 1 builds the flag, the envelope and `docs/json.md`; tickets 2 and 3 only add a shape each.

## Risks & Mitigation

- **Risk:** the refactoring changes the text output or the MCP answers → **Mitigation:** existing tests stay unchanged, and text and JSON are built from the same queries.
- **Risk:** a shape is published that is hard to change → **Mitigation:** `schemaVersion`, and tests that check the exact field names.

## Assumptions

- `serde` and `serde_json` are enough; no new dependency.
