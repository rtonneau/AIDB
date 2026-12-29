-- The committed file of a repo database: what people and agents wrote, and nothing else.
-- It names no project and no folder, because everyone with the repository can read it.
CREATE TABLE event (
    id          TEXT PRIMARY KEY,
    seq         INTEGER NOT NULL,
    at          TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    session     TEXT,
    commit_sha  TEXT,
    paths       TEXT NOT NULL,
    kind        TEXT NOT NULL,
    payload     TEXT NOT NULL,
    purged      INTEGER NOT NULL DEFAULT 0
) STRICT;
