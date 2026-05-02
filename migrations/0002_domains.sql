-- 0002_domains.sql
-- Shared Postgres domains that enforce financial data invariants at the DB layer.
-- Domains are the last line of defense — application code must also validate,
-- but the DB rejects malformed data even if application logic is buggy.

-- All monetary amounts: BIGINT minor units (centavos, cents, satoshis), NEVER FLOAT.
-- Floating-point arithmetic is forbidden for money — binary representation errors
-- accumulate and violate the conservation law.
CREATE DOMAIN minor_units AS BIGINT;

-- UTC-only timestamps: reject any value whose timezone offset is not zero.
-- Financial events must be stored in UTC; local times break temporal ordering
-- across jurisdictions and daylight-saving transitions.
CREATE DOMAIN utc_timestamp AS TIMESTAMPTZ
  CHECK (EXTRACT(TIMEZONE FROM VALUE) = 0 OR VALUE IS NULL);

-- Confidence 0–10000 basis points (0 = no confidence, 10000 = 100% certain).
-- Used on financial_events to express how certain the ingestion pipeline is
-- that the event data is correct (e.g. 8000 = OCR with high-confidence match).
CREATE DOMAIN confidence_bps AS SMALLINT
  CHECK (VALUE >= 0 AND VALUE <= 10000);
