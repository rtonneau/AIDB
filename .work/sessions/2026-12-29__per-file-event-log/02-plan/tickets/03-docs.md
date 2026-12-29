# Ticket 03: docs

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] README describes the event files, merging with plain git, purge and compaction conflicts and how to resolve them, `compact`, what is published and how to leave; nothing about `aidb.db` in the repository or a merge driver remains.
- [ ] `docs/gps.md` describes merging without a driver.
- [ ] The unreleased fragment `.work/changelog/2026-12-29__gps-spec-events.md` describes the event files and `compact` instead of `aidb.db` and `aidb merge`.

**Files to Touch:**
- `README.md`
- `docs/gps.md`
- `.work/changelog/2026-12-29__gps-spec-events.md`

**Verification Step:**

Run:
```bash
! git grep -n -i -e "aidb merge" -e "merge driver" -e "\.work/aidb/aidb\.db" -e "merge\.aidb" -- README.md docs src .work/changelog && grep -q "aidb compact" README.md && grep -q "\.work/aidb/events" README.md
```

Expected:
No output, exit code 0.

**Notes:**

- The per-user database is still called `aidb.db`; keep what is said about it.
- For a purge conflict, keep the purged lines. For a modify/delete conflict after a compaction, keeping the purged file is safe.
