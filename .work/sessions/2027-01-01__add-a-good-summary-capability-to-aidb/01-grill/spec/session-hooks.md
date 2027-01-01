## MODIFIED Requirements

### Requirement: Reminders

The system SHALL remind Claude on a new message or a new commit, only when nothing was recorded or reminded in the last 10 minutes, except that a commit SHALL still remind to record a session summary when the session recorded no summary and was not reminded in the last 10 minutes.

#### Scenario: young session

- WHEN a session started less than 10 minutes ago
- THEN a message gives no reminder, but a commit still can

#### Scenario: command that made no commit

- WHEN a command looks like a commit but adds none
- THEN there is no reminder

#### Scenario: commit without summary

- WHEN a commit is made in a session that recorded a decision but no summary in the last 10 minutes
- THEN the reminder asks for a session summary
