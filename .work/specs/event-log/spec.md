# Event log

## Purpose

Keep every project's history as events that are never edited, and derive the current state from them.

## Requirements

### Requirement: Append-only events

The store MUST refuse to update or delete a logged event, except through purge.

#### Scenario: direct change refused

- WHEN a program updates or deletes a row of the event log
- THEN the database refuses it

#### Scenario: atomic append

- WHEN an event is added
- THEN the event and the state derived from it are saved in one transaction

#### Scenario: invalid event refused

- WHEN an event lacks what its kind needs, such as a decision without a title or reason, or has an invalid time
- THEN nothing is recorded and an error names the problem

### Requirement: Rebuildable state

The store SHALL reproduce the same current state from the event log alone.

#### Scenario: rebuild

- WHEN the state is rebuilt
- THEN it equals the state before the rebuild

### Requirement: Purge

The store SHALL remove the text of an event and of its corrections for good, keeping how events relate.

#### Scenario: purge an event

- WHEN an event is purged
- THEN its text reads as purged, its files are cleared, and the old text is gone from the database files

#### Scenario: database in use

- WHEN another program is reading the database during a purge
- THEN the purge reports that a copy may remain on disk and asks to run it again

#### Scenario: unknown event

- WHEN the number to purge does not exist
- THEN an error is returned and nothing changes

### Requirement: Concurrent writers

The store MUST let several sessions write to the same database.

#### Scenario: two writers

- WHEN two processes write at the same time
- THEN the second waits for the first and both writes succeed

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

### Requirement: Outside views

The database SHALL offer the views projects, history, decisions, activity, requirements and specs, whose columns stay the same between versions.

#### Scenario: decisions in force

- WHEN another program queries the decisions view
- THEN each decision shows whether it is in force and what replaced it

#### Scenario: requirements in force

- WHEN another program queries the requirements view
- THEN each requirement version shows its capability, its name, its text, whether it is in force and its session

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
