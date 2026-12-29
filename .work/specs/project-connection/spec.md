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

### Requirement: Init with a repo database

Init with --repo SHALL also prepare git for the event files, and MUST refuse before it writes anything when they could not be shared.

#### Scenario: git settings

- WHEN init --repo runs
- THEN .gitignore leaves out the local database and .gitattributes keeps git from changing event files

#### Scenario: event files not shared

- WHEN the folder is not in a git repository, or git ignores the event files
- THEN init is refused, names the cause and changes no file

#### Scenario: report of the copy

- WHEN history was copied
- THEN the answer counts what was copied and asks to review it before the commit

#### Scenario: undo with a repo database

- WHEN the connection is undone
- THEN the repo database and its git settings stay, and the answer says that the project still uses it
