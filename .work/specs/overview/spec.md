# Overview

## Purpose

Give an agent one page about the project at the start of a session.

## Requirements

### Requirement: Bounded page

The overview SHALL stay within 4,000 characters and say how much it left out.

#### Scenario: many decisions

- WHEN the decisions in force do not fit
- THEN the newest are listed and the others are counted by topic

### Requirement: Contents

The overview SHALL show the event count and date range, events per month or year, the three most recent sessions each with its summary or else its digest, the latest events, the decisions in force, what is no longer in force and the open problems and questions.

#### Scenario: empty project

- WHEN nothing is recorded for the project
- THEN the overview says so

#### Scenario: session without summary

- WHEN a recent session has no summary
- THEN the overview shows its digest

### Requirement: gps sessions

The overview SHALL list unfinished gps sessions and leave ticket steps out of its latest events.

#### Scenario: session in progress

- WHEN a gps session is not finished
- THEN the overview names it with its phase

### Requirement: Specs line

The overview SHALL say how many capabilities and requirements in force the project has, and MUST leave requirements out of its lists.

#### Scenario: project with specs

- WHEN requirements are stored for the project
- THEN one line gives the two counts and no requirement is among the latest events

#### Scenario: project without specs

- WHEN no requirement is stored
- THEN the overview has no such line
