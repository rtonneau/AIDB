# Tools for Claude

## Purpose

Let Claude Code record and search during a session over MCP.

## Requirements

### Requirement: Tool set

The MCP server SHALL offer record, correct, recall, overview and recap for the project Claude Code was started in.

#### Scenario: replace without the newer number

- WHEN correct is called to replace without by
- THEN it is refused

#### Scenario: recall without question

- WHEN recall is called with neither a query nor a path
- THEN it is refused

#### Scenario: large limit

- WHEN recall asks for more than 50 results of a sort
- THEN at most 50 are given

#### Scenario: nothing stays locked

- WHEN a tool call ends
- THEN the database is closed until the next call

### Requirement: Ids

The tools SHALL accept an id as text, with or without a leading #, or as a number.

#### Scenario: forms of an id

- WHEN an id is given in any of these forms
- THEN it names the same entry

#### Scenario: unknown id

- WHEN no entry has the id
- THEN the call is refused and the error names the id

### Requirement: Session summary

A session_summary MUST name its session.

#### Scenario: summary without session

- WHEN record is called with a session_summary and no session
- THEN it is refused
