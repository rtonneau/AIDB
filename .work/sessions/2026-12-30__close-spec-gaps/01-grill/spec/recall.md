## ADDED Requirements

### Requirement: Requirements apart

Recall SHALL list the requirements of living specs apart, after decisions and other entries.

#### Scenario: three lists

- WHEN decisions, notes and requirements match
- THEN each sort has its own list and requirements come last

#### Scenario: limit of each list

- WHEN more entries of one sort match than the limit
- THEN the other lists are not shortened by it

## MODIFIED Requirements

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
