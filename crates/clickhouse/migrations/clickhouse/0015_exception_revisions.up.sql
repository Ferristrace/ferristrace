-- The commit each exception was thrown from, when the service says it.
--
-- The sink copies `vcs.ref.head.revision` from the span onto its exception events, beside the
-- version, so a stack frame can open the code at that exact commit. It is empty on every row
-- written before this migration, and on a service that does not send it: a frame then opens at
-- the tag of its version.
ALTER TABLE span_events ADD COLUMN IF NOT EXISTS service_revision LowCardinality(String) AFTER service_version
