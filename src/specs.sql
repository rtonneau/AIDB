-- What version 4 added: views of the versions of the requirements in the living specs, and of the
-- capabilities in force. A purged version has no capability and no name.
CREATE VIEW requirements AS
SELECT r.id, r.at, r.project, r.topic AS capability,
       CASE WHEN r.topic IS NOT NULL THEN json_extract(v.payload, '$.title') END AS name,
       r.body AS text, r.status = 'in force' AS in_force, r.status, r.status_note,
       r.replaced_by, r.session, r.paths
FROM entry r JOIN event v ON v.id = r.id
WHERE r.kind = 'requirement';

CREATE VIEW specs AS
SELECT c.project, c.topic AS capability, json_extract(v.payload, '$.title') AS title,
       c.body AS purpose,
       (SELECT count(*) FROM entry r
        WHERE r.project = c.project AND r.kind = 'requirement' AND r.topic = c.topic
          AND r.status = 'in force') AS requirements
FROM entry c JOIN event v ON v.id = c.id
WHERE c.kind = 'capability' AND c.status = 'in force';
