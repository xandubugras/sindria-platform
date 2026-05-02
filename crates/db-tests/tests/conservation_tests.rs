//! Conservation law tests.
//!
//! IMPORTANT: The conservation trigger is DEFERRABLE INITIALLY DEFERRED — it
//! fires at COMMIT, not at INSERT. `sqlx::test` wraps each test in a
//! transaction that ROLLS BACK (never commits), so the trigger never fires in
//! `sqlx::test` contexts.
//!
//! The metadata tests (`trigger_is_deferrable`, `trigger_function_groups_*`)
//! use `#[sqlx::test]` because they only inspect pg_trigger / pg_proc catalog
//! tables — no commit required.
//!
//! The behavioral tests use `#[tokio::test]` with a shared pool and explicit
//! `tx.commit()` calls so the deferred trigger actually fires.

use sqlx::PgPool;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Metadata tests — these use sqlx::test (no commit needed, checking pg_trigger)
// ---------------------------------------------------------------------------

/// Verify the trigger exists and is DEFERRABLE.
#[sqlx::test(migrations = "../../migrations")]
async fn trigger_is_deferrable(pool: PgPool) {
    let row = sqlx::query!(
        "SELECT tgdeferrable, tginitdeferred
         FROM pg_trigger t
         JOIN pg_class c ON c.oid = t.tgrelid
         WHERE c.relname = 'event_legs' AND t.tgname = 'enforce_conservation_law'"
    )
    .fetch_optional(&pool)
    .await
    .unwrap();

    let row = row.expect("conservation law trigger must exist on event_legs table");
    assert!(row.tgdeferrable, "trigger must be DEFERRABLE");
    assert!(row.tginitdeferred, "trigger must be INITIALLY DEFERRED");
}

/// Verify trigger function groups by (event_id, currency_code) — not globally.
#[sqlx::test(migrations = "../../migrations")]
async fn trigger_function_groups_by_event_id_and_currency(pool: PgPool) {
    let source = sqlx::query_scalar!(
        "SELECT prosrc FROM pg_proc WHERE proname = 'check_conservation_law'"
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(
        source.contains("event_id"),
        "trigger function must GROUP BY or filter on event_id"
    );
    assert!(
        source.contains("currency_code") || source.contains("currency"),
        "trigger function must enforce per-currency balance"
    );
}

// ---------------------------------------------------------------------------
// Commit-based tests — use SchemaHarness to actually COMMIT
// ---------------------------------------------------------------------------

/// MAIN TEST: Unbalanced event is rejected AT COMMIT (not at INSERT).
/// Uses SchemaHarness because sqlx::test never commits.
#[tokio::test]
async fn unbalanced_event_rejected_at_commit() {
    let db_url = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("TEST_DATABASE_URL or DATABASE_URL must be set");

    let pool = PgPool::connect(&db_url).await.unwrap();

    let tenant_id = Uuid::new_v4().to_string();
    let event_id = Uuid::new_v4().to_string();

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    let party_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(&party_id)
    .bind(&tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO financial_events(id, tenant_id, event_type, source_system, source_event_id, \
         idempotency_key, occurred_at, effective_at) \
         VALUES($1, $2, 'payment', 'test', $3, $4, NOW(), NOW())",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(format!("src-unbal-{}", &tenant_id[..8]))
    .bind(format!("idem-unbal-{}", &tenant_id[..8]))
    .execute(&pool)
    .await
    .unwrap();

    // Start a transaction
    let mut tx = pool.begin().await.unwrap();

    // Insert only a DEBIT leg — no matching credit
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'debit', 10000, 'BRL')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party_id)
    .execute(&mut *tx)
    .await
    .unwrap(); // INSERT succeeds — trigger deferred

    // COMMIT fires the deferred trigger
    let commit_result = tx.commit().await;

    assert!(
        commit_result.is_err(),
        "Unbalanced event (debit with no credit) must be rejected at COMMIT"
    );

    let err = commit_result.unwrap_err().to_string();
    assert!(
        err.to_lowercase().contains("conservation") || err.contains("P0001"),
        "Error must mention conservation law, got: {err}"
    );

    // Cleanup
    sqlx::query("DELETE FROM financial_events WHERE id = $1")
        .bind(&event_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM parties WHERE id = $1")
        .bind(&party_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
}

/// Balanced event commits successfully.
#[tokio::test]
async fn balanced_event_commits_successfully() {
    let db_url = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("TEST_DATABASE_URL or DATABASE_URL must be set");

    let pool = PgPool::connect(&db_url).await.unwrap();

    let tenant_id = Uuid::new_v4().to_string();
    let event_id = Uuid::new_v4().to_string();

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    let party_a = Uuid::new_v4().to_string();
    let party_b = Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(&party_a)
    .bind(&tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(&party_b)
    .bind(&tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO financial_events(id, tenant_id, event_type, source_system, source_event_id, \
         idempotency_key, occurred_at, effective_at) \
         VALUES($1, $2, 'payment', 'test', $3, $4, NOW(), NOW())",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(format!("src-bal-{}", &tenant_id[..8]))
    .bind(format!("idem-bal-{}", &tenant_id[..8]))
    .execute(&pool)
    .await
    .unwrap();

    let mut tx = pool.begin().await.unwrap();

    // Balanced: debit 10000 BRL + credit 10000 BRL
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'debit', 10000, 'BRL')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party_a)
    .execute(&mut *tx)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'credit', 10000, 'BRL')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party_b)
    .execute(&mut *tx)
    .await
    .unwrap();

    tx.commit()
        .await
        .expect("Balanced BRL event must commit successfully");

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
    sqlx::query("DELETE FROM parties WHERE id = $1")
        .bind(&party_a)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM parties WHERE id = $1")
        .bind(&party_b)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
}

