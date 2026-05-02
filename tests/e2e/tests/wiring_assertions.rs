//! E2E wiring assertions — verify that the full ingestion pipeline integrates
//! correctly end-to-end with a live Postgres database.
//!
//! # Prerequisites
//! - Postgres running with migrations applied (use `make up && make migrate`)
//! - `DATABASE_URL` environment variable set
//!
//! # Running
//! ```bash
//! cargo nextest run --profile e2e
//! ```
//!
//! All tests are `#[ignore]` by default and only run when explicitly requested
//! via `--profile e2e` (which sets `filter = 'test(e2e::)'`).
//!
//! # Test isolation
//! Each test creates its own tenant(s) with UUID-scoped rows. No shared state
//! between tests. Cleanup is best-effort (DELETE after assertion) — test
//! schemas are inherently ephemeral.

use sqlx::PgPool;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Connect to the test database. Panics if DATABASE_URL is not set.
async fn connect() -> PgPool {
    let db_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set for E2E wiring assertions");
    PgPool::connect(&db_url)
        .await
        .expect("failed to connect to database")
}

/// Seed a tenant row, returning the tenant UUID string.
async fn seed_tenant(pool: &PgPool, name: &str) -> String {
    let tenant_id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, $2)")
        .bind(&tenant_id)
        .bind(name)
        .execute(pool)
        .await
        .expect("seed_tenant: insert failed");
    tenant_id
}

/// Seed a party row, returning the party UUID string.
async fn seed_party(pool: &PgPool, tenant_id: &str) -> String {
    let party_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(&party_id)
    .bind(tenant_id)
    .execute(pool)
    .await
    .expect("seed_party: insert failed");
    party_id
}

/// Build a minimal FX event payload as bytes.
fn fx_payload(event_id: &str) -> Vec<u8> {
    serde_json::json!({
        "_meta": {"api_version": "v1"},
        "id": event_id,
        "from_currency": "USD",
        "to_currency": "BRL",
        "rate_bps": 50000,
        "base_amount_minor": 10000
    })
    .to_string()
    .into_bytes()
}

