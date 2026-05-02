-- 0007_ingestion_idempotency.sql
-- Batch-level idempotency for the ingestion pipeline.
--
-- When a source system delivers a batch (e.g. a file, a webhook payload, a CDC
-- chunk), the pipeline records the batch's idempotency_key here before processing.
-- On the next delivery of the same batch (network retry, re-delivery, etc.) the
-- pipeline checks this table first and skips re-processing.
--
-- `event_ids` stores the list of financial_events.id rows that were produced from
-- this batch, so the caller can look up what happened on a duplicate delivery.

CREATE TABLE ingestion_idempotency (
  tenant_id       TEXT NOT NULL REFERENCES tenants(id),
  idempotency_key TEXT NOT NULL,
  processed_at    utc_timestamp NOT NULL DEFAULT NOW(),
  event_ids       TEXT[] NOT NULL DEFAULT '{}',
  PRIMARY KEY (tenant_id, idempotency_key)
);

COMMENT ON TABLE ingestion_idempotency IS
  'Batch-level idempotency guard for the ingestion pipeline. Prevents re-processing '
  'the same source batch on network retries or source-system re-deliveries.';
COMMENT ON COLUMN ingestion_idempotency.event_ids IS
  'financial_events.id values produced from this batch. Populated after commit.';
