# Spec files are the original, the database holds a copy

_ADR 0003, recorded 2026-12-29 (session 2026-12-29__specs-in-the-database)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

The living specs of a gps project are markdown files in `.work/specs/`, which people read, edit and merge with git, and gps must work without aidb. The database therefore holds a copy of their requirements that follows the files: gps sends the full set of living specs and aidb stores what differs, and aidb never writes or parses the files. The cost is that the copy can be behind the files, after a hand edit or a merge, until gps sends them again.
