## ADDED Requirements

### Requirement: gps and merge commands
The aidb program SHALL also offer gps record, gps import and merge.

#### Scenario: merge from git
- WHEN git runs merge with the three files
- THEN the result is written over the current side's file

## MODIFIED Requirements

### Requirement: JSON output
The record, recall, sync and overview commands SHALL accept --json and then print one JSON object with schemaVersion 2, documented in docs/json.md, where every id is a string. Renaming or removing a field, or changing its type, MUST raise the version.

#### Scenario: recall as JSON
- WHEN recall is run with --json
- THEN it prints the matching decisions and other entries as separate lists with their status and files

#### Scenario: record as JSON
- WHEN something is recorded or corrected with --json
- THEN it prints the new id, whether text was hidden and the related decisions

#### Scenario: sync as JSON
- WHEN sync is run with --json
- THEN it prints the project and the number of commits added

#### Scenario: overview as JSON
- WHEN overview is run with --json
- THEN it prints the overview's sections as data, with complete decision and problem lists

#### Scenario: unsupported command
- WHEN another command is given --json
- THEN it is refused before doing anything

#### Scenario: failure with JSON
- WHEN a command with --json fails
- THEN the error is text on stderr, nothing is printed on stdout and the exit code is not zero

### Requirement: Database location
The per-user database SHALL be aidb/aidb.db in the local data folder unless --db or AIDB_PATH names another, and a project with a repo database MUST use that one instead.

#### Scenario: show the path
- WHEN the path command is run
- THEN the location of the database in use is printed
