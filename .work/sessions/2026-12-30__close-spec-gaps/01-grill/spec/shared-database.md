## ADDED Requirements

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
