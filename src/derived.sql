-- What version 3 added: the id of an event that comes from what it says, such as a step of gps,
-- so that the event is stored once. Absent for the other events. A repo database uses its stable
-- ids for this.
ALTER TABLE event ADD COLUMN derived_id TEXT;
CREATE INDEX event_derived ON event (derived_id) WHERE derived_id IS NOT NULL;
