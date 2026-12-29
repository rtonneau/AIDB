-- What the local file of a repo database has on top of schema.sql.
CREATE TABLE stable_id (
    event    INTEGER PRIMARY KEY,
    id       TEXT NOT NULL,
    -- Whether an event file has it. The others are only in this file.
    authored INTEGER NOT NULL,
    -- When it is replayed. Its row number says nothing about that, because it stays the same
    -- when git brings older events.
    turn     INTEGER NOT NULL UNIQUE
) STRICT;
CREATE INDEX stable_id_id ON stable_id (id);

-- One row: what was read into this file.
CREATE TABLE progress (
    -- Whether the history of git was.
    commits_read INTEGER NOT NULL,
    -- A hash of the event files that are copied here.
    content      INTEGER,
    -- Set while purged text can still be on disk: the content that came with the purge.
    to_scrub     INTEGER,
    -- The event file that this checkout made last, and a hash of what aidb last wrote there.
    file         TEXT,
    written      INTEGER
) STRICT;
INSERT INTO progress (commits_read) VALUES (0);

-- The same views as in schema.sql, with the ids that people see.
DROP VIEW history;
CREATE VIEW history AS
SELECT s.id, e.at, e.project, e.kind, e.title, e.body, e.topic, e.status, e.session,
       e.commit_sha, e.paths
FROM entry e JOIN stable_id s ON s.event = e.id;

DROP VIEW decisions;
CREATE VIEW decisions AS
SELECT s.id, d.at, d.project, d.title, d.body AS reason, d.topic,
       d.status = 'in force' AS in_force, d.status, d.status_note,
       n.id AS replaced_by, r.title AS replaced_by_title, d.session, d.commit_sha, d.paths
FROM entry d JOIN stable_id s ON s.event = d.id
LEFT JOIN entry r ON r.id = d.replaced_by
LEFT JOIN stable_id n ON n.event = d.replaced_by
WHERE d.kind = 'decision';
