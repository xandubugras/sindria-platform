//! Red-Green-TDD: Schema integration tests.
//!
//! Each test creates a fresh Postgres database via `sqlx::test`, applies all
//! migrations from `../../migrations/`, and asserts the schema is correct.
//!
//! Requirements to run:
//!   export DATABASE_URL="postgres://postgres:postgres@localhost:5432/postgres"
//!   cargo nextest run -p db-tests
//!
//! The tests run in parallel — sqlx::test creates one DB per test automatically.

use sqlx::PgPool;

// ---------------------------------------------------------------------------
// Test 1: Postgres domain `confidence_bps` rejects values outside [0, 10000]
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../migrations")]
async fn confidence_bps_domain_rejects_out_of_range(pool: PgPool) {
    // Sanity: a valid tenant row can be inserted (proves migrations applied).
    let result = sqlx::query(
        "INSERT INTO tenants(id, name) VALUES($1, $2) RETURNING id",
    )
    .bind("00000000-0000-0000-0000-000000000001")
    .bind("test")
    .execute(&pool)
    .await;
    assert!(result.is_ok(), "tenant insert should succeed: {:?}", result.err());

    // Domain lower-bound: 0 is valid.
    let ok_low = sqlx::query("SELECT 0::confidence_bps")
        .execute(&pool)
        .await;
    assert!(ok_low.is_ok(), "confidence_bps should accept 0");

    // Domain upper-bound: 10000 is valid.
    let ok_high = sqlx::query("SELECT 10000::confidence_bps")
        .execute(&pool)
        .await;
    assert!(ok_high.is_ok(), "confidence_bps should accept 10000");

    // One beyond upper-bound: must be rejected.
    let bad_high = sqlx::query("SELECT 10001::confidence_bps")
        .execute(&pool)
        .await;
    assert!(
        bad_high.is_err(),
        "confidence_bps should reject values > 10000"
    );

    // Negative: must be rejected.
    let bad_low = sqlx::query("SELECT (-1)::confidence_bps")
        .execute(&pool)
        .await;
    assert!(
        bad_low.is_err(),
        "confidence_bps should reject negative values"
    );
}

// ---------------------------------------------------------------------------
// Test 2: `financial_events.idempotency_key` is unique per tenant
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../migrations")]
async fn idempotency_key_is_unique_per_tenant(pool: PgPool) {
    let tenant_id = "00000000-0000-0000-0000-000000000001";

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    // Set the session variable so RLS policies let us see our own rows.
    sqlx::query("SET app.tenant_id = '00000000-0000-0000-0000-000000000001'")
        .execute(&pool)
        .await
        .unwrap();

    let insert_sql = "INSERT INTO financial_events(
        tenant_id, event_type, source_system, source_event_id,
        idempotency_key, occurred_at, effective_at
    ) VALUES($1, 'transfer', 'test', 'src-1', 'key-1', NOW(), NOW())";

    // First insert succeeds.
    sqlx::query(insert_sql)
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    // Duplicate idempotency_key for the same tenant must fail.
    let dup = sqlx::query(insert_sql)
        .bind(tenant_id)
        .execute(&pool)
        .await;
    assert!(
        dup.is_err(),
        "duplicate idempotency_key for same tenant should fail"
    );
}

