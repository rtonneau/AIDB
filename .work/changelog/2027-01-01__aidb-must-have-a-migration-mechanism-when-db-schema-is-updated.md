---
bump: minor
floor: minor
---
- Later upgrades migrate the database in place, the per-user one and `local.db` of a repo database: step by step, changing only the state that differs. When a step fails, nothing is changed and the error names the step. The per-user database is still copied first.