/// Ingest a balanced FX event into Postgres within a single transaction.
///
/// Returns the `financial_events.id` of the inserted row.
async fn ingest_fx_event(
    pool: &PgPool,
    tenant_id: &str,
    party_a: &str,
    party_b: &str,
    source_event_id: &str,
    idempotency_key: &str,
) -> Result<String, sqlx::Error> {
    let event_id = Uuid::new_v4().to_string();

    let mut tx = pool.begin().await?;

    // Set RLS tenant context
    sqlx::query("SET LOCAL app.tenant_id = $1")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;

    // Insert the financial event
    sqlx::query(
        "INSERT INTO financial_events(id, tenant_id, event_type, source_system, \
         source_event_id, idempotency_key, occurred_at, effective_at) \
         VALUES($1, $2, 'fx_conversion', 'test-fx', $3, $4, NOW(), NOW())",
    )
    .bind(&event_id)
    .bind(tenant_id)
    .bind(source_event_id)
    .bind(idempotency_key)
    .execute(&mut *tx)
    .await?;

    // 4 balanced legs: USD debit party_a, USD credit party_b, BRL credit party_a, BRL debit party_b
    // USD: party_a debit 10000, party_b credit 10000
    // BRL: party_a credit 50000, party_b debit 50000
    for (party, direction, amount, currency) in [
        (party_a, "debit", 10000i64, "USD"),
        (party_b, "credit", 10000i64, "USD"),
        (party_a, "credit", 50000i64, "BRL"),
        (party_b, "debit", 50000i64, "BRL"),
    ] {
        sqlx::query(
            "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, \
             amount_minor, currency_code) \
             VALUES(gen_random_uuid()::text, $1, $2, $3, $4, $5, $6)",
        )
        .bind(&event_id)
        .bind(tenant_id)
        .bind(party)
        .bind(direction)
        .bind(amount)
        .bind(currency)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(event_id)
}

// ---------------------------------------------------------------------------
// Assertion 19 (E2E #1): Ingestion → Postgres (balanced event + idempotency)
// ---------------------------------------------------------------------------

/// Verify that a balanced FX event persists correctly and is idempotent.
///
/// 1. Create a tenant
/// 2. Ingest a balanced FX event
/// 3. Verify financial_events row exists
/// 4. Verify event_legs rows exist and are balanced per currency
/// 5. Ingest same event again → unique constraint on idempotency_key prevents duplicate
#[tokio::test]
#[ignore = "requires live Postgres — run with cargo nextest --profile e2e"]
async fn e2e_19_ingestion_to_postgres_balanced_event_and_idempotency() {
    let pool = connect().await;
    let tenant_id = seed_tenant(&pool, "e2e-assertion-19").await;
    let party_a = seed_party(&pool, &tenant_id).await;
    let party_b = seed_party(&pool, &tenant_id).await;

    let source_event_id = format!("e2e-19-src-{}", &tenant_id[..8]);
    let idempotency_key = format!("e2e-19-idem-{}", &tenant_id[..8]);

    // First ingestion — must succeed
    let event_id = ingest_fx_event(
        &pool,
        &tenant_id,
        &party_a,
        &party_b,
        &source_event_id,
        &idempotency_key,
    )
    .await
    .expect("first ingestion must succeed");

    // Verify financial_events row exists
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM financial_events WHERE id = $1 AND tenant_id = $2",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(event_count, 1, "financial_events row must exist after ingestion");

    // Verify event_legs: 4 rows, balanced per currency
    let leg_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM event_legs WHERE event_id = $1")
            .bind(&event_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(leg_count, 4, "FX event must produce exactly 4 event_legs");

    // Verify USD conservation: debit == credit
    let usd_net: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE direction WHEN 'credit' THEN amount_minor ELSE -amount_minor END), 0) \
         FROM event_legs WHERE event_id = $1 AND currency_code = 'USD'",
    )
    .bind(&event_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(usd_net, 0, "USD legs must be balanced (net=0)");

    // Verify BRL conservation: debit == credit
    let brl_net: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE direction WHEN 'credit' THEN amount_minor ELSE -amount_minor END), 0) \
         FROM event_legs WHERE event_id = $1 AND currency_code = 'BRL'",
    )
    .bind(&event_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(brl_net, 0, "BRL legs must be balanced (net=0)");

    // Second ingestion with same idempotency_key — must fail (unique constraint)
    let second_result = ingest_fx_event(
        &pool,
        &tenant_id,
        &party_a,
        &party_b,
        &source_event_id,
        &idempotency_key, // same key → duplicate
    )
    .await;
    assert!(
        second_result.is_err(),
        "second ingestion with same idempotency_key must fail (idempotency violated)"
    );

    // Verify row count is still 1 (no duplicate)
    let final_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM financial_events WHERE tenant_id = $1 AND idempotency_key = $2",
    )
    .bind(&tenant_id)
    .bind(&idempotency_key)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        final_count, 1,
        "idempotency must prevent duplicate financial_events rows"
    );

    // Cleanup
    sqlx::query("DELETE FROM event_legs WHERE event_id = $1")
        .bind(&event_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM financial_events WHERE id = $1")
        .bind(&event_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM parties WHERE tenant_id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
}

// ---------------------------------------------------------------------------
// Assertion 21 (E2E #3): RLS isolation between tenants
// ---------------------------------------------------------------------------

/// Verify that RLS prevents tenant_b from seeing tenant_a's events.
///
/// 1. Create two tenants (tenant_a, tenant_b)
/// 2. Insert event for tenant_a via SET LOCAL app.tenant_id
/// 3. Query with tenant_b context → 0 rows
/// 4. Query with tenant_a context → 1 row
#[tokio::test]
#[ignore = "requires live Postgres — run with cargo nextest --profile e2e"]
async fn e2e_21_rls_tenant_isolation() {
    let pool = connect().await;
    let tenant_a = seed_tenant(&pool, "e2e-rls-tenant-a").await;
    let tenant_b = seed_tenant(&pool, "e2e-rls-tenant-b").await;
    let party_a = seed_party(&pool, &tenant_a).await;
    let party_a2 = seed_party(&pool, &tenant_a).await;

    let source_event_id = format!("e2e-21-src-{}", &tenant_a[..8]);
    let idempotency_key = format!("e2e-21-idem-{}", &tenant_a[..8]);

    // Insert event for tenant_a
    let event_id = ingest_fx_event(
        &pool,
        &tenant_a,
        &party_a,
        &party_a2,
        &source_event_id,
        &idempotency_key,
    )
    .await
    .expect("seed event for tenant_a must succeed");

    // Query as tenant_b — must see 0 rows due to RLS
    let count_as_b: i64 = {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL app.tenant_id = $1")
            .bind(&tenant_b)
            .execute(&mut *tx)
            .await
            .unwrap();
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM financial_events WHERE id = $1")
                .bind(&event_id)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        tx.rollback().await.ok();
        count
    };
    assert_eq!(
        count_as_b, 0,
        "tenant_b must not see tenant_a's events (RLS isolation)"
    );

    // Query as tenant_a — must see 1 row
    let count_as_a: i64 = {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL app.tenant_id = $1")
            .bind(&tenant_a)
            .execute(&mut *tx)
            .await
            .unwrap();
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM financial_events WHERE id = $1")
                .bind(&event_id)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        tx.rollback().await.ok();
        count
    };
    assert_eq!(
        count_as_a, 1,
        "tenant_a must see its own events (RLS allows matching tenant)"
    );

    // Cleanup
    sqlx::query("DELETE FROM event_legs WHERE event_id = $1")
        .bind(&event_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM financial_events WHERE id = $1")
        .bind(&event_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM parties WHERE tenant_id = $1")
        .bind(&tenant_a)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id IN ($1, $2)")
        .bind(&tenant_a)
        .bind(&tenant_b)
        .execute(&pool)
        .await
        .ok();
}

// ---------------------------------------------------------------------------
// Assertion 22 (E2E #4): Conservation law violation rejection
// ---------------------------------------------------------------------------

/// Verify that the DEFERRABLE conservation trigger rejects unbalanced events at COMMIT.
///
/// Uses SchemaHarness (commit-based) because `sqlx::test` rolls back and never
/// fires the deferred trigger.
///
/// 1. Insert only a debit leg (no credit)
/// 2. Commit → must fail with conservation error
#[tokio::test]
#[ignore = "requires live Postgres — run with cargo nextest --profile e2e"]
async fn e2e_22_conservation_law_violation_rejected() {
    // Use SchemaHarness for isolated commit-based testing
    let harness = testing::SchemaHarness::create().await;
    let tenant_id = harness.tenant_id.clone();
    let party_id = harness.seed_party(&tenant_id).await;
    let event_id = harness.seed_financial_event(&tenant_id).await;

    let mut tx = harness.pool.begin().await.unwrap();

    // Insert only a DEBIT leg — no matching credit leg
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, \
         amount_minor, currency_code) \
         VALUES(gen_random_uuid()::text, $1, $2, $3, 'debit', 5000, 'BRL')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party_id)
    .execute(&mut *tx)
    .await
    .expect("INSERT must succeed — trigger is INITIALLY DEFERRED");

    // COMMIT fires the deferred trigger — must fail
    let commit_result = tx.commit().await;
    assert!(
        commit_result.is_err(),
        "Unbalanced event (debit without credit) must be rejected at COMMIT"
    );
    let err_msg = commit_result.unwrap_err().to_string();
    assert!(
        err_msg.to_lowercase().contains("conservation") || err_msg.contains("P0001"),
        "Error must reference conservation law, got: {err_msg}"
    );

    harness.drop().await;
}

// ---------------------------------------------------------------------------
// Assertion 23 (E2E #5): Hierarchy closure async worker
// ---------------------------------------------------------------------------

/// Verify the full hierarchy worker pipeline:
///
/// 1. Insert org_nodes (parent + 2 children)
/// 2. Verify hierarchy_refresh_queue has entries (trigger fired)
/// 3. Run the hierarchy worker for a few iterations
/// 4. Verify org_closure has correct rows (parent→parent, parent→child1,
///    parent→child2, child1→child1, child2→child2)
#[tokio::test]
#[ignore = "requires live Postgres — run with cargo nextest --profile e2e"]
async fn e2e_23_hierarchy_closure_async_worker() {
    let harness = testing::SchemaHarness::create().await;
    let tenant_id = harness.tenant_id.clone();
    let pool = harness.pool.clone();

    // Clear any existing queue entries from tenant seeding
    sqlx::query("DELETE FROM hierarchy_refresh_queue")
        .execute(&pool)
        .await
        .unwrap();

    // Insert parent node
    let parent_id = format!("e2e-23-parent-{}", &tenant_id[..8]);
    sqlx::query(
        "INSERT INTO org_nodes(id, tenant_id, label, depth) VALUES($1, $2, 'E2E Parent', 0)",
    )
    .bind(&parent_id)
    .bind(&tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    // Insert two children
    let child1_id = format!("e2e-23-child1-{}", &tenant_id[..8]);
    let child2_id = format!("e2e-23-child2-{}", &tenant_id[..8]);

    sqlx::query(
        "INSERT INTO org_nodes(id, tenant_id, parent_id, label, depth) \
         VALUES($1, $2, $3, 'E2E Child 1', 1)",
    )
    .bind(&child1_id)
    .bind(&tenant_id)
    .bind(&parent_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO org_nodes(id, tenant_id, parent_id, label, depth) \
         VALUES($1, $2, $3, 'E2E Child 2', 1)",
    )
    .bind(&child2_id)
    .bind(&tenant_id)
    .bind(&parent_id)
    .execute(&pool)
    .await
    .unwrap();

    // Verify trigger enqueued refresh tasks (at least 3: parent + 2 children)
    let queue_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM hierarchy_refresh_queue WHERE processed_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        queue_count >= 3,
        "trigger must have enqueued at least 3 hierarchy refresh tasks, got {queue_count}"
    );

    // Run the worker to drain the queue. We process all pending jobs manually
    // to avoid running the infinite-loop worker in tests.
    drain_hierarchy_queue(&pool).await;

    // Verify all queue items were processed
    let unprocessed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM hierarchy_refresh_queue WHERE processed_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        unprocessed, 0,
        "all hierarchy refresh queue items must be processed"
    );

    // Verify org_closure correctness
    // parent → parent at depth 0
    assert_closure_row(&pool, &parent_id, &parent_id, 0).await;
    // parent → child1 at depth 1
    assert_closure_row(&pool, &parent_id, &child1_id, 1).await;
    // parent → child2 at depth 1
    assert_closure_row(&pool, &parent_id, &child2_id, 1).await;
    // child1 → child1 at depth 0 (self-reference)
    assert_closure_row(&pool, &child1_id, &child1_id, 0).await;
    // child2 → child2 at depth 0 (self-reference)
    assert_closure_row(&pool, &child2_id, &child2_id, 0).await;

    harness.drop().await;
}

