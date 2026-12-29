## REMOVED Requirements

### Requirement: gps and merge commands

**Reason:** merge is replaced by compact.

## ADDED Requirements

### Requirement: gps and compact commands

The aidb program SHALL also offer gps record, gps import and compact.

#### Scenario: compact from the command line

- WHEN compact is run in a project without a repo database
- THEN it is refused and nothing changes
