-- When a session was last reminded to record. This is not history, so it is not an event.
CREATE TABLE reminder (
    session TEXT PRIMARY KEY,
    at      TEXT NOT NULL
) STRICT;
