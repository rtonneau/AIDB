-- What version 4 added to the local file of a repo database: the view of specs.sql with the ids
-- that people see. The view specs shows no ids, so it is the same.
DROP VIEW requirements;
CREATE VIEW requirements AS
SELECT s.id, r.at, r.project, r.topic AS capability,
       CASE WHEN r.topic IS NOT NULL THEN json_extract(v.payload, '$.title') END AS name,
       r.body AS text, r.status = 'in force' AS in_force, r.status, r.status_note,
       n.id AS replaced_by, r.session, r.paths
FROM entry r JOIN stable_id s ON s.event = r.id JOIN event v ON v.id = r.id
LEFT JOIN stable_id n ON n.event = r.replaced_by
WHERE r.kind = 'requirement';
