{{
  config(
    materialized='incremental',
    unique_key='node_surrogate_key',
    incremental_strategy='delete+insert',
    on_schema_change='append_new_columns',
    tags=['scd2', 'hierarchy']
  )
}}

WITH source AS (
    SELECT * FROM {{ ref('stg_org_nodes') }}
),
with_surrogate AS (
    SELECT
        {{ dbt_utils.generate_surrogate_key(['ancestor_id', 'descendant_id', 'tenant_id']) }} AS node_surrogate_key,
        ancestor_id,
        descendant_id,
        depth,
        path_weight_bps,
        tenant_id,
        hierarchy_id,
        valid_from,
        -- Use sentinel for is_current check
        CASE WHEN valid_until = toDateTime64('9999-12-31 00:00:00', 6) THEN 1 ELSE 0 END AS is_current,
        valid_until,
        _version
    FROM source
)
SELECT * FROM with_surrogate
{% if is_incremental() %}
WHERE _version > (SELECT MAX(_version) FROM {{ this }})
{% endif %}
