## ADDED Requirements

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
