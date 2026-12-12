-- The first sighting of every exception group, kept for as long as the group is.
--
-- "Is this exception new" asks for the smallest `time` ever seen for a fingerprint. `span_events`
-- cannot answer it cheaply: its rows expire on their own `expire_at`, and finding the minimum
-- means reading the whole history of the `exception` range every time an alert rule is
-- evaluated. So the answer is kept on its own, one row per tenant, project and fingerprint.
--
-- An AggregatingMergeTree folds the rows of one key into one on merge: `min` keeps the earliest
-- sighting, `anyLast` keeps the service, type and message of a recent one, which is what a
-- notification shows. Merges are lazy, so a reader still groups by the key and takes `min`.
--
-- There is no TTL. A group keeps its first sighting after its events have expired, so an old
-- exception coming back after its retention is not mistaken for a new one. The price is one small
-- row per distinct group forever.
--
-- The view is created before the backfill so that no exception written in between is missed.
-- Reading a row twice is harmless to `min`.
--
-- The backfill reads the exceptions already stored, once. Groups that existed before this
-- migration keep the first sighting still in `span_events`, so they are not new. Those whose
-- earlier events had already expired look younger than they are, and nothing can repair that.
CREATE TABLE IF NOT EXISTS exception_groups
(
    tenant_id      UUID,
    project_id     UUID,
    fingerprint    FixedString(16),
    first_seen     SimpleAggregateFunction(min, DateTime64(9, 'UTC')),
    service_name   SimpleAggregateFunction(anyLast, String),
    exception_type SimpleAggregateFunction(anyLast, String),
    message        SimpleAggregateFunction(anyLast, String)
)
ENGINE = AggregatingMergeTree
ORDER BY (tenant_id, project_id, fingerprint);

CREATE MATERIALIZED VIEW IF NOT EXISTS exception_groups_from_events TO exception_groups AS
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

INSERT INTO exception_groups
SELECT
    tenant_id,
    project_id,
    fingerprint,
    min(time) AS first_seen,
    anyLast(service_name) AS service_name,
    anyLast(attributes['exception.type']) AS exception_type,
    anyLast(attributes['exception.message']) AS message
FROM span_events
WHERE name = 'exception'
GROUP BY tenant_id, project_id, fingerprint
