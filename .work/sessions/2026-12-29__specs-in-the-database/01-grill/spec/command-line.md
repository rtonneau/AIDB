## MODIFIED Requirements

### Requirement: gps and compact commands

The aidb program SHALL also offer gps record, gps import, gps record-specs, gps specs and compact.

#### Scenario: compact from the command line

- WHEN compact is run in a project without a repo database
- THEN it is refused and nothing changes

#### Scenario: specs from standard input

- WHEN gps record-specs is run
- THEN it reads the specs from standard input and says what it stored

### Requirement: JSON output

The record, recall, sync, overview and gps specs commands SHALL accept --json and then print one JSON object with schemaVersion 2, documented in docs/json.md, where every id is a string. Renaming or removing a field, or changing its type, MUST raise the version.

#### Scenario: recall as JSON

- WHEN recall is run with --json
- THEN it prints the matching decisions, requirements and other entries as separate lists with their status and files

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
