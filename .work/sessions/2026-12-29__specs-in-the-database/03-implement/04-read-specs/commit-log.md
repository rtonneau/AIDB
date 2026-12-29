# Ticket 04: read-specs

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step (`cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && for s in ... marker loop`):
- `cargo test`: all pass (lib 12, cli 30, gps 33, shared 65, specs 24, store 17; 0 failed).
- `cargo clippy --all-targets -- -D warnings`: no warning.
- `cargo fmt --check`: no difference.
- Marker loop: no "no marker" line.

Correction pass 1: the same Verification Step, output in `.scratch/tests/2026-12-29__specs-in-the-database/evidence/ticket-04-verification-correction-1.txt`:
- `cargo test`: all pass (lib 12, cli 30, gps 33, shared 65, specs 25, store 17; 0 failed).
- `cargo clippy --all-targets -- -D warnings`: no warning.
- `cargo fmt --check`: no difference (after one `cargo fmt` of the new test).
- Marker loop: no "no marker" line.

## Review Notes

Parent, before implementation: base `7f23de4bd01e8b50efa3094367fecf68b843d5ae` on `feat/specs-in-the-database`. Pre-existing changes are gps's own session files only. Mode: delegate, requested model sonnet (hint medium), effort medium.

Checked each criterion against tests/specs.rs (both databases: list, one capability, unknown capability, JSON, nothing stored by reading, overview with and without specs), tests/cli.rs (`--json` refusal incl. gps record, record-specs, import, compact; recall requirements list; overview `specs` null). Not reviewed by anyone else.

Choices to confirm:
- The overview line and `specs` appear only when a requirement is in force; capabilities with none, or only withdrawn requirements, give no line and null.
- When two versions of one capability are in force after a merge, it is listed once (first by title, then purpose).
- A project with specs and no other entry shows the specs line instead of "Nothing is recorded for this project yet."
- src/report.rs and tests/gps.rs needed no change.
- docs/ and README.md are unchanged; ticket 05 documents them.

Parent, after the implementer: the Verification Step run again by the parent passes (181 tests, clippy and fmt clean, every marker found).

Review round 1 (independent reviewer, sonnet, effort medium, base `7f23de4bd01e8b50efa3094367fecf68b843d5ae`, the whole working tree diff; it ran nothing that writes):

- P2, `src/overview.rs:249` (`spec_counts`), `src/specs.rs:460` and `:487` (`capabilities`, `capability`): all three read only the `specs` view, which lists capability entries in force. After `aidb purge <capability id> --yes` the requirements stay in force and a later send with the same title and purpose does not store the capability again, so `aidb gps specs` leaves the capability out, `aidb gps specs <capability>` says it is not in force, and the overview does not count its requirements (no line at all when they are the only ones). Criterion 6 and `overview/project with specs`. **Accepted.**
- Everything else checked by the reviewer: nothing to report, and no code that no criterion needs.

Correction pass 1 of 1 (started after this note), remaining work for the implementer:

1. A capability whose title and purpose were purged and that still has requirements in force is listed by `aidb gps specs`, shown by `aidb gps specs <capability>` with its requirements, and counted by the overview with its requirements, in text and JSON. Its title and purpose are shown as purged (empty in JSON, by the way purged text is shown elsewhere). The `specs` view of ticket 1 keeps its columns; change what it selects only if that is the smallest way.
2. A test that purges only the capability version and checks the list, the single capability, and the overview line and its JSON.
3. Run the Verification Step again, keep its output in the scratch `evidence/` folder and add the result under Local Test Result.

Correction pass 1, done:
- P2 fixed in `Store::capabilities` (src/specs.rs): it adds the capabilities that have requirements in force and none of their own in force; `capability` and the overview count go through it. The `specs` view is unchanged.
- Title and purpose are `""` in JSON, as the remaining work says, and `[purged]` in text. Elsewhere purged text reads `[purged]` in JSON too: the parent's wording can be read either way.
- New test `a_capability_whose_title_and_purpose_were_purged_keeps_its_requirements` (tests/specs.rs), per-user and repo database.
- Limit: a capability is taken as purged whenever it has requirements in force and no capability version in force. A merge of a branch that removed the capability with one that added a requirement to it would show it the same way until the next send. Not tested.

Parent, after correction pass 1: the Verification Step run again by the parent passes (182 tests: 12, 30, 33, 65, 25, 17; clippy and fmt clean; every marker found).

Review round 2 (fresh independent reviewer, sonnet, effort medium, same base, the whole diff): the P2 of round 1 is resolved. One new finding:

- P3, `src/specs.rs:480-487`: in a repo database, when one branch removes a capability and another adds a requirement to it, the merged database lists that capability with `[purged]` as title and purpose until the next send, although nothing was purged, and `aidb gps specs <capability>` shows it. **Not fixed, recorded as a known limit**: the correction pass of this ticket is used, the state lasts until the next send (every session start and finish sends), no requirement text is wrong, and the exact test needs the capability of a purged version, which a purged version does not keep. Ticket 5 documents it.

Acceptance: criteria met, verification seen passing by the parent, no unresolved finding that blocks.

## Blockers / Challenges

None

## Commits

- ceefabb feat: read the stored specs with gps specs and count them in the overview (ticket 04)

## Time Spent

23m (ticket-start.js to ticket-complete.js)
