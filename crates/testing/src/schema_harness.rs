//! Schema-isolated test harness for commit-based constraint tests.
//!
//! # Why this exists
//!
//! `sqlx::test` wraps every test body in a transaction that **rolls back** at
//! the end — it never commits. That is perfect for most tests, but some DB
//! constraints (specifically `DEFERRABLE INITIALLY DEFERRED` triggers) only fire
//! at `COMMIT`. To test those you need real commits, which means you need
//! real isolation — otherwise tests corrupt each other.
//!
//! `SchemaHarness` solves this by:
//!
//! 1. Creating a throw-away Postgres schema (`test_<uuid>`) per test instance.
//! 2. Running all migrations inside that schema.
//! 3. Exposing a `PgPool` that has `search_path` set to the isolated schema.
//! 4. Dropping the schema in `drop()`, cleaning up completely.
//!
//! # Usage
//!
//! ```rust,ignore
//! #[tokio::test]
//! async fn my_commit_based_test() {
//!     let harness = SchemaHarness::create().await;
//!     let tenant_id = harness.seed_tenant().await;
//!     let party_id  = harness.seed_party(&tenant_id).await;
//!
//!     // ... run your commit-based logic against harness.pool ...
//!
//!     harness.drop().await;
//! }
//! ```

use sqlx::PgPool;
use uuid::Uuid;

/// Isolated schema environment for a single commit-based test.
pub struct SchemaHarness {
    /// Pool with `search_path` locked to `self.schema`.
    pub pool: PgPool,
    /// The temporary schema name, e.g. `test_3f2a1b`.
    pub schema: String,
    /// A pre-seeded tenant UUID string for convenience.
    pub tenant_id: String,
}

impl SchemaHarness {
    /// Create a fresh schema, run all migrations, seed a default tenant.
    ///
    /// `TEST_DATABASE_URL` or `DATABASE_URL` must be set in the environment.
    pub async fn create() -> Self {
        let db_url = std::env::var("TEST_DATABASE_URL")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("TEST_DATABASE_URL or DATABASE_URL must be set for SchemaHarness tests");

        // Unique schema name: `test_` + first 8 hex chars of a UUID.
        let schema_name = format!("test_{}", &Uuid::new_v4().to_string().replace('-', "")[..12]);

        // Connect to the default schema to create ours.
        let admin_pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&db_url)
            .await
            .expect("SchemaHarness: failed to connect to database");

        // Create the isolated schema.
        sqlx::query(&format!("CREATE SCHEMA IF NOT EXISTS \"{schema_name}\""))
            .execute(&admin_pool)
            .await
            .expect("SchemaHarness: failed to create test schema");

        // Build a pool with search_path set to our isolated schema.
        let schema_url = if db_url.contains('?') {
            format!("{db_url}&options=-csearch_path%3D{schema_name}")
        } else {
            format!("{db_url}?options=-csearch_path%3D{schema_name}")
        };

        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(5)
            .connect(&schema_url)
            .await
            .expect("SchemaHarness: failed to create schema-scoped pool");

        // Run migrations inside the isolated schema.
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("SchemaHarness: migrations failed");

        let harness = Self {
            pool,
            schema: schema_name,
            tenant_id: String::new(), // will be set below
        };

        let tenant_id = harness.seed_tenant().await;

        Self {
            tenant_id,
            ..harness
        }
    }

    /// Drop the isolated schema and all objects inside it.
    pub async fn drop(self) {
        // Use a fresh admin pool (the schema-scoped pool points to a schema
        // we're about to delete, so we open an unrestricted connection).
        let db_url = std::env::var("TEST_DATABASE_URL")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .unwrap();

        let admin_pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&db_url)
            .await
            .expect("SchemaHarness::drop: failed to connect");

        sqlx::query(&format!(
            "DROP SCHEMA IF EXISTS \"{}\" CASCADE",
            self.schema
        ))
        .execute(&admin_pool)
        .await
        .expect("SchemaHarness::drop: failed to drop schema");
    }

    /// Insert a new tenant row and return its UUID string.
    pub async fn seed_tenant(&self) -> String {
        let tenant_id = Uuid::new_v4().to_string();

        sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'test-tenant')")
            .bind(&tenant_id)
            .execute(&self.pool)
            .await
            .expect("SchemaHarness::seed_tenant: insert failed");

        tenant_id
    }

    /// Insert a new party row under the given tenant and return the party UUID string.
    pub async fn seed_party(&self, tenant_id: &str) -> String {
        let party_id = Uuid::new_v4().to_string();

        sqlx::query(
            "INSERT INTO parties(id, tenant_id, party_type) VALUES($1, $2, 'legal_entity')",
        )
        .bind(&party_id)
        .bind(tenant_id)
        .execute(&self.pool)
        .await
        .expect("SchemaHarness::seed_party: insert failed");

        party_id
    }

    /// Insert a minimal `financial_events` row and return its UUID string.
    pub async fn seed_financial_event(&self, tenant_id: &str) -> String {
        let event_id = Uuid::new_v4().to_string();
        let short = &tenant_id[..8];

        sqlx::query(
            "INSERT INTO financial_events(id, tenant_id, event_type, source_system, \
             source_event_id, idempotency_key, occurred_at, effective_at) \
             VALUES($1, $2, 'payment', 'test', $3, $4, NOW(), NOW())",
        )
        .bind(&event_id)
        .bind(tenant_id)
        .bind(format!("src-{short}-{}", &event_id[..8]))
        .bind(format!("idem-{short}-{}", &event_id[..8]))
        .execute(&self.pool)
        .await
        .expect("SchemaHarness::seed_financial_event: insert failed");

        event_id
    }

    /// Return the schema name (useful for logging / debugging).
    pub fn schema_name(&self) -> &str {
        &self.schema
    }
}
