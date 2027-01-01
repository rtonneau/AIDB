# Recall

## Purpose

Find past decisions first, then everything else.

## Requirements

### Requirement: Text search

Recall SHALL match entries holding any word of the query, best match first, with decisions listed before other entries.

#### Scenario: common words

- WHEN a query holds both common and telling words
- THEN only the telling words are searched

#### Scenario: operators in a query

- WHEN a query holds quotes or search operators
- THEN they are read as plain words and the search does not fail

#### Scenario: nothing found

- WHEN nothing matches
- THEN recall says so

#### Scenario: only common words

- WHEN a query holds only common words
- THEN those words are searched

### Requirement: Scope and limit

Recall SHALL search one project by default and give at most the asked number of results of each sort, five by default.

#### Scenario: all projects

- WHEN all projects are searched
- THEN each result names its project

### Requirement: Result status

Each result MUST show whether it still holds.

#### Scenario: replaced decision

- WHEN a result was replaced
- THEN it shows which decision replaced it

### Requirement: Requirements apart

Recall SHALL list the requirements of living specs apart, after decisions and other entries.

#### Scenario: three lists

- WHEN decisions, notes and requirements match
- THEN each sort has its own list and requirements come last

#### Scenario: limit of each list

- WHEN more entries of one sort match than the limit
- THEN the other lists are not shortened by it

### Requirement: Session summaries

Recall SHALL search the latest summary of each session among the other entries, and MUST NOT find an earlier summary of the same session.

#### Scenario: summary found

- WHEN a query matches a session's summary
- THEN the summary is listed with its session

#### Scenario: summary replaced

- WHEN a session recorded a newer summary
- THEN only the newer one is found
