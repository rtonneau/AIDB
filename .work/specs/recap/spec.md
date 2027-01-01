# Recap

## Purpose

Tell what happened in a project during a time range, session by session.

## Requirements

### Requirement: Range

A recap SHALL cover the time since the latest ended session of the project ended, unless a start or an end is given, which MAY be a date, a time or a span of days before now.

#### Scenario: no ended session

- WHEN no session of the project has ended
- THEN the recap covers the whole history

#### Scenario: empty range

- WHEN nothing was recorded or committed in the range
- THEN the recap says nothing happened since its start and shows the last session with its summary or digest

#### Scenario: given start

- WHEN a recap is asked since 7 days
- THEN only what happened in the last 7 days is listed

### Requirement: Sections and bound

A recap SHALL list the sessions that overlap the range, the decisions made, replaced or withdrawn, the problems and questions opened or resolved, the findings, the gps sessions that moved and the commits with their titles, and the text MUST stay within 8,000 characters and say how much it left out.

#### Scenario: long range

- WHEN the range holds more than fits
- THEN the text is within 8,000 characters and counts what it left out

### Requirement: Session digest

A session without a summary SHALL be shown with its digest: the commits made between its start and its end, or now while it is open, and the decisions, notes, corrections and gps steps recorded in it.

#### Scenario: session with commits and records

- WHEN a session without a summary made commits and recorded a decision
- THEN its digest counts the commits and names the decision

#### Scenario: open session

- WHEN a session has not ended
- THEN its digest counts the commits made until now

#### Scenario: session with a summary

- WHEN a session has a summary
- THEN the summary is shown instead of the digest
