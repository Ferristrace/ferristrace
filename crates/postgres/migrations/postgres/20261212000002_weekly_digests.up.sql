ALTER TABLE alert_duties DROP CONSTRAINT alert_duties_duty_check;
ALTER TABLE alert_duties ADD CONSTRAINT alert_duties_duty_check CHECK (duty IN ('evaluate', 'deliver', 'escalate', 'announce', 'deploys', 'narrate', 'digest'));

CREATE TABLE weekly_digests (
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    org_id uuid NOT NULL REFERENCES orgs (id) ON DELETE CASCADE,
    week date NOT NULL,
    attempts integer NOT NULL DEFAULT 0,
    retry_at_ms bigint,
    last_error text,
    PRIMARY KEY (account_id, org_id, week)
);
