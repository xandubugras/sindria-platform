{{ config(tags=['invariant', 'hierarchy']) }}

SELECT a.ancestor_id, a.descendant_id, a.tenant_id,
       a.valid_from AS a_from, a.valid_until AS a_until,
       b.valid_from AS b_from, b.valid_until AS b_until
FROM {{ ref('int_org_nodes_scd2') }} a
JOIN {{ ref('int_org_nodes_scd2') }} b
  ON a.ancestor_id = b.ancestor_id
  AND a.descendant_id = b.descendant_id
  AND a.tenant_id = b.tenant_id
  AND a.node_surrogate_key != b.node_surrogate_key
WHERE a.valid_from < b.valid_until
  AND a.valid_until > b.valid_from
