//! Integration tests for IdempotencyStore.
//!
//! These use `#[sqlx::test]` because claim/release only need the final DB state
//! inspected (no deferred triggers). Auto-rollback isolation is sufficient.

use ingestion_idempotency::{ClaimResult, IdempotencyStore};
use sqlx::PgPool;
use uuid::Uuid;

fn fresh_tenant() -> String {
    Uuid::new_v4().to_string()
}

fn fresh_key(label: &str) -> String {
    format!("{label}-{}", &Uuid::new_v4().to_string()[..8])
}

// ---------------------------------------------------------------------------
// Helper: seed a tenant row (required for FK on ingestion_idempotency)
// ---------------------------------------------------------------------------

async fn seed_tenant(pool: &PgPool) -> String {
    let tenant_id = fresh_tenant();
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'idem-test')")
        .bind(&tenant_id)
        .execute(pool)
        .await
        .unwrap();
    tenant_id
}

// ---------------------------------------------------------------------------
// Test: first claim is Claimed
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../../migrations")]
async fn first_claim_is_claimed(pool: PgPool) {
    let store = IdempotencyStore::new(pool.clone());
    let tenant_id = seed_tenant(&pool).await;
    let key = fresh_key("first");

    let mut tx = pool.begin().await.unwrap();
    let result = store.claim(&mut tx, &tenant_id, &key).await.unwrap();
    tx.commit().await.unwrap();

    assert!(
        matches!(result, ClaimResult::Claimed),
        "first claim must return Claimed"
    );
}

// ---------------------------------------------------------------------------
// Test: duplicate key returns AlreadySeen with original event_ids
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../../migrations")]
async fn duplicate_key_returns_already_seen(pool: PgPool) {
    let store = IdempotencyStore::new(pool.clone());
    let tenant_id = seed_tenant(&pool).await;
    let key = fresh_key("dup");
    let original_event_ids = vec!["event-aaa".to_string(), "event-bbb".to_string()];

    // First: claim + release with event_ids.
    let mut tx = pool.begin().await.unwrap();
    let first = store.claim(&mut tx, &tenant_id, &key).await.unwrap();
    assert!(matches!(first, ClaimResult::Claimed));
    store
        .release(
            &mut tx,
            &tenant_id,
            &key,
            &original_event_ids
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>(),
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // Second: same key → AlreadySeen.
    let mut tx2 = pool.begin().await.unwrap();
    let second = store.claim(&mut tx2, &tenant_id, &key).await.unwrap();
    tx2.commit().await.unwrap();

    match second {
        ClaimResult::AlreadySeen {
            original_event_ids: seen_ids,
        } => {
            assert_eq!(
                seen_ids, original_event_ids,
                "AlreadySeen must return the original event_ids"
            );
        }
        ClaimResult::Claimed => panic!("expected AlreadySeen, got Claimed"),
    }
}

// ---------------------------------------------------------------------------
// Test: same key under different tenants = Claimed (not duplicate)
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../../migrations")]
async fn same_key_different_tenants_is_claimed(pool: PgPool) {
    let store = IdempotencyStore::new(pool.clone());

    let tenant_a = seed_tenant(&pool).await;
    let tenant_b = seed_tenant(&pool).await;
    let shared_key = fresh_key("shared");

    // Claim + release under tenant_a.
    let mut tx_a = pool.begin().await.unwrap();
    let result_a = store.claim(&mut tx_a, &tenant_a, &shared_key).await.unwrap();
    store
        .release(&mut tx_a, &tenant_a, &shared_key, &["event-from-a"])
        .await
        .unwrap();
    tx_a.commit().await.unwrap();
    assert!(matches!(result_a, ClaimResult::Claimed));

    // Claim the same key under tenant_b — must be Claimed (separate namespace).
    let mut tx_b = pool.begin().await.unwrap();
    let result_b = store.claim(&mut tx_b, &tenant_b, &shared_key).await.unwrap();
    tx_b.commit().await.unwrap();

    assert!(
        matches!(result_b, ClaimResult::Claimed),
        "same key under different tenant must be treated as a new claim"
    );
}

// ---------------------------------------------------------------------------
// Test: claim + release in same transaction
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../../migrations")]
async fn claim_and_release_in_same_transaction(pool: PgPool) {
    let store = IdempotencyStore::new(pool.clone());
    let tenant_id = seed_tenant(&pool).await;
    let key = fresh_key("same-tx");
    let event_ids = vec!["ev-1", "ev-2", "ev-3"];

    let mut tx = pool.begin().await.unwrap();

    // Claim.
    let claim_result = store.claim(&mut tx, &tenant_id, &key).await.unwrap();
    assert!(matches!(claim_result, ClaimResult::Claimed));

    // Release (update event_ids) in the same transaction.
    store
        .release(&mut tx, &tenant_id, &key, &event_ids)
        .await
        .unwrap();

    tx.commit().await.unwrap();

    // Verify: a fresh claim must return AlreadySeen with the correct event_ids.
    let mut tx2 = pool.begin().await.unwrap();
    let second = store.claim(&mut tx2, &tenant_id, &key).await.unwrap();
    tx2.commit().await.unwrap();

    match second {
        ClaimResult::AlreadySeen {
            original_event_ids: seen_ids,
        } => {
            let expected: Vec<String> = event_ids.iter().map(|s| s.to_string()).collect();
            assert_eq!(seen_ids, expected);
        }
        ClaimResult::Claimed => panic!("expected AlreadySeen after commit, got Claimed"),
    }
}

// ---------------------------------------------------------------------------
// Test: release without prior claim is an error
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../../migrations")]
async fn release_without_claim_is_error(pool: PgPool) {
    let store = IdempotencyStore::new(pool.clone());
    let tenant_id = seed_tenant(&pool).await;
    let key = fresh_key("no-claim");

    let mut tx = pool.begin().await.unwrap();
    let result = store
        .release(&mut tx, &tenant_id, &key, &["ev-x"])
        .await;
    tx.rollback().await.ok();

    assert!(
        result.is_err(),
        "releasing a key that was never claimed must return an error"
    );
}
