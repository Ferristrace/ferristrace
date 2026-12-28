ALTER TABLE exception_groups_from_events MODIFY QUERY
SELECT
    tenant_id,
    project_id,
    fingerprint,
    time AS first_seen,
    service_name,
    attributes['exception.type'] AS exception_type,
    attributes['exception.message'] AS message
FROM span_events
WHERE name = 'exception';

ALTER TABLE exception_groups DROP COLUMN IF EXISTS introduced;

ALTER TABLE span_events DROP COLUMN IF EXISTS service_version
