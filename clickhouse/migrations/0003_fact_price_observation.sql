CREATE TABLE IF NOT EXISTS fact_price_observation_flat
(
    tenant_id       LowCardinality(String),
    resource_id     String,
    price_currency  LowCardinality(String),
    -- Amount in minor units (NEVER Float)
    price_minor     Int64,
    price_type      LowCardinality(String),  -- 'spot' | 'closing' | 'average'
    source_system   LowCardinality(String),
    -- Period-close lock: once true, no corrections allowed
    period_close_locked UInt8 DEFAULT 0,  -- 0=false, 1=true
    -- Bitemporal (sentinel for open-ended)
    valid_from      DateTime64(6, 'UTC'),
    valid_until     DateTime64(6, 'UTC') DEFAULT toDateTime64('9999-12-31 00:00:00', 6, 'UTC'),
    -- VersionedCollapsingMergeTree
    _sign           Int8,
    _version        UInt64
)
ENGINE = VersionedCollapsingMergeTree(_sign, _version)
PARTITION BY (tenant_id, toYYYYMM(valid_from))
ORDER BY (tenant_id, resource_id, price_currency, price_type, valid_from)
SETTINGS index_granularity = 4096;
