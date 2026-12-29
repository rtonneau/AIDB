## ADDED Requirements

### Requirement: Ids

The tools SHALL accept an id as text, with or without a leading #, or as a number.

#### Scenario: forms of an id

- WHEN an id is given in any of these forms
- THEN it names the same entry

#### Scenario: unknown id

- WHEN no entry has the id
- THEN the call is refused and the error names the id

### Requirement: Session summary

A session_summary MUST name its session.

#### Scenario: summary without session

- WHEN record is called with a session_summary and no session
- THEN it is refused
