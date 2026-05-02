{{ config(tags=['invariant', 'financial']) }}

SELECT event_id, tenant_id
FROM {{ ref('stg_financial_events') }}
WHERE amount_minor IS NULL OR amount_minor < 0
