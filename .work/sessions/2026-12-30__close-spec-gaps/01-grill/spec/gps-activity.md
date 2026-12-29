## ADDED Requirements

### Requirement: Changed design

A later design of a session SHALL amend the decision of that session and MUST NOT make a second one.

#### Scenario: new design

- WHEN a step newer than every step that had a design brings a design that differs from the one gps gave last
- THEN the decision is amended with it

#### Scenario: older step arrives late

- WHEN a step older than one that had a design brings another design
- THEN the step is stored and the decision stays as it is

#### Scenario: corrected by hand

- WHEN the decision was amended by hand and gps sends the same design again
- THEN the correction by hand stays

#### Scenario: purged step or design

- WHEN a step or the decision was purged and the step is sent again
- THEN the purged text does not come back

### Requirement: What import reads

Import SHALL read session files only inside .work/sessions/, and MUST hide secrets in a file before it takes the file apart.

#### Scenario: session without a history

- WHEN a session of an older gps has no history
- THEN its steps are made from the times that it kept

#### Scenario: private text across sections

- WHEN a private tag opens in one section of a session file and closes in another
- THEN nothing between them is stored

#### Scenario: link out of the sessions

- WHEN a session file or .work/sessions/ itself is a link that leads outside
- THEN it is not read and an error names it
