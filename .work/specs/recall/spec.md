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
