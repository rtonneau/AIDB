## ADDED Requirements

### Requirement: Specs line

The overview SHALL say how many capabilities and requirements in force the project has, and MUST leave requirements out of its lists.

#### Scenario: project with specs

- WHEN requirements are stored for the project
- THEN one line gives the two counts and no requirement is among the latest events

#### Scenario: project without specs

- WHEN no requirement is stored
- THEN the overview has no such line
