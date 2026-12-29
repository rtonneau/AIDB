# Secret filtering

## Purpose

Keep secrets out of a log that cannot be edited later.

## Requirements

### Requirement: Marked text

Text between private tags MUST be replaced before it is saved.

#### Scenario: unclosed tag

- WHEN a private tag is never closed
- THEN everything after it is hidden

### Requirement: Known formats

Private keys, well-known token formats, signed web tokens, passwords in web addresses and assignments such as PASSWORD=value MUST be replaced before they are saved.

#### Scenario: placeholder values

- WHEN an assignment holds a variable or placeholder, such as $DB_PASSWORD
- THEN it is left as it is

#### Scenario: caller is told

- WHEN text was hidden while recording
- THEN the answer says that it was left out

### Requirement: Where it applies

Secrets MUST be hidden in everything that a person, an agent or git wrote, not only in titles and texts.

#### Scenario: paths and commits

- WHEN a file path or a commit title holds a secret
- THEN it is replaced before it is saved

#### Scenario: field names of a step

- WHEN the name of a field in the details of a gps step holds a secret
- THEN it is replaced before it is saved
