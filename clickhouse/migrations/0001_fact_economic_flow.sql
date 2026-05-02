CREATE TABLE IF NOT EXISTS fact_economic_flow_flat
(
    -- Event fields
    event_id        String,
    tenant_id       LowCardinality(String),
    event_type      LowCardinality(String),
    event_time      DateTime64(6, 'UTC'),
    source_system   LowCardinality(String),
    idempotency_key String,

    -- Leg fields
    leg_id          String,
    leg_direction   LowCardinality(String),  -- 'debit' | 'credit'
    party_id        String,

    -- Amount (NEVER Float — use Int64 minor units)
    amount_minor    Int64,
    currency_code   LowCardinality(String),

    -- Bitemporal (use sentinel 9999-12-31, NOT NULL)
    -- Open-ended periods use sentinel, not NULL, for index-friendly predicates
    valid_from      DateTime64(6, 'UTC'),
    valid_until     DateTime64(6, 'UTC') DEFAULT toDateTime64('9999-12-31 00:00:00', 6, 'UTC'),
    tx_from         DateTime64(6, 'UTC'),  -- transaction_time start
    tx_until        DateTime64(6, 'UTC') DEFAULT toDateTime64('9999-12-31 00:00:00', 6, 'UTC'),

    -- VersionedCollapsingMergeTree columns
    -- _sign: +1 for insert, -1 for delete/correction
    _sign           Int8,
    -- _version: Debezium LSN or monotonic version number
    _version        UInt64
)
ENGINE = VersionedCollapsingMergeTree(_sign, _version)
PARTITION BY (tenant_id, toYYYYMM(event_time))
ORDER BY (tenant_id, currency_code, party_id, event_time, leg_id)
SETTINGS index_granularity = 8192;
