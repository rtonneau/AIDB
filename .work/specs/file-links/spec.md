# Decisions about files

## Purpose

Find what was decided about a file or folder, also after git renames it.

## Requirements

### Requirement: One spelling for paths

Paths in the project SHALL be stored from the repository top with forward slashes.

#### Scenario: absolute or relative path

- WHEN a path is given as absolute, or relative to a subfolder
- THEN it is stored relative to the top

#### Scenario: outside the project

- WHEN a path is outside the project
- THEN it is stored as given, with forward slashes

### Requirement: Lookup by path

A path lookup SHALL find entries about that path, about a folder that holds it, and about what it holds.

#### Scenario: order of results

- WHEN several entries match a path
- THEN those about exactly that path come first and replaced or withdrawn ones come last

#### Scenario: more than the limit

- WHEN more entries match than the limit
- THEN recall says how many more there are

#### Scenario: across all projects

- WHEN a path lookup asks for all projects
- THEN it is refused

#### Scenario: file name in a query

- WHEN a query word looks like a file name
- THEN entries about files ending in that name are included

### Requirement: Renamed files

Lookup MUST follow committed git renames of files and folders.

#### Scenario: old or new name

- WHEN a file was renamed after a decision about it
- THEN both names find the decision, which shows where the file is now

#### Scenario: deleted file

- WHEN a recorded file is gone and was not renamed
- THEN the result says it is not there now
