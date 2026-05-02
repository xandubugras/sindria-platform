CREATE TABLE IF NOT EXISTS fact_hierarchy_closure_flat
(
    tenant_id       LowCardinality(String),
    hierarchy_id    String,
    ancestor_id     String,
    descendant_id   String,
    depth           UInt8,
    path_weight_bps UInt16,  -- 0–10000
    -- Bitemporal (sentinel for open-ended)
    valid_from      DateTime64(6, 'UTC'),
    valid_until     DateTime64(6, 'UTC') DEFAULT toDateTime64('9999-12-31 00:00:00', 6, 'UTC'),
    -- VersionedCollapsingMergeTree
    _sign           Int8,
    _version        UInt64
)
ENGINE = VersionedCollapsingMergeTree(_sign, _version)
PARTITION BY tenant_id
ORDER BY (tenant_id, hierarchy_id, ancestor_id, descendant_id)
SETTINGS index_granularity = 1024;
