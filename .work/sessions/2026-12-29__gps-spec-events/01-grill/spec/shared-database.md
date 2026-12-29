## Purpose

Let a repository carry its own memory in git, so that other clones and branches share it.

## ADDED Requirements

### Requirement: Repo database
After init --repo the project SHALL keep its authored events in .work/aidb/aidb.db, which git tracks, and local data in a git-ignored file. The tracked file MUST NOT hold the checkout path, the home folder or the project key.

#### Scenario: opt in
- WHEN init --repo runs in a project with history in the per-user database
- THEN its authored events are copied to the repo database and the originals stay

#### Scenario: fresh clone
- WHEN aidb is used in a clone that has only the committed database
- THEN the authored events are all there and commits are read from git

#### Scenario: commits stay local
- WHEN only commits or session starts and ends are recorded
- THEN the committed file does not change

#### Scenario: repo without opting in
- WHEN a project has no repo database
- THEN it uses the per-user database

#### Scenario: nothing local published
- WHEN history is recorded or copied into a repo database
- THEN the tracked file holds no checkout path, home folder or project key

### Requirement: Merging
aidb merge MUST give the union of the events of both sides, and aidb SHALL set it up as git's merge driver for the file on init and on first use in a clone.

#### Scenario: both sides recorded
- WHEN two branches each recorded and are merged
- THEN every event of both is there once

#### Scenario: purged on one side
- WHEN one side purged an event that the other still has
- THEN the merged event is purged

#### Scenario: purged and corrected elsewhere
- WHEN one side purged an event that the other side corrected
- THEN the correction is purged too and the old text is not in the merged file

#### Scenario: clone without setup
- WHEN aidb is first used in a clone
- THEN the merge driver is configured in it

#### Scenario: unreadable side
- WHEN one of the files cannot be read as a repo database
- THEN the merge fails and changes nothing

### Requirement: Stable ids
Events in a repo database MUST have short ids that stay the same after merges and in every clone.

#### Scenario: reference after merge
- WHEN a decision is replaced or corrected by its id after a merge
- THEN the id still names the same event
