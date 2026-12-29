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
