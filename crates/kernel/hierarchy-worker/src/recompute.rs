//! Incremental closure recompute for a single root node's subtree.
//!
//! Recomputes only the subtree rooted at `root_node_id`, keeping cost
//! proportional to the subtree size rather than the full closure table.
//!
//! The INSERT uses ON CONFLICT DO UPDATE for idempotency: running this
//! function multiple times for the same root is safe — it will not create
//! duplicate rows.

/// Recompute the closure for the full subtree rooted at `root_node_id`.
///
/// For every ancestor `A` in the subtree, inserts all `A → descendant`
/// rows into `org_closure`. Uses `ON CONFLICT DO UPDATE` so the operation
/// is idempotent: calling it twice produces the same result as calling it once.
///
/// Returns the number of closure rows inserted or updated.
pub async fn recompute_subtree(
    pool: &sqlx::PgPool,
    root_node_id: &str,
) -> Result<usize, crate::error::WorkerError> {
    let result = sqlx::query(
        r#"
        WITH RECURSIVE subtree AS (
            SELECT id, parent_id, 0 AS depth
            FROM org_nodes WHERE id = $1
            UNION ALL
            SELECT n.id, n.parent_id, s.depth + 1
            FROM org_nodes n
            JOIN subtree s ON n.parent_id = s.id
        ),
        all_pairs AS (
            -- Every ancestor A in the subtree emits A→descendant rows.
            -- depth = distance from A to descendant = descendant.depth - A.depth.
            SELECT
                anc.id                  AS ancestor_id,
                desc_node.id            AS descendant_id,
                desc_node.depth - anc.depth AS depth
            FROM subtree AS anc
            JOIN subtree AS desc_node ON desc_node.depth >= anc.depth
        )
        INSERT INTO org_closure(ancestor_id, descendant_id, depth)
        SELECT ancestor_id, descendant_id, depth FROM all_pairs
        ON CONFLICT (ancestor_id, descendant_id) DO UPDATE SET depth = EXCLUDED.depth
        "#,
    )
    .bind(root_node_id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected() as usize)
}

/// Mark a queue entry as processed by setting `processed_at = NOW()`.
pub async fn mark_processed(
    pool: &sqlx::PgPool,
    queue_id: &str,
) -> Result<(), crate::error::WorkerError> {
    sqlx::query("UPDATE hierarchy_refresh_queue SET processed_at = NOW() WHERE id = $1")
        .bind(queue_id)
        .execute(pool)
        .await?;
    Ok(())
}
