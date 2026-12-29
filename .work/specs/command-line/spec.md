# Command line

## Purpose

Record, search and maintain the memory from a terminal.

## Requirements

### Requirement: Commands

The aidb program SHALL offer record, recall, overview, sync, rebuild, purge, path, init, mcp and hook.

#### Scenario: purge needs confirmation

- WHEN purge is run without --yes
- THEN nothing is removed

#### Scenario: text from standard input

- WHEN a reason, body or summary is given as a single dash
- THEN it is read from standard input, and empty input is refused

#### Scenario: recall without question

- WHEN recall is run with neither a query nor a path
- THEN it is refused

#### Scenario: commit of a record

- WHEN something is recorded from the command line
- THEN the checked-out commit is stored with it

### Requirement: Database location

The database SHALL be aidb/aidb.db in the local data folder unless --db or AIDB_PATH names another.

#### Scenario: show the path

- WHEN the path command is run
- THEN the database location is printed

### Requirement: JSON output

The record, recall, sync and overview commands SHALL accept --json and then print one JSON object with schemaVersion 1, documented in docs/json.md. Renaming or removing a field MUST raise the version.

#### Scenario: recall as JSON

- WHEN recall is run with --json
- THEN it prints the matching decisions and other entries as separate lists with their status and files

#### Scenario: record as JSON

- WHEN something is recorded or corrected with --json
- THEN it prints the new number, whether text was hidden and the related decisions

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
