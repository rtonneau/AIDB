# Project identity and commits

## Purpose

Know which project a folder belongs to and bring in its git history.

## Requirements

### Requirement: Project key

The project key SHALL be the origin remote address, or the repository's full path when there is no origin.

#### Scenario: same remote written two ways

- WHEN one repository is addressed by HTTPS and by SSH
- THEN both give the same key, with a lowercase host and without the .git suffix

#### Scenario: credentials in the address

- WHEN the remote address holds a user name or token
- THEN the key does not contain it

#### Scenario: worktrees

- WHEN a folder is a worktree of a repository
- THEN it belongs to the same project as the main checkout

### Requirement: History follows a new remote

The system MUST NOT split a project's history when it gets its first remote.

#### Scenario: remote added later

- WHEN events were recorded under the path and the project then gets an origin
- THEN they move to the remote key on the next use

### Requirement: Commit sync

The system SHALL record the commits of the current branch that are not recorded yet.

#### Scenario: sync twice

- WHEN sync runs again with no new commit
- THEN no commit is added

#### Scenario: outside a repository

- WHEN the folder has no commits or is not a git repository
- THEN sync adds nothing
