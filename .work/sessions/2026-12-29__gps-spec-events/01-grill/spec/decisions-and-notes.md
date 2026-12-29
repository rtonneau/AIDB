## MODIFIED Requirements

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
