## MODIFIED Requirements

### Requirement: Schema versions

The store SHALL upgrade an older database in place, changing only the state that differs, and MUST refuse a newer one.

#### Scenario: newer database

- WHEN the database was written by a later schema version
- THEN opening it fails and says a newer aidb is needed

#### Scenario: migrate without replay

- WHEN a database of schema version 5 or later is opened by a newer aidb
- THEN it is migrated step by step and its state equals what a rebuild gives

#### Scenario: migration fails

- WHEN a migration step fails
- THEN nothing is changed, the database keeps its old version, and an error names the step
