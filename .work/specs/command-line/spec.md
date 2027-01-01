# Command line

## Purpose

Record, search and maintain the memory from a terminal.

## Requirements

### Requirement: Commands

The aidb program SHALL offer record, recall, overview, recap, sync, rebuild, purge, path, init, mcp and hook.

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

The per-user database SHALL be aidb/aidb.db in the local data folder unless --db or AIDB_PATH names another, and a project with a repo database MUST use that one instead.

#### Scenario: show the path

- WHEN the path command is run
- THEN the location of the database in use is printed

### Requirement: JSON output

The record, recall, sync, overview, recap and gps specs commands SHALL accept --json and then print one JSON object with schemaVersion 2, documented in docs/json.md, where every id is a string. Renaming or removing a field, or changing its type, MUST raise the version.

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

#### Scenario: recap as JSON

- WHEN recap is run with --json
- THEN it prints every section of the range as data, with nothing left out

#### Scenario: unsupported command

- WHEN another command is given --json
- THEN it is refused before doing anything

#### Scenario: failure with JSON

- WHEN a command with --json fails
- THEN the error is text on stderr, nothing is printed on stdout and the exit code is not zero

### Requirement: gps and compact commands

The aidb program SHALL also offer gps record, gps import, gps record-specs, gps specs and compact.

#### Scenario: compact from the command line

- WHEN compact is run in a project without a repo database
- THEN it is refused and nothing changes

#### Scenario: specs from standard input

- WHEN gps record-specs is run
- THEN it reads the specs from standard input and says what it stored
