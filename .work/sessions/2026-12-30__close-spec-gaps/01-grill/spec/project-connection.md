## ADDED Requirements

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
