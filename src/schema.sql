-- The event log. Everything else in this file can be rebuilt from it.
CREATE TABLE event (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    at          TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    project     TEXT NOT NULL,
    session     TEXT,
    commit_sha  TEXT,
    paths       TEXT NOT NULL DEFAULT '[]',
    kind        TEXT NOT NULL,
    payload     TEXT NOT NULL
) STRICT;

-- Current state.
CREATE TABLE project_link (
    old_key TEXT PRIMARY KEY,
    new_key TEXT NOT NULL
) STRICT;

CREATE TABLE entry (
    id          INTEGER PRIMARY KEY,
    at          TEXT NOT NULL,
    project     TEXT NOT NULL,
    session     TEXT,
    commit_sha  TEXT,
    paths       TEXT NOT NULL,
    kind        TEXT NOT NULL,
    note_type   TEXT,
    title       TEXT NOT NULL,
    body        TEXT NOT NULL,
    topic       TEXT,
    status      TEXT NOT NULL,
    status_note TEXT,
    replaced_by INTEGER
) STRICT;
CREATE INDEX entry_project ON entry (project, kind, at);
CREATE INDEX entry_commit ON entry (commit_sha) WHERE kind = 'commit';

CREATE TABLE session (
    id         TEXT PRIMARY KEY,
    project    TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at   TEXT,
    summary    TEXT
) STRICT;

CREATE VIRTUAL TABLE entry_text USING fts5 (
    title, body, topic, tokenize = 'porter unicode61 remove_diacritics 2'
);

-- Views for outside queries. Their columns stay the same between versions.
CREATE VIEW history AS
SELECT id, at, project, kind, title, body, topic, status, session, commit_sha, paths
FROM entry;

CREATE VIEW decisions AS
SELECT d.id, d.at, d.project, d.title, d.body AS reason, d.topic,
       d.status = 'in force' AS in_force, d.status, d.status_note,
       d.replaced_by, r.title AS replaced_by_title, d.session, d.commit_sha, d.paths
FROM entry d LEFT JOIN entry r ON r.id = d.replaced_by
WHERE d.kind = 'decision';

CREATE VIEW activity AS
SELECT project, substr(at, 1, 7) AS month, kind, count(*) AS events
FROM entry GROUP BY project, month, kind;

CREATE VIEW projects AS
SELECT project, count(*) AS events, min(at) AS first_at, max(at) AS last_at,
       sum(kind = 'commit') AS commits,
       sum(kind = 'decision' AND status = 'in force') AS decisions_in_force
FROM entry GROUP BY project;
