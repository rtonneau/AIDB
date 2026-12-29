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

The overview SHALL show the event count and date range, events per month or year, the last session summary, the latest events, the decisions in force, what is no longer in force and the open problems and questions.

#### Scenario: empty project

- WHEN nothing is recorded for the project
- THEN the overview says so

### Requirement: gps sessions

The overview SHALL list unfinished gps sessions and leave ticket steps out of its latest events.

#### Scenario: session in progress

- WHEN a gps session is not finished
- THEN the overview names it with its phase
