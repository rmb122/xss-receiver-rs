ALTER TABLE dns_log DROP COLUMN webhook_id;
ALTER TABLE http_log DROP COLUMN webhook_id;
DROP TABLE webhook;
