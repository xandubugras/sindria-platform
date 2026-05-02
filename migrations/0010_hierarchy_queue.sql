-- 0010_hierarchy_queue.sql
-- Hierarchy refresh queue: async pattern for closure recomputation.
--
-- Architecture:
--   org_nodes INSERT/UPDATE/DELETE
--     → lightweight trigger: enqueue node_id to hierarchy_refresh_queue  (O(1))
--     → background worker polls queue
--     → incremental closure recompute for affected subtree               (O(subtree))
--     → org_closure updated
--
-- The trigger does ONE thing: insert a row. No recursion. No closure computation.
-- The worker does the heavy work asynchronously, keeping triggers cheap.

CREATE TABLE hierarchy_refresh_queue (
    id           TEXT PRIMARY KEY DEFAULT gen_random_uuid()::TEXT,
    node_id      TEXT NOT NULL,
    tenant_id    TEXT NOT NULL REFERENCES tenants(id),
    operation    TEXT NOT NULL CHECK (operation IN ('INSERT', 'UPDATE', 'DELETE')),
    enqueued_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    processed_at TIMESTAMPTZ,     -- NULL = unprocessed; NOT NULL = done
    FOREIGN KEY (node_id) REFERENCES org_nodes(id) ON DELETE CASCADE
);

-- Partial index: only unprocessed rows. Worker queries this constantly — must be fast.
CREATE INDEX idx_hierarchy_queue_unprocessed
    ON hierarchy_refresh_queue(enqueued_at)
    WHERE processed_at IS NULL;

COMMENT ON TABLE hierarchy_refresh_queue IS
    'Async queue for hierarchy closure recomputation. '
    'Trigger enqueues one row per node change; background worker dequeues and '
    'recomputes org_closure incrementally. Keeps trigger cost O(1).';

COMMENT ON COLUMN hierarchy_refresh_queue.processed_at IS
    'NULL = pending. Set to NOW() by the worker after successful recompute.';

-- ---------------------------------------------------------------------------
-- Trigger function: lightweight enqueue only. No recursion. No closure work.
-- ---------------------------------------------------------------------------

CREATE OR REPLACE FUNCTION enqueue_hierarchy_refresh()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    INSERT INTO hierarchy_refresh_queue(node_id, tenant_id, operation)
    VALUES (
        COALESCE(NEW.id, OLD.id),
        COALESCE(NEW.tenant_id, OLD.tenant_id),
        TG_OP
    );
    RETURN COALESCE(NEW, OLD);
END;
$$;

COMMENT ON FUNCTION enqueue_hierarchy_refresh() IS
    'Lightweight trigger function: inserts one row into hierarchy_refresh_queue. '
    'Does NOT compute closures — that is the worker''s responsibility.';

-- Fire AFTER each row change (INSERT, UPDATE, DELETE).
-- AFTER is correct: we want the node row committed before the worker can read it.
CREATE TRIGGER enqueue_hierarchy_refresh_trigger
AFTER INSERT OR UPDATE OR DELETE ON org_nodes
FOR EACH ROW EXECUTE FUNCTION enqueue_hierarchy_refresh();
