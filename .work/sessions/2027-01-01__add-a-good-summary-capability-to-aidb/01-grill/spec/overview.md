## MODIFIED Requirements

### Requirement: Contents

The overview SHALL show the event count and date range, events per month or year, the three most recent sessions each with its summary or else its digest, the latest events, the decisions in force, what is no longer in force and the open problems and questions.

#### Scenario: empty project

- WHEN nothing is recorded for the project
- THEN the overview says so

#### Scenario: session without summary

- WHEN a recent session has no summary
- THEN the overview shows its digest
