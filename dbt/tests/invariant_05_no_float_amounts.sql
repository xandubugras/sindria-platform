{{ config(tags=['invariant', 'financial']) }}

-- Verify no floating-point imprecision: all amounts must be exact integers
-- ClickHouse Int64 guarantees this, but verify no fractional values slipped in
SELECT event_id, amount_minor
FROM {{ ref('stg_financial_events') }}
WHERE amount_minor != toInt64(amount_minor)
  OR isNaN(toFloat64(amount_minor))
