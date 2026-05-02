-- 0005_events.sql
-- Canonical financial event store.
--
-- Design principles:
-- 1. Every economic event is recorded as one `financial_events` row + 2..N `event_legs`.
-- 2. Three timestamps: occurred_at (world clock), observed_at (system clock),
--    effective_at (accounting/value date). All are UTC (utc_timestamp domain).
-- 3. Idempotency is guaranteed at the DB layer: UNIQUE(tenant_id, idempotency_key).
--    Translators derive idempotency_key deterministically from source system fields
--    so re-processing the same source event produces the same key and is rejected.
-- 4. confidence_bps records how certain the pipeline is about the data quality
--    (10000 = authoritative, lower = OCR / heuristic / estimated).

CREATE TABLE financial_events (
  id              TEXT PRIMARY KEY DEFAULT gen_random_uuid()::TEXT,
  tenant_id       TEXT NOT NULL REFERENCES tenants(id),
  event_type      TEXT NOT NULL,
  source_system   TEXT NOT NULL,   -- e.g. "hyperswitch", "btg-edi", "b3-ftp"
  source_event_id TEXT NOT NULL,   -- raw ID from the source system
  idempotency_key TEXT NOT NULL,   -- deterministic hash(source_system, source_event_id, ...)
  -- Three timestamps, all UTC
  occurred_at     utc_timestamp NOT NULL,          -- when the event happened in the world
  observed_at     utc_timestamp NOT NULL DEFAULT NOW(), -- when our gateway received it
  effective_at    utc_timestamp NOT NULL,          -- accounting/value date
  confidence_bps  confidence_bps NOT NULL DEFAULT 10000,
  created_at      utc_timestamp NOT NULL DEFAULT NOW(),
  -- Idempotency: same key for same tenant is always a duplicate
  UNIQUE(tenant_id, idempotency_key)
);

CREATE INDEX idx_events_tenant_type    ON financial_events(tenant_id, event_type);
CREATE INDEX idx_events_tenant_occurred ON financial_events(tenant_id, occurred_at);

COMMENT ON TABLE financial_events IS
  'Canonical append-only event log. Never UPDATE or DELETE rows here — corrections are '
  'new events with event_type = ''reversal'' or ''correction''.';
COMMENT ON COLUMN financial_events.idempotency_key IS
  'UNIQUE per tenant. Derived deterministically from source_system + source_event_id so '
  're-ingestion of the same source event is a no-op (idempotent).';
COMMENT ON COLUMN financial_events.observed_at IS
  'Stamped by the API gateway, never by translators. Translators set occurred_at only.';

-- ---------------------------------------------------------------------------
-- Event legs (double-entry bookkeeping)
-- ---------------------------------------------------------------------------
-- Each financial_events row must have at least 2 legs (debit + credit).
-- The conservation law (sum of credits = sum of debits per currency per event)
-- is enforced by a DEFERRABLE trigger in a later migration.
-- ---------------------------------------------------------------------------

CREATE TABLE event_legs (
  id            TEXT PRIMARY KEY DEFAULT gen_random_uuid()::TEXT,
  event_id      TEXT NOT NULL REFERENCES financial_events(id) ON DELETE RESTRICT,
  tenant_id     TEXT NOT NULL REFERENCES tenants(id),
  party_id      TEXT NOT NULL REFERENCES parties(id),
  direction     TEXT NOT NULL CHECK (direction IN ('debit', 'credit')),
  amount_minor  minor_units NOT NULL CHECK (amount_minor >= 0),
  currency_code TEXT NOT NULL CHECK (length(currency_code) >= 2 AND length(currency_code) <= 10),
  created_at    utc_timestamp NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_event_legs_event  ON event_legs(event_id);
CREATE INDEX idx_event_legs_party  ON event_legs(party_id);

COMMENT ON TABLE event_legs IS
  'Double-entry legs for each financial event. Each event must have at least one debit '
  'and one credit leg (conservation law enforced by trigger).';
COMMENT ON COLUMN event_legs.amount_minor IS
  'Non-negative minor units (e.g. centavos). Direction (debit/credit) carries the sign.';
