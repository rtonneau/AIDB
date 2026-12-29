## ADDED Requirements

### Requirement: Copy before an upgrade

The per-user database MUST be copied next to itself before its schema is upgraded.

#### Scenario: upgrade

- WHEN a database of an older schema version is opened
- THEN a copy named after the old version is made first

#### Scenario: copy fails

- WHEN the copy can't be made
- THEN the database is not upgraded and an error says so

#### Scenario: purge after an upgrade

- WHEN aidb purge removes a text
- THEN the copies are deleted too and the answer names them