/// Per-currency enforcement: EUR debit cannot be balanced by USD credit.
#[tokio::test]
async fn cross_currency_imbalance_rejected() {
    let db_url = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("TEST_DATABASE_URL or DATABASE_URL must be set");

    let pool = PgPool::connect(&db_url).await.unwrap();

    let tenant_id = Uuid::new_v4().to_string();
    let event_id = Uuid::new_v4().to_string();

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    let party_a = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(&party_a)
    .bind(&tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO financial_events(id, tenant_id, event_type, source_system, source_event_id, \
         idempotency_key, occurred_at, effective_at) \
         VALUES($1, $2, 'fx', 'test', $3, $4, NOW(), NOW())",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(format!("src-fx-{}", &tenant_id[..8]))
    .bind(format!("idem-fx-{}", &tenant_id[..8]))
    .execute(&pool)
    .await
    .unwrap();

    let mut tx = pool.begin().await.unwrap();

    // EUR debit, USD credit — different currencies
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'debit', 10000, 'EUR')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party_a)
    .execute(&mut *tx)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'credit', 10000, 'USD')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party_a)
    .execute(&mut *tx)
    .await
    .unwrap();

    // EUR has debit but no credit — must fail
    let result = tx.commit().await;
    assert!(
        result.is_err(),
        "EUR debit with only USD credit must fail conservation check"
    );

    // Cleanup (tx already rolled back on err)
    sqlx::query("DELETE FROM financial_events WHERE id = $1")
        .bind(&event_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM parties WHERE id = $1")
        .bind(&party_a)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
}

