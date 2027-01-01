## ADDED Requirements

### Requirement: Session summaries

Recall SHALL search the latest summary of each session among the other entries, and MUST NOT find an earlier summary of the same session.

#### Scenario: summary found

- WHEN a query matches a session's summary
- THEN the summary is listed with its session

#### Scenario: summary replaced

- WHEN a session recorded a newer summary
- THEN only the newer one is found
