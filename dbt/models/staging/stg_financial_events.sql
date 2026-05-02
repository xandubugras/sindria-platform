{{ config(materialized='view') }}

SELECT
    event_id,
    tenant_id,
    event_type,
    event_time,
    source_system,
    idempotency_key,
    -- Bitemporal columns using sentinel for open-ended
    valid_from,
    valid_until,
    tx_from,
    tx_until,
    amount_minor,
    currency_code,
    leg_direction,
    party_id,
    _sign,
    _version
FROM {{ source('clickhouse_raw', 'fact_economic_flow_flat') }}
WHERE _sign = 1  -- only current records for standard queries