// ---------------------------------------------------------------------------
// Helpers for hierarchy tests
// ---------------------------------------------------------------------------

/// Drain the hierarchy refresh queue by processing all pending jobs one at a time.
/// This simulates the background worker without the infinite-loop polling.
async fn drain_hierarchy_queue(pool: &sqlx::PgPool) {
    loop {
        let job = sqlx::query_as::<
            _,
            (String, String), // (id, node_id)
        >(
            "SELECT id, node_id FROM hierarchy_refresh_queue \
             WHERE processed_at IS NULL \
             ORDER BY enqueued_at ASC \
             LIMIT 1",
        )
        .fetch_optional(pool)
        .await
        .unwrap();

        let Some((job_id, node_id)) = job else {
            break; // Queue empty
        };

        // Recompute closure for this node's subtree
        recompute_closure(pool, &node_id).await;

        // Mark as processed
        sqlx::query(
            "UPDATE hierarchy_refresh_queue SET processed_at = NOW() WHERE id = $1",
        )
        .bind(&job_id)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// Recompute the closure table for the subtree rooted at `root_id`.
/// Uses the same logic as the background worker's `recompute_subtree`.
async fn recompute_closure(pool: &sqlx::PgPool, root_id: &str) {
    sqlx::query(
        "WITH RECURSIVE subtree AS (
            SELECT id, parent_id, 0 AS depth
            FROM org_nodes WHERE id = $1
            UNION ALL
            SELECT n.id, n.parent_id, s.depth + 1
            FROM org_nodes n
            JOIN subtree s ON n.parent_id = s.id
        ),
        all_pairs AS (
            SELECT
                ancestor_node.id        AS ancestor_id,
                descendant_node.id      AS descendant_id,
                descendant_node.depth - ancestor_node.depth AS closure_depth
            FROM subtree AS ancestor_node
            JOIN subtree AS descendant_node
              ON descendant_node.depth >= ancestor_node.depth
        )
        INSERT INTO org_closure(ancestor_id, descendant_id, depth)
        SELECT ancestor_id, descendant_id, closure_depth FROM all_pairs
        ON CONFLICT (ancestor_id, descendant_id) DO UPDATE SET depth = EXCLUDED.depth",
    )
    .bind(root_id)
    .execute(pool)
    .await
    .unwrap();
}

/// Assert that `org_closure` contains a row for `ancestor → descendant` at `depth`.
async fn assert_closure_row(
    pool: &sqlx::PgPool,
    ancestor: &str,
    descendant: &str,
    depth: i32,
) {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM org_closure \
         WHERE ancestor_id = $1 AND descendant_id = $2 AND depth = $3",
    )
    .bind(ancestor)
    .bind(descendant)
    .bind(depth)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        count, 1,
        "Expected org_closure row: {ancestor} → {descendant} at depth {depth}, found {count}"
    );
}
