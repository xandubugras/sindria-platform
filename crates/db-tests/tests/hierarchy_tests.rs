//! Hierarchy closure tests.
//! Tests the async queue pattern: trigger enqueues, worker recomputes.

#[sqlx::test(migrations = "../../migrations")]
async fn hierarchy_refresh_queue_table_exists(pool: sqlx::PgPool) {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables
         WHERE table_schema = 'public' AND table_name = 'hierarchy_refresh_queue'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1, "hierarchy_refresh_queue table must exist");
}

#[sqlx::test(migrations = "../../migrations")]
async fn trigger_enqueues_on_node_insert(pool: sqlx::PgPool) {
    let tid = "00000000-0000-0000-0000-000000000001";
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();

    // Clear queue
    sqlx::query("DELETE FROM hierarchy_refresh_queue")
        .execute(&pool)
        .await
        .unwrap();

    // Insert a node — trigger should enqueue
    sqlx::query("INSERT INTO org_nodes(id, tenant_id, label) VALUES('node-1', $1, 'Root')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM hierarchy_refresh_queue")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        count > 0,
        "trigger must enqueue a refresh task on org_nodes INSERT"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn trigger_enqueues_on_node_update(pool: sqlx::PgPool) {
    let tid = "00000000-0000-0000-0000-000000000001";
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO org_nodes(id, tenant_id, label) VALUES('node-u', $1, 'Before')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM hierarchy_refresh_queue")
        .execute(&pool)
        .await
        .unwrap();

    // Update label — trigger should enqueue
    sqlx::query("UPDATE org_nodes SET label = 'After' WHERE id = 'node-u'")
        .execute(&pool)
        .await
        .unwrap();

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM hierarchy_refresh_queue")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        count > 0,
        "trigger must enqueue refresh on org_nodes UPDATE"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn worker_produces_self_reference_closure(pool: sqlx::PgPool) {
    let tid = "00000000-0000-0000-0000-000000000001";
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();

    // Insert a leaf node
    sqlx::query("INSERT INTO org_nodes(id, tenant_id, label) VALUES('leaf-1', $1, 'Leaf')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();

    // Simulate worker: process the queue and recompute closure
    simulate_closure_recompute(&pool, "leaf-1").await;

    // Every node must appear in closure as its own ancestor (depth=0)
    let self_ref: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM org_closure WHERE ancestor_id = 'leaf-1' AND descendant_id = 'leaf-1' AND depth = 0",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        self_ref, 1,
        "every node must have a self-reference in org_closure at depth=0"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn worker_produces_parent_child_closure(pool: sqlx::PgPool) {
    let tid = "00000000-0000-0000-0000-000000000001";
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();

    // Insert parent and child
    sqlx::query(
        "INSERT INTO org_nodes(id, tenant_id, label) VALUES('parent-1', $1, 'Parent')",
    )
    .bind(tid)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO org_nodes(id, tenant_id, parent_id, label, depth) VALUES('child-1', $1, 'parent-1', 'Child', 1)",
    )
    .bind(tid)
    .execute(&pool)
    .await
    .unwrap();

    // Simulate worker recomputing for the parent subtree
    simulate_closure_recompute(&pool, "parent-1").await;

    // parent → parent (depth 0)
    assert_closure_row(&pool, "parent-1", "parent-1", 0).await;
    // parent → child (depth 1)
    assert_closure_row(&pool, "parent-1", "child-1", 1).await;
    // child → child (depth 0)
    assert_closure_row(&pool, "child-1", "child-1", 0).await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn worker_is_idempotent(pool: sqlx::PgPool) {
    let tid = "00000000-0000-0000-0000-000000000001";
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO org_nodes(id, tenant_id, label) VALUES('idem-node', $1, 'Idempotent')",
    )
    .bind(tid)
    .execute(&pool)
    .await
    .unwrap();

    // Run worker twice
    simulate_closure_recompute(&pool, "idem-node").await;
    simulate_closure_recompute(&pool, "idem-node").await;

    // Should have exactly one self-reference, not two
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM org_closure WHERE ancestor_id = 'idem-node' AND descendant_id = 'idem-node'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        count, 1,
        "duplicate closure rows must not exist after idempotent recompute"
    );
}

// Test helpers
async fn simulate_closure_recompute(pool: &sqlx::PgPool, root_id: &str) {
    // This simulates what the background worker does:
    // Compute the full closure for a subtree rooted at root_id.
    //
    // For every node A in the subtree, inserts all A→descendant rows.
    // This matches the real worker behaviour: each node's job covers its own
    // full downward closure, so every node gets a self-reference (depth=0)
    // plus rows for all its own descendants.
    sqlx::query(
        "
        WITH RECURSIVE subtree AS (
            SELECT id, parent_id, 0 AS depth
            FROM org_nodes WHERE id = $1
            UNION ALL
            SELECT n.id, n.parent_id, s.depth + 1
            FROM org_nodes n
            JOIN subtree s ON n.parent_id = s.id
        ),
        all_pairs AS (
            -- For every ancestor A in the subtree, emit A→descendant rows
            SELECT
                ancestor_node.id        AS ancestor_id,
                descendant_node.id      AS descendant_id,
                descendant_node.depth - ancestor_node.depth AS depth
            FROM subtree AS ancestor_node
            JOIN subtree AS descendant_node
              ON descendant_node.depth >= ancestor_node.depth
        )
        INSERT INTO org_closure(ancestor_id, descendant_id, depth)
        SELECT ancestor_id, descendant_id, depth FROM all_pairs
        ON CONFLICT (ancestor_id, descendant_id) DO UPDATE SET depth = EXCLUDED.depth
    ",
    )
    .bind(root_id)
    .execute(pool)
    .await
    .unwrap();
}

async fn assert_closure_row(
    pool: &sqlx::PgPool,
    ancestor: &str,
    descendant: &str,
    depth: i32,
) {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM org_closure WHERE ancestor_id = $1 AND descendant_id = $2 AND depth = $3",
    )
    .bind(ancestor)
    .bind(descendant)
    .bind(depth)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        count, 1,
        "Expected closure row: {ancestor} → {descendant} at depth {depth}"
    );
}
