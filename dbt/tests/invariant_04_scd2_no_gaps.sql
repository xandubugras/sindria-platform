{{ config(tags=['invariant', 'hierarchy']) }}

-- Every leaf node must have a self-reference at depth=0
SELECT n.ancestor_id AS node_id, n.tenant_id
FROM {{ ref('stg_org_nodes') }} n
WHERE n.depth = 0  -- self-references
GROUP BY n.ancestor_id, n.tenant_id
HAVING COUNT(*) = 0  -- missing self-reference
