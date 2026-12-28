-- The version of the service that threw each exception, and the version that threw it first.
--
-- The sink copies `service.version` from the span onto its exception events, so a version is what
-- the process said it was. Guessing it from the time of the deploys would name the wrong release
-- whenever two versions run at once, which is every rolling deploy.
--
-- `introduced` holds the earliest sighting of a group with the version it carried, and `min` over
-- the pair keeps the version of the earliest one, whatever order the batches land in. A group
-- stored before this migration reads the default pair, whose time is 1970, so no later exception
-- ever replaces it and its version stays empty. That is wanted: which release brought it is not
-- known, and the first release seen after an upgrade is not the answer.
--
-- The view is altered in place rather than dropped and created, so no exception written in
-- between is missed.
ALTER TABLE span_events ADD COLUMN IF NOT EXISTS service_version LowCardinality(String) AFTER name;

ALTER TABLE exception_groups ADD COLUMN IF NOT EXISTS introduced SimpleAggregateFunction(min, Tuple(DateTime64(9, 'UTC'), String));

ALTER TABLE exception_groups_from_events MODIFY QUERY
SELECT
    tenant_id,
    project_id,
    fingerprint,
    time AS first_seen,
    service_name,
    attributes['exception.type'] AS exception_type,
    attributes['exception.message'] AS message,
    (time, toString(service_version)) AS introduced
FROM span_events
WHERE name = 'exception'
