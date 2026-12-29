# Decisions, notes and sessions

## Purpose

Record what was decided and why, what was found, and how these change over time.

## Requirements

### Requirement: Decisions

A decision MUST have a title and a reason, and MAY have a topic, files, and a decision it replaces.

#### Scenario: record a decision

- WHEN a decision is recorded
- THEN it gets an id and is in force

#### Scenario: replace while recording

- WHEN a decision is recorded as replacing an earlier one of the same project
- THEN the earlier one is marked replaced by the new id

#### Scenario: already replaced

- WHEN the decision to replace was already replaced
- THEN the record is refused and names the newer decision

#### Scenario: related decisions

- WHEN a decision is recorded without replacing anything and others in force share its topic or title words
- THEN up to three of them are listed with how to mark one as replaced

### Requirement: Notes

A note SHALL be a finding, a problem or a question.

#### Scenario: note status

- WHEN a note is recorded
- THEN a finding is noted and a problem or question is open

### Requirement: Corrections

The system SHALL correct a decision or note with a new event, never by editing the original event.

#### Scenario: amend

- WHEN a decision or note is amended
- THEN only the given title, body, topic or files change, and search finds the new text

#### Scenario: withdraw

- WHEN a decision or note is withdrawn
- THEN it is marked withdrawn with the reason

#### Scenario: resolve

- WHEN a problem or question is resolved
- THEN it is marked resolved, and resolving anything else is refused

#### Scenario: replaced by a recorded decision

- WHEN a decision is marked as replaced by another one
- THEN it is refused unless the other is a different decision in force in the same project

#### Scenario: wrong target

- WHEN the target does not exist, belongs to another project, or is a commit
- THEN the correction is refused

### Requirement: Sessions

The system SHALL keep the start, end and last summary of each session.

#### Scenario: last summary counts

- WHEN several summaries are recorded for one session
- THEN the latest is the session's summary

#### Scenario: end without summary

- WHEN a session that has a summary ends without one
- THEN the summary is kept

#### Scenario: resumed session

- WHEN a session that ended starts again
- THEN it is no longer marked ended

### Requirement: Limits of a correction

Only a decision or a note SHALL be corrected by hand, and a correction MUST change something.

#### Scenario: text from a spec

- WHEN the target is a requirement or a capability of a living spec
- THEN the correction is refused

#### Scenario: gps step

- WHEN the target is a gps step
- THEN the correction is refused

#### Scenario: empty amendment

- WHEN an amendment gives nothing to change, or an empty title
- THEN it is refused
