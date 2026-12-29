# Gps Activity

## Purpose

Keep what gps does during spec-driven development with the project's memory.

## Requirements

### Requirement: Recording a step

aidb gps record SHALL store one gps step given as JSON on standard input, with its session, time, details and spec changes.

#### Scenario: record a step

- WHEN gps sends a step
- THEN recall finds it by its session, ticket, capability or requirement

#### Scenario: sent twice

- WHEN the same step is sent again or also imported
- THEN it is stored once

#### Scenario: stored on two branches

- WHEN two branches store the same step with different details and are merged
- THEN one of them is kept, the same one in every clone

#### Scenario: invalid input

- WHEN the input is not as documented
- THEN nothing is stored and an error says why

### Requirement: Import

aidb gps import SHALL add the steps found in .work/sessions/ that are not stored yet.

#### Scenario: backfill

- WHEN import runs on a repository with finished sessions
- THEN their steps, designs and spec changes are stored

#### Scenario: unreadable session

- WHEN one session cannot be read
- THEN it is reported and the others are imported

### Requirement: Design decisions

An approved Standard or High-risk design SHALL become one decision.

#### Scenario: design recorded

- WHEN the design of such a session is recorded
- THEN one decision in force holds its title and reason

#### Scenario: small work

- WHEN the session is Small
- THEN no decision is made

### Requirement: Spec links

A step that changes requirements SHALL be linked to the spec file of each capability it names, .work/specs/<capability>/spec.md.

#### Scenario: lookup by spec file

- WHEN recall is asked about the spec file of a capability, or a folder that holds it
- THEN it finds the steps that changed that capability

#### Scenario: steps stored before

- WHEN a step was stored by an aidb that made no such link
- THEN it has the link after the upgrade

#### Scenario: design decision

- WHEN a step that changes requirements brings the design of its session
- THEN the decision is linked to the same spec files

#### Scenario: many requirements

- WHEN a capability has more requirements in force than recall shows
- THEN recall still shows the steps and decisions about its spec file, and lists the requirements apart

### Requirement: Storing the living specs

aidb gps record-specs SHALL make the stored requirements of the project equal to the living specs given as JSON on standard input, and MUST store only what differs.

#### Scenario: first time

- WHEN specs are sent for a project that has none stored
- THEN each requirement is stored in force with its text, and each capability with its title and purpose

#### Scenario: nothing changed

- WHEN the same specs are sent again
- THEN nothing is stored

#### Scenario: changed requirement

- WHEN the text of a requirement differs from the stored one
- THEN a new version is in force and the earlier one is kept as replaced

#### Scenario: removed requirement

- WHEN a stored requirement or capability is not in what is sent
- THEN it is kept as withdrawn

#### Scenario: renamed requirement

- WHEN the input names a requirement that was renamed
- THEN the version with the new name replaces the one with the old name

#### Scenario: session known

- WHEN the input names a gps session
- THEN what is stored belongs to that session

#### Scenario: invalid specs

- WHEN the input is not as documented
- THEN nothing is stored and an error says why

#### Scenario: specs stored on two branches

- WHEN two branches stored the same version of a requirement and are merged
- THEN it is stored once

#### Scenario: changed on two branches

- WHEN two branches stored different versions of one requirement and are merged
- THEN the next send leaves one version in force

#### Scenario: purged version

- WHEN a version was purged and the same text is sent again
- THEN it is not stored again, and a changed text is stored as a new version

### Requirement: Reading the specs

aidb gps specs SHALL list the capabilities of the project, and with the name of a capability SHALL show its requirements in force.

#### Scenario: list of capabilities

- WHEN it is run without a capability
- THEN each capability is listed with its purpose and how many requirements are in force

#### Scenario: one capability

- WHEN it is run with the name of a capability
- THEN the purpose and the text of each requirement in force are shown

#### Scenario: unknown capability

- WHEN the capability is not stored
- THEN it says so and fails

#### Scenario: specs as JSON

- WHEN --json is given
- THEN the same content is printed as JSON with a schema version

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