// ---------------------------------------------------------------------------
// Test 3: LGPD erasure nullifies PII but the party row survives
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../migrations")]
async fn lgpd_erasure_nullifies_pii_preserves_party(pool: PgPool) {
    let tenant_id = "00000000-0000-0000-0000-000000000001";
    let party_id = "00000000-0000-0000-0000-000000000002";

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    // Enable RLS context.
    sqlx::query("SET app.tenant_id = '00000000-0000-0000-0000-000000000001'")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
    )
    .bind(party_id)
    .bind(tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO party_identity_records(party_id, tenant_id, full_name, tax_id)
         VALUES($1, $2, 'João Silva', '123.456.789-00')",
    )
    .bind(party_id)
    .bind(tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    // LGPD erasure: set PII columns to NULL and stamp deleted_at.
    sqlx::query(
        "UPDATE party_identity_records
         SET full_name = NULL, tax_id = NULL, deleted_at = NOW()
         WHERE party_id = $1",
    )
    .bind(party_id)
    .execute(&pool)
    .await
    .unwrap();

    // Party row still exists.
    let party_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM parties WHERE id = $1")
            .bind(party_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(party_count, 1, "party row must survive erasure");

    // PII is gone.
    let full_name: Option<String> = sqlx::query_scalar(
        "SELECT full_name FROM party_identity_records WHERE party_id = $1",
    )
    .bind(party_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(full_name.is_none(), "full_name must be NULL after LGPD erasure");
}

// ---------------------------------------------------------------------------
// Test 4: org_nodes CHECK constraint rejects self-referential parent_id
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../migrations")]
async fn org_nodes_self_loop_rejected(pool: PgPool) {
    let tenant_id = "00000000-0000-0000-0000-000000000001";

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    // Self-referential: id == parent_id — must be rejected by the CHECK constraint.
    let bad = sqlx::query(
        "INSERT INTO org_nodes(id, tenant_id, parent_id, label)
         VALUES('same-id', $1, 'same-id', 'bad')",
    )
    .bind(tenant_id)
    .execute(&pool)
    .await;

    assert!(
        bad.is_err(),
        "self-loop (id = parent_id) should be rejected by CHECK constraint"
    );
}

// ---------------------------------------------------------------------------
// Test 5: event_legs direction constraint — only 'debit' or 'credit' allowed
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../migrations")]
async fn event_legs_direction_must_be_debit_or_credit(pool: PgPool) {
    // Use unique IDs to avoid conflicts when tests run in parallel
    let tenant_id = &uuid::Uuid::new_v4().to_string();
    let party_id = &uuid::Uuid::new_v4().to_string();

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    // RLS context — SET LOCAL doesn't support $1 params, must use literal
    // UUID is safe to interpolate (uuid::Uuid::new_v4() only contains hex + hyphens)
    sqlx::query(&format!("SET app.tenant_id = '{tenant_id}'"))
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'natural_person')",
    )
    .bind(party_id)
    .bind(tenant_id)
    .execute(&pool)
    .await
    .unwrap();

    let event_row = sqlx::query(
        "INSERT INTO financial_events(
            tenant_id, event_type, source_system, source_event_id,
            idempotency_key, occurred_at, effective_at
         ) VALUES($1, 'fee', 'test', 'src-2', 'key-leg-1', NOW(), NOW())
         RETURNING id",
    )
    .bind(tenant_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let event_id: String = event_row.try_get("id").unwrap();

    // The conservation trigger is DEFERRABLE INITIALLY DEFERRED — fires at COMMIT.
    // In autocommit mode, a single INSERT is its own transaction.
    // We must insert balanced legs (debit + credit) in the SAME transaction.
    // Test the direction CHECK constraint by wrapping in an explicit transaction.

    // Valid: debit + credit in same tx (conservation satisfied, direction valid)
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO event_legs(event_id, tenant_id, party_id, direction, amount_minor, currency_code)
         VALUES($1, $2, $3, 'debit', 5000, 'BRL')",
    )
    .bind(&event_id).bind(tenant_id).bind(party_id)
    .execute(&mut *tx).await
    .expect("debit insert inside tx should not fail due to direction constraint");

    sqlx::query(
        "INSERT INTO event_legs(event_id, tenant_id, party_id, direction, amount_minor, currency_code)
         VALUES($1, $2, $3, 'credit', 5000, 'BRL')",
    )
    .bind(&event_id).bind(tenant_id).bind(party_id)
    .execute(&mut *tx).await
    .expect("credit insert inside tx should succeed");

    tx.commit().await.expect("balanced debit+credit should commit without conservation error");

    // Invalid direction CHECK: 'unknown' must be rejected regardless of conservation
    let bad = sqlx::query(
        "INSERT INTO event_legs(event_id, tenant_id, party_id, direction, amount_minor, currency_code)
         VALUES($1, $2, $3, 'unknown', 5000, 'BRL')",
    )
    .bind(&event_id).bind(tenant_id).bind(party_id)
    .execute(&pool)
    .await;
    assert!(bad.is_err(), "invalid direction 'unknown' must be rejected by CHECK constraint");
}

// ---------------------------------------------------------------------------
// Test 6: ingestion_idempotency primary key rejects duplicate (tenant, key)
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../migrations")]
async fn ingestion_idempotency_primary_key_is_enforced(pool: PgPool) {
    let tenant_id = "00000000-0000-0000-0000-000000000001";

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    let insert_sql =
        "INSERT INTO ingestion_idempotency(tenant_id, idempotency_key, event_ids)
         VALUES($1, 'batch-001', '{}')";

    sqlx::query(insert_sql)
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    let dup = sqlx::query(insert_sql)
        .bind(tenant_id)
        .execute(&pool)
        .await;

    assert!(
        dup.is_err(),
        "duplicate (tenant_id, idempotency_key) should violate primary key"
    );
}

// ---------------------------------------------------------------------------
// Test 7: party_type CHECK — unknown type rejected
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "../../migrations")]
async fn party_type_check_rejects_unknown_type(pool: PgPool) {
    let tenant_id = "00000000-0000-0000-0000-000000000001";

    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test')")
        .bind(tenant_id)
        .execute(&pool)
        .await
        .unwrap();

    // SET doesn't support $1 params — use format! (UUID only contains safe hex+hyphens)
    sqlx::query(&format!("SET app.tenant_id = '{tenant_id}'"))
        .execute(&pool)
        .await
        .unwrap();

    let bad = sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type)
         VALUES('00000000-0000-0000-0000-000000000099', $1, 'robot')",
    )
    .bind(tenant_id)
    .execute(&pool)
    .await;
    assert!(bad.is_err(), "unknown party_type 'robot' must be rejected");

    // A valid type from the allowed list.
    let ok = sqlx::query(
        "INSERT INTO parties(id, tenant_id, party_type)
         VALUES('00000000-0000-0000-0000-000000000098', $1, 'smart_contract')",
    )
    .bind(tenant_id)
    .execute(&pool)
    .await;
    assert!(ok.is_ok(), "valid party_type 'smart_contract' must be accepted");
}

// helper — sqlx::PgRow implements sqlx::Row
use sqlx::Row;
