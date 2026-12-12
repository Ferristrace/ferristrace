CREATE TABLE push_devices (
    endpoint text PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    p256dh bytea NOT NULL CHECK (octet_length(p256dh) = 65),
    auth bytea NOT NULL CHECK (octet_length(auth) = 16),
    created_ms bigint NOT NULL
);

CREATE INDEX push_devices_account ON push_devices (account_id, created_ms);

ALTER TABLE page_outbox ADD COLUMN channel text NOT NULL DEFAULT 'email'
    CHECK (channel IN ('email', 'push'));
ALTER TABLE page_outbox DROP CONSTRAINT page_outbox_page_id_step_account_id_key;
ALTER TABLE page_outbox ADD CONSTRAINT page_outbox_page_id_step_account_id_channel_key
    UNIQUE (page_id, step, account_id, channel);
