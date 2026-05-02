use sqlx::PgPool;
use std::future::Future;
use std::pin::Pin;

/// Validate that `tenant_id` is a well-formed UUID string.
///
/// Postgres `SET LOCAL` does not support bound parameters (`$1`), so we must
/// interpolate the value directly into the SQL string. This validation guards
/// against injection: a UUID contains only `[0-9a-f-]`, no SQL metacharacters.
fn assert_uuid_format(tenant_id: &str) -> Result<(), sqlx::Error> {
    // UUID format: 8-4-4-4-12 hex chars with hyphens, 36 chars total.
    let is_valid = tenant_id.len() == 36
        && tenant_id
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '-');
    if is_valid {
        Ok(())
    } else {
        Err(sqlx::Error::Protocol(format!(
            "with_tenant: tenant_id is not a valid UUID: {tenant_id:?}"
        )))
    }
}

/// Execute a closure inside a transaction with `SET LOCAL app.tenant_id`.
/// This is the ONLY way to query tenant-scoped data in this platform.
///
/// # Safety
/// `SET LOCAL` is scoped to the transaction. When the transaction ends
/// (commit or rollback), the setting is cleared. The pool connection
/// returned to the pool has no tenant context.
///
/// # Panics
/// This function does not panic. Errors from `SET LOCAL`, the closure, or
/// the commit/rollback are propagated as `Err(E)`.
pub async fn with_tenant<F, T, E>(pool: &PgPool, tenant_id: &str, f: F) -> Result<T, E>
where
    F: for<'c> FnOnce(
        &'c mut sqlx::PgConnection,
    ) -> Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'c>>,
    E: From<sqlx::Error>,
{
    assert_uuid_format(tenant_id).map_err(E::from)?;

    let mut tx = pool.begin().await.map_err(E::from)?;

    // SET LOCAL: scoped to this transaction only.
    // Never call SET LOCAL outside a transaction — outside a txn it is a no-op
    // and causes cross-tenant data leaks through the RLS policies.
    //
    // NOTE: Postgres SET does not support bound parameters ($1), so we
    // interpolate the UUID directly. `assert_uuid_format` above ensures the
    // value contains only `[0-9a-f-]` — no SQL metacharacters are possible.
    let set_stmt = format!("SET LOCAL app.tenant_id = '{tenant_id}'");
    sqlx::query(&set_stmt)
        .execute(&mut *tx)
        .await
        .map_err(E::from)?;

    let result = f(&mut tx).await;

    match result {
        Ok(value) => {
            tx.commit().await.map_err(E::from)?;
            Ok(value)
        }
        Err(err) => {
            // Best-effort rollback; ignore secondary error.
            let _ = tx.rollback().await;
            Err(err)
        }
    }
}
