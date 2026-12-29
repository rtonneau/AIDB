# Connecting a project

## Purpose

Add AIDB to a project's Claude Code settings and take it out again.

## Requirements

### Requirement: Init

Init SHALL add the hooks, the MCP server and a short guide, keep everything else in those files, and then sync commits.

#### Scenario: run again

- WHEN init runs in a project that is already connected
- THEN nothing is duplicated and older aidb hooks are replaced

#### Scenario: not on the path

- WHEN aidb is not on the PATH
- THEN init refuses and says how to install it

#### Scenario: unreadable file

- WHEN one of the files cannot be understood
- THEN no file is changed

#### Scenario: home folder

- WHEN init is run in the home folder
- THEN it is refused

### Requirement: Undo

Init with --undo SHALL remove only what aidb added.

#### Scenario: undo

- WHEN the connection is undone
- THEN other settings stay, files left empty are removed and the recorded history stays
