## MODIFIED Requirements

### Requirement: Outside views

The database SHALL offer the views projects, history, decisions, activity, requirements and specs, whose columns stay the same between versions.

#### Scenario: decisions in force

- WHEN another program queries the decisions view
- THEN each decision shows whether it is in force and what replaced it

#### Scenario: requirements in force

- WHEN another program queries the requirements view
- THEN each requirement version shows its capability, its name, its text, whether it is in force and its session
