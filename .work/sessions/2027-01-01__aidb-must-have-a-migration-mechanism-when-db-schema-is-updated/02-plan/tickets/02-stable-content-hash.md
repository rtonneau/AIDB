# Ticket 02: stable-content-hash

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] The hash of the event files in `progress.content` (`hash()` in `src/shared.rs`) is computed over the same bytes with a function that every aidb build gives the same result for, for example the FNV-1a that ids already use, instead of `DefaultHasher`
- [ ] When the stored content equals the old `DefaultHasher` hash of the current files, `refresh()` rewrites it to the new hash in place, without re-copying or rebuilding
- [ ] When the files changed (git brought or removed events), `refresh()` still re-copies as today; a test shows it
- [ ] A test pins the new hash of a fixed input, so a change to the function fails the test
- [ ] Any other use of `hash()` (for example `written` in `progress`) follows the same rule, and the existing tests in `tests/shared.rs` pass unchanged

**Files to Touch:**
- `src/shared.rs`
- `tests/shared.rs`

**Verification Step:**

Run:
```bash
cargo test
```

Expected:
All tests pass, including the new hash tests.

**Notes:**

The doc comment at `src/shared.rs:617` says that "a newer Rust may give another one, which only costs a refresh": a refresh is a full re-copy and rebuild of the repo project, which is the rescan this session removes. This changes no schema version: `progress` keeps its columns.
