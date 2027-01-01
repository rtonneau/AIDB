# AIDB glossary

AIDB keeps the memory of a project's development (decisions, notes, commits, sessions) so that people and agents can find it again.

<!-- Format adapted from mattpocock-skills' domain-modeling (GLOSSARY-FORMAT.md): https://github.com/mattpocock/skills.git -->

<!--
How to add a term (the moment it is resolved, not in a batch at the end):

**Term**:
One or two sentences: what it IS, not what it does.
_Avoid_: the other words people use for it

- Be opinionated: one word per concept; list the others under _Avoid_.
- Only terms specific to this project. General programming concepts and
  implementation details don't belong here: this is a glossary, not a spec.
- Group terms under "### <area>" subheadings once natural clusters emerge.
-->

## Language

**Event file**:
A committed file of a repo database that holds authored events. It grows until git has committed it, and only a purge or compaction changes it after that.
_Avoid_: log file, segment, batch

**Requirement version**:
One text that a requirement of a living spec had, stored as an entry. A capability's requirement has one version in force; earlier ones are replaced or withdrawn.
_Avoid_: spec entry, requirement snapshot, revision

**Spec link**:
The link from a gps step, or from a requirement version, to the spec file of its capability, `.work/specs/<capability>/spec.md`.
_Avoid_: spec reference, spec path

**Compaction**:
Combining the event files into one, which holds the same events.
_Avoid_: merge, squash

**Session summary**:
The text an agent records about what a session did and what is left. The latest one recorded for a session counts.
_Avoid_: recap, digest

**Session digest**:
What aidb works out about a session from its own records when it is read: the commits made during the session, and the decisions, notes and gps steps recorded in it. It is never stored.
_Avoid_: auto-summary, generated summary

**Schema version**:
The version of the tables of a database file, per-user or local, kept in SQLite's `user_version`. It differs from the format of the event files.
_Avoid_: database version, format

**Migration**:
The step that brings a database from one schema version to the next, changing only the state that differs, starting from what the database already holds.
_Avoid_: upgrade script, rescan, rebuild

**Recap**:
A page about a time range: its sessions with their summary or digest, and the decisions, notes, gps sessions and commits of that range.
_Avoid_: summary, report, digest
