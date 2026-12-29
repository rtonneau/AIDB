## ADDED Requirements

### Requirement: Where it applies

Secrets MUST be hidden in everything that a person, an agent or git wrote, not only in titles and texts.

#### Scenario: paths and commits

- WHEN a file path or a commit title holds a secret
- THEN it is replaced before it is saved

#### Scenario: field names of a step

- WHEN the name of a field in the details of a gps step holds a secret
- THEN it is replaced before it is saved
