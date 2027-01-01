# Session hooks and reminders

## Purpose

Record sessions, show the overview and remind Claude to record decisions.

## Requirements

### Requirement: Session start and end

The hooks SHALL record session starts and ends and add new commits.

#### Scenario: start

- WHEN a session starts
- THEN Claude gets the session id and the overview, marked as records and not instructions

#### Scenario: compaction

- WHEN a session is compacted
- THEN the overview is shown again and no new start is recorded

#### Scenario: usage error in a hook

- WHEN a hook command cannot be parsed
- THEN it exits with code 1, so the prompt is not blocked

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
