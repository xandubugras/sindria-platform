-- Every event must have debit_total = credit_total per currency.
-- Non-zero rows = conservation law violated.
{{ config(tags=['invariant', 'financial']) }}

SELECT
    event_id,
    currency_code,
    tenant_id,
    SUM(CASE WHEN leg_direction = 'credit' THEN amount_minor ELSE -amount_minor END) AS net_amount
FROM {{ ref('stg_financial_events') }}
WHERE _sign = 1
GROUP BY event_id, currency_code, tenant_id
HAVING ABS(SUM(CASE WHEN leg_direction = 'credit' THEN amount_minor ELSE -amount_minor END)) > 0
