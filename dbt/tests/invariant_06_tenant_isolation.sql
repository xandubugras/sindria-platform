{{ config(tags=['invariant', 'security']) }}

-- Every event must have a non-null, non-empty tenant_id
SELECT event_id
FROM {{ ref('stg_financial_events') }}
WHERE tenant_id IS NULL OR tenant_id = ''
