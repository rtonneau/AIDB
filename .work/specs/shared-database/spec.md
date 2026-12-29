# Shared Database

## Purpose

Let a repository carry its own memory in git, so that other clones and branches share it.

## Requirements

### Requirement: Repo database

After init --repo the project SHALL keep its authored events in event files under .work/aidb/events/, which git tracks, one event per line of JSON, and local data in a git-ignored file. aidb MUST add to an event file only while that file is not in HEAD, and MUST refuse an event file with a line it cannot read and a format version newer than it knows. aidb MUST raise the format version when it first stores an event that an older aidb cannot read. What aidb itself writes into the tracked files, such as file paths and the project, MUST NOT hold the checkout path, the home folder or the project key. Texts are kept as written, and recording MUST say when one mentions the checkout path or the home folder.

#### Scenario: opt in

- WHEN init --repo runs in a project with history in the per-user database
- THEN its authored events are copied to the repo database and the originals stay

#### Scenario: fresh clone

- WHEN aidb is used in a clone that has only the committed files
- THEN the authored events are all there and commits are read from git

#### Scenario: commits stay local

- WHEN only commits or session starts and ends are recorded
- THEN no committed file changes

#### Scenario: repo without opting in

- WHEN a project has no repo database
- THEN it uses the per-user database

#### Scenario: nothing local published

- WHEN history is recorded or copied into a repo database
- THEN aidb's own fields hold no checkout path, home folder or project key, and a text that mentions a local path is kept and reported

#### Scenario: uncommitted file

- WHEN two events are recorded with no commit between them
- THEN both are in the same event file

#### Scenario: committed file

- WHEN an event is recorded after the event file was committed
- THEN it is in a new event file and the committed one is unchanged

#### Scenario: unreadable line

- WHEN an event file holds a line that is not an event, such as a conflict marker
- THEN aidb names the file and line and records nothing

#### Scenario: requirements raise the format version

- WHEN the first requirement is stored in a repo database
- THEN the format version is raised, and an aidb that does not know it refuses the database and says a newer aidb is needed

### Requirement: Merging

Branches that record events SHALL merge with git alone, with no merge driver or other setup in a clone, and aidb MUST then show every event of every file once, with a purged copy winning over one that still has the text.

#### Scenario: both sides recorded

- WHEN two branches each recorded and are merged, rebased or squash merged
- THEN git reports no conflict and every event of both is there once

#### Scenario: purged on one side

- WHEN one side purged an event that the other did not change
- THEN the merged event is purged

#### Scenario: purged and corrected elsewhere

- WHEN one side purged an event that the other side corrected
- THEN on the next use the correction is purged too and the old text is not in the event files

#### Scenario: same event in two files

- WHEN two event files hold an event with one id
- THEN it is shown once, the same version in every clone

### Requirement: Stable ids

Events in a repo database MUST have short ids that stay the same after merges and in every clone.

#### Scenario: reference after merge

- WHEN a decision is replaced or corrected by its id after a merge
- THEN the id still names the same event

### Requirement: Compaction

aidb compact SHALL combine the event files into one with the same events, leaving the commit to the user. It MUST refuse on a branch other than the default one, or when event files have uncommitted changes.

#### Scenario: compact

- WHEN compact runs on the default branch with every event file committed
- THEN one event file holds all events, the others are removed and aidb shows the same history

#### Scenario: other branch

- WHEN compact runs on another branch
- THEN it is refused and no file changes

#### Scenario: uncommitted events

- WHEN compact runs while an event file is not committed
- THEN it is refused and no file changes

#### Scenario: merge after compaction

- WHEN a branch that only recorded is merged after a compaction
- THEN git reports no conflict and every event is there once

### Requirement: Interrupted and competing writes

A write to the event files MUST NOT leave history lost or purged text behind when it stops or meets another program.

#### Scenario: purge stopped halfway

- WHEN a purge stops after it wrote some of the event files
- THEN the next use removes the text from the others

#### Scenario: file can't be written

- WHEN a purge can't write its first file
- THEN no event file changes and an error says so

#### Scenario: files changed meanwhile

- WHEN git changes the event files while an event is being recorded
- THEN nothing is recorded and the error asks to try again

### Requirement: Purge in a repo database

Purge SHALL remove text from every event file, and MUST say that the git history can still hold it.

#### Scenario: git history

- WHEN an event is purged
- THEN the answer asks to commit the event files and says that git history still holds text committed before

#### Scenario: purge a commit

- WHEN the id to purge is that of a commit or of a session start or end
- THEN it is refused and nothing changes

#### Scenario: text about a purged event

- WHEN a correction would add text to a purged event
- THEN it is refused, and a change of its status without text is not

### Requirement: Local references

An event that names something outside the project MUST NOT carry that reference into an event file.

#### Scenario: file outside the project

- WHEN an event is recorded about a file outside the project
- THEN the event is stored without that file

#### Scenario: session id with a folder

- WHEN a session id holds the checkout path or the home folder
- THEN the event is refused
