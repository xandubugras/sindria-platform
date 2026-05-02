{{ config(materialized='view') }}

SELECT
    ancestor_id,
    descendant_id,
    depth,
    path_weight_bps,
    tenant_id,
    hierarchy_id,
    valid_from,
    valid_until,
    _sign,
    _version
FROM {{ source('clickhouse_raw', 'fact_hierarchy_closure_flat') }}
WHERE _sign = 1
