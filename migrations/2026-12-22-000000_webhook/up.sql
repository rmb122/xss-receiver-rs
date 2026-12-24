CREATE TABLE webhook (
    id serial4 PRIMARY KEY,
    slug varchar(16) NOT NULL UNIQUE,
    protocol int2 NOT NULL,
    handler_kind int2 NOT NULL,
    handler text NOT NULL,
    timeout int4 NOT NULL DEFAULT 0,
    content_type varchar,
    create_time timestamptz DEFAULT now() NOT NULL,
    expires_at timestamptz NOT NULL
);
CREATE INDEX webhook_expires_at_idx ON webhook (expires_at);

-- Log history outlives the webhook.
ALTER TABLE http_log ADD COLUMN webhook_id int4;
ALTER TABLE dns_log ADD COLUMN webhook_id int4;
CREATE INDEX http_log_webhook_id_idx ON http_log (webhook_id, id) WHERE webhook_id IS NOT NULL;
CREATE INDEX dns_log_webhook_id_idx ON dns_log (webhook_id, id) WHERE webhook_id IS NOT NULL;
