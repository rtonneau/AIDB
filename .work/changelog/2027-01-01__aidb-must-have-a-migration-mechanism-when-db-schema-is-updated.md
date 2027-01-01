---
bump: minor
floor: minor
---
- Later schema upgrades migrate the database in place, the per-user one and the `local.db` of a repo database. They go step by step and change only the state that differs, instead of replaying every event. When a step fails, nothing is changed and the error names the step. The per-user database is still copied first.
- A repo database is no longer copied again from its event files after an aidb built with a newer Rust, because aidb now hashes the event files the same way in every build.
