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
