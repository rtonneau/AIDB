# Ticket 06: gps-record

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] `gps-activity/record a step`: `aidb gps record` reads `{schemaVersion: 1, session, event, at, phase, detail, size, design: {title, reason}, spec: [{capability, added, modified, removed, renamed}]}` from standard input; recall finds it by session, ticket, capability or requirement name
- [ ] `gps-activity/sent twice`: the id of a step is derived from session, event, time and ticket, so a repeat stores nothing
- [ ] `gps-activity/stored on two branches`: tested with a real `git merge`
- [ ] `gps-activity/invalid input`: nothing is stored, the error names the field, exit code not zero
- [ ] `gps-activity/design recorded` and `gps-activity/small work`: one decision with topic `gps` and an id derived from the session for a Standard or High-risk design, none for Small; a changed design amends it, with an id derived from session and new text
- [ ] `overview/session in progress`: up to 5 unfinished sessions with their phase and a count of the rest, in text (within 4,000 characters) and complete in JSON; ticket steps are not in the latest events
- [ ] Secrets in any field are hidden
- [ ] It works with the per-user database too, which is first copied with `VACUUM INTO` before its schema is upgraded; a database made by version 0.3.0 upgrades with its state unchanged; `purge` deletes that backup and says so
- [ ] `docs/gps.md` documents the input, and `docs/json.md` the overview's new field and the `activity` kind

**Files to Touch:**
- `src/event.rs`
- `src/gps.rs`
- `src/store.rs`
- `src/shared.rs`
- `src/recall.rs`
- `src/overview.rs`
- `src/main.rs`
- `tests/gps.rs`
- `docs/gps.md`
- `docs/json.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --test gps
```

Expected:
All checks pass with no warnings, and the tests named in the criteria exist and run.

**Notes:**

The event names are gps's history names; accept names that are not known. `command-line/gps and merge commands` is met by this ticket and tickets 5 and 7 together.
