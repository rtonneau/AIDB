# Schema upgrades migrate the state in place

_ADR 0004, recorded 2027-01-01 (session 2027-01-01__aidb-must-have-a-migration-mechanism-when-db-schema-is-updated)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

Until schema 5, every upgrade cleared the state and replayed every event of every project, even when only one table or one kind of event changed. From schema 5 on, each schema version brings a migration that changes only the state that differs, starting from the existing database. Databases before schema 5 still get one full rebuild. The cost: every change to how events become state needs a migration, and a fixture database of each released version is committed so a test can catch a missing migration.
