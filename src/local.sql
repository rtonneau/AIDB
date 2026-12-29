-- What the local file of a repo database has on top of schema.sql.
CREATE TABLE stable_id (
    event INTEGER PRIMARY KEY,
    id    TEXT NOT NULL,
    -- The place in the committed file. Absent for an event that is only in this file.
    seq   INTEGER
) STRICT;
CREATE INDEX stable_id_id ON stable_id (id);

-- One row: whether the history of git was read into this file.
CREATE TABLE git_history (is_read INTEGER NOT NULL) STRICT;
INSERT INTO git_history VALUES (0);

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
