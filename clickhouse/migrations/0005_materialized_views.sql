-- Daily position rollup (for Cube pre-aggregations)
-- Reads from fact_economic_flow_flat, writes collapsed daily sums
CREATE MATERIALIZED VIEW IF NOT EXISTS mv_daily_position
ENGINE = SummingMergeTree()
PARTITION BY (tenant_id, toYYYYMM(position_date))
ORDER BY (tenant_id, currency_code, party_id, position_date)
AS SELECT
    tenant_id,
    currency_code,
    party_id,
    toDate(event_time) AS position_date,
    -- Only include current-knowledge rows (not historical corrections)
    -- valid_until sentinel = open-ended (current)
    sumIf(amount_minor, leg_direction = 'credit' AND valid_until = toDateTime64('9999-12-31 00:00:00', 6)) -
    sumIf(amount_minor, leg_direction = 'debit'  AND valid_until = toDateTime64('9999-12-31 00:00:00', 6)) AS net_position_minor,
    count() AS event_count,
    _sign
FROM fact_economic_flow_flat
WHERE _sign = 1
GROUP BY tenant_id, currency_code, party_id, position_date, _sign;
