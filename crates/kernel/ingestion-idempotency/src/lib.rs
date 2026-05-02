//! Ingestion idempotency guard.
//!
//! Checks an idempotency key before processing a source batch and records it
//! atomically with the Cala write, so duplicate deliveries (network retries,
//! re-queued jobs, etc.) are safely deduplicated.
//!
//! # Protocol
//!
//! ```text
//! 1. BEGIN
//! 2. store.claim(&mut conn, tenant_id, key)
//!        → Claimed       → continue processing
//!        → AlreadySeen   → return original event_ids to caller, skip processing
//! 3. <write financial_events rows>
//! 4. store.release(&mut conn, tenant_id, key, &[event_id_1, event_id_2, ...])
//! 5. COMMIT
//! ```
//!
//! Steps 1-5 run inside a single transaction. `claim` uses `INSERT … ON CONFLICT
//! DO NOTHING` so it is safe under concurrent callers for the same key — only
//! one wins; the other immediately sees `AlreadySeen`.

use sqlx::PgConnection;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Result of an idempotency claim attempt.
#[derive(Debug, PartialEq, Eq)]
pub enum ClaimResult {
    /// Key was not previously seen; the caller should proceed with processing.
    Claimed,
    /// Key was already processed. Contains the event IDs produced from the
    /// original batch so the caller can return them to the upstream.
    AlreadySeen {
        original_event_ids: Vec<String>,
    },
}

/// Errors returned by [`IdempotencyStore`].
#[derive(Debug, Error)]
pub enum IdempotencyError {
    /// The underlying database operation failed.
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    /// `release` was called for a key that has no corresponding `claim` row.
    /// This indicates a programming error (release before claim, or wrong key).
    #[error("release called for unclaimed key: tenant={tenant_id}, key={key}")]
    UnclaimedKey { tenant_id: String, key: String },
}

// ---------------------------------------------------------------------------
// IdempotencyStore
// ---------------------------------------------------------------------------

/// Idempotency guard backed by the `ingestion_idempotency` Postgres table.
///
/// Clone-safe: holds only a `PgPool`.
#[derive(Clone)]
pub struct IdempotencyStore {
    pool: sqlx::PgPool,
}

impl IdempotencyStore {
    /// Create a new store wrapping the given pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }

    /// Return a reference to the underlying pool.
    /// Callers use this to begin transactions before calling `claim` / `release`.
    pub fn pool(&self) -> &sqlx::PgPool {
        &self.pool
    }

    /// Attempt to claim an idempotency key inside an existing transaction.
    ///
    /// # Returns
    /// - `Ok(ClaimResult::Claimed)` if the key is new.
    /// - `Ok(ClaimResult::AlreadySeen { .. })` if the key was already processed.
    ///
    /// # Errors
    /// Returns `IdempotencyError::Database` on any SQL error.
    ///
    /// # Transaction requirement
    /// `conn` must be inside an open transaction. `SET LOCAL` semantics ensure
    /// that any side-effects of `claim` are visible to subsequent statements in
    /// the same transaction and rolled back atomically on error.
    pub async fn claim(
        &self,
        conn: &mut PgConnection,
        tenant_id: &str,
        key: &str,
    ) -> Result<ClaimResult, IdempotencyError> {
        // INSERT … ON CONFLICT DO NOTHING is the lock-free claim.
        // If another concurrent caller already inserted this (tenant_id, key),
        // the INSERT is skipped and rows_affected = 0.
        let outcome = sqlx::query(
            "INSERT INTO ingestion_idempotency(tenant_id, idempotency_key) \
             VALUES($1, $2) \
             ON CONFLICT (tenant_id, idempotency_key) DO NOTHING",
        )
        .bind(tenant_id)
        .bind(key)
        .execute(&mut *conn)
        .await?;

        if outcome.rows_affected() == 1 {
            return Ok(ClaimResult::Claimed);
        }

        // Key already exists — fetch the event_ids recorded at release time.
        let row = sqlx::query_as::<_, (Vec<String>,)>(
            "SELECT event_ids FROM ingestion_idempotency \
             WHERE tenant_id = $1 AND idempotency_key = $2",
        )
        .bind(tenant_id)
        .bind(key)
        .fetch_one(&mut *conn)
        .await?;

        Ok(ClaimResult::AlreadySeen {
            original_event_ids: row.0,
        })
    }

    /// Record the event IDs produced from the batch under the given key.
    ///
    /// Must be called **after** `claim` returns `Claimed` and **before**
    /// committing the transaction, so that a duplicate delivery immediately
    /// after the commit sees the correct event IDs.
    ///
    /// # Errors
    /// - `IdempotencyError::UnclaimedKey` if no row exists for `(tenant_id, key)`.
    /// - `IdempotencyError::Database` on any SQL error.
    pub async fn release(
        &self,
        conn: &mut PgConnection,
        tenant_id: &str,
        key: &str,
        event_ids: &[&str],
    ) -> Result<(), IdempotencyError> {
        let event_ids_owned: Vec<String> = event_ids.iter().map(|s| s.to_string()).collect();

        let outcome = sqlx::query(
            "UPDATE ingestion_idempotency \
             SET event_ids = $3 \
             WHERE tenant_id = $1 AND idempotency_key = $2",
        )
        .bind(tenant_id)
        .bind(key)
        .bind(&event_ids_owned)
        .execute(&mut *conn)
        .await?;

        if outcome.rows_affected() == 0 {
            return Err(IdempotencyError::UnclaimedKey {
                tenant_id: tenant_id.to_string(),
                key: key.to_string(),
            });
        }

        Ok(())
    }
}
