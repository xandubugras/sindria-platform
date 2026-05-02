-- 0008_hierarchy.sql
-- Organisational hierarchy — closure table pattern.
--
-- `org_nodes` stores the tree nodes (business units, cost centres, legal entities, etc.)
-- `org_closure` stores all ancestor→descendant pairs (including self-references depth=0)
-- so that hierarchical queries (subtree, ancestors, depth) are O(1) index lookups
-- instead of recursive CTEs.
--
-- The closure table must be maintained by the application layer (or a trigger) whenever
-- a node is inserted, moved, or deleted. The schema enforces structural invariants
-- (no self-loops, non-negative depth) but does NOT auto-populate the closure rows.

CREATE TABLE org_nodes (
  id          TEXT PRIMARY KEY DEFAULT gen_random_uuid()::TEXT,
  tenant_id   TEXT NOT NULL REFERENCES tenants(id),
  parent_id   TEXT REFERENCES org_nodes(id) ON DELETE RESTRICT,
  label       TEXT NOT NULL,
  depth       INT NOT NULL DEFAULT 0,
  created_at  utc_timestamp NOT NULL DEFAULT NOW(),
  updated_at  utc_timestamp NOT NULL DEFAULT NOW(),
  CHECK (id != parent_id)   -- structural invariant: no self-loops
);

CREATE INDEX idx_org_nodes_tenant ON org_nodes(tenant_id);
CREATE INDEX idx_org_nodes_parent ON org_nodes(parent_id);

COMMENT ON TABLE org_nodes IS
  'Tree nodes for the organisational hierarchy. Uses closure table pattern for O(1) '
  'ancestor/descendant queries without recursive CTEs.';
COMMENT ON COLUMN org_nodes.depth IS
  'Distance from the root (0 = root node). Denormalised for fast depth-filtering queries.';
COMMENT ON COLUMN org_nodes.parent_id IS
  'NULL for root nodes. ON DELETE RESTRICT prevents orphaning children.';

-- ---------------------------------------------------------------------------
-- Closure table — all ancestor→descendant pairs
-- ---------------------------------------------------------------------------
-- Invariants maintained by the application:
--   • Every node has a self-row: (node, node, 0)
--   • depth = number of edges from ancestor to descendant

CREATE TABLE org_closure (
  ancestor_id   TEXT NOT NULL REFERENCES org_nodes(id) ON DELETE CASCADE,
  descendant_id TEXT NOT NULL REFERENCES org_nodes(id) ON DELETE CASCADE,
  depth         INT NOT NULL CHECK (depth >= 0),
  PRIMARY KEY (ancestor_id, descendant_id)
);

-- Descendant-first index: "give me all ancestors of node X" — used by permission checks.
CREATE INDEX idx_org_closure_descendant ON org_closure(descendant_id, ancestor_id);

COMMENT ON TABLE org_closure IS
  'Closure table for org_nodes. Stores every ancestor→descendant pair including '
  'self-references (depth=0). Maintained by the application on node insert/move/delete.';
