DELETE FROM page_outbox WHERE channel = 'push';
ALTER TABLE page_outbox DROP CONSTRAINT page_outbox_page_id_step_account_id_channel_key;
ALTER TABLE page_outbox ADD CONSTRAINT page_outbox_page_id_step_account_id_key
    UNIQUE (page_id, step, account_id);
ALTER TABLE page_outbox DROP COLUMN channel;
DROP TABLE push_devices;
