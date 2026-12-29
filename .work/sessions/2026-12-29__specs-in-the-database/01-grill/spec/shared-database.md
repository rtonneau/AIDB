## MODIFIED Requirements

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
