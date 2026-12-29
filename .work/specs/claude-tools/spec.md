# Tools for Claude

## Purpose

Let Claude Code record and search during a session over MCP.

## Requirements

### Requirement: Tool set

The MCP server SHALL offer record, correct, recall and overview for the project Claude Code was started in.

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
