## ADDED Requirements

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