/// Multi-currency event: both currencies balanced → commit succeeds.
#[tokio::test]
async fn multi_currency_balanced_event_commits() {
    let db_url = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("TEST_DATABASE_URL or DATABASE_URL must be set");

    let pool = PgPool::connect(&db_url).await.unwrap();

    let tenant_id = Uuid::new_v4().to_string();
    let event_id = Uuid::new_v4().to_string();

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    let party = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(&party)
    .bind(&tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO financial_events(id, tenant_id, event_type, source_system, source_event_id, \
         idempotency_key, occurred_at, effective_at) \
         VALUES($1, $2, 'fx', 'test', $3, $4, NOW(), NOW())",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(format!("src-mc-{}", &tenant_id[..8]))
    .bind(format!("idem-mc-{}", &tenant_id[..8]))
    .execute(&pool)
    .await
    .unwrap();

    let mut tx = pool.begin().await.unwrap();

    // EUR balanced: debit 10000 EUR + credit 10000 EUR
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'debit', 10000, 'EUR')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party)
    .execute(&mut *tx)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'credit', 10000, 'EUR')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party)
    .execute(&mut *tx)
    .await
    .unwrap();

    // USD balanced: debit 15000 USD + credit 15000 USD
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'debit', 15000, 'USD')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party)
    .execute(&mut *tx)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'credit', 15000, 'USD')",
    )
    .bind(&event_id)
    .bind(&tenant_id)
    .bind(&party)
    .execute(&mut *tx)
    .await
    .unwrap();

    tx.commit()
        .await
        .expect("Multi-currency balanced event (EUR + USD) must commit successfully");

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
    sqlx::query("DELETE FROM parties WHERE id = $1")
        .bind(&party)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
}

/// Cross-event isolation: two unbalanced events do not cancel each other.
#[tokio::test]
async fn trigger_does_not_aggregate_across_events() {
    let db_url = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("TEST_DATABASE_URL or DATABASE_URL must be set");

    let pool = PgPool::connect(&db_url).await.unwrap();

    let tenant_id = Uuid::new_v4().to_string();
    let event_1 = Uuid::new_v4().to_string();
    let event_2 = Uuid::new_v4().to_string();

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    let party = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(&party)
    .bind(&tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    for (eid, src_suffix, idem_suffix) in [
        (&event_1, "iso-e1", "iso-e1"),
        (&event_2, "iso-e2", "iso-e2"),
    ] {
        sqlx::query(
            "INSERT INTO financial_events(id, tenant_id, event_type, source_system, \
             source_event_id, idempotency_key, occurred_at, effective_at) \
             VALUES($1, $2, 'payment', 'test', $3, $4, NOW(), NOW())",
        )
        .bind(eid)
        .bind(&tenant_id)
        .bind(format!("src-{src_suffix}-{}", &tenant_id[..8]))
        .bind(format!("idem-{idem_suffix}-{}", &tenant_id[..8]))
        .execute(&pool)
        .await
        .unwrap();
    }

    let mut tx = pool.begin().await.unwrap();

    // Event 1: only debit 10000 USD (unbalanced)
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'debit', 10000, 'USD')",
    )
    .bind(&event_1)
    .bind(&tenant_id)
    .bind(&party)
    .execute(&mut *tx)
    .await
    .unwrap();

    // Event 2: only credit 10000 USD (unbalanced, mirrors event_1)
    sqlx::query(
        "INSERT INTO event_legs(id, event_id, tenant_id, party_id, direction, amount_minor, \
         currency_code) VALUES(gen_random_uuid()::text, $1, $2, $3, 'credit', 10000, 'USD')",
    )
    .bind(&event_2)
    .bind(&tenant_id)
    .bind(&party)
    .execute(&mut *tx)
    .await
    .unwrap();

    // If trigger aggregates globally, this wrongly commits.
    // Correct trigger aggregates PER event_id — both events are individually unbalanced.
    let result = tx.commit().await;
    assert!(
        result.is_err(),
        "Trigger must check per event_id, not globally. Both events are individually unbalanced."
    );

    // Cleanup
    sqlx::query("DELETE FROM financial_events WHERE id IN ($1, $2)")
        .bind(&event_1)
        .bind(&event_2)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM parties WHERE id = $1")
        .bind(&party)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
}
