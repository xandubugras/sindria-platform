use sqlx::PgPool;

/// Application pool — RLS enforced, tenant-scoped queries only.
/// Role: app_user (no BYPASSRLS).
#[derive(Clone)]
pub struct AppPool(PgPool);

/// System pool — BYPASSRLS role, cross-tenant operations only.
/// Used by: consolidation, derivation, reconciliation services.
/// NEVER exposed to user-facing request handlers.
#[derive(Clone)]
pub struct SystemPool(PgPool);

impl AppPool {
    pub fn new(pool: PgPool) -> Self {
        Self(pool)
    }

    pub fn inner(&self) -> &PgPool {
        &self.0
    }
}

impl SystemPool {
    pub fn new(pool: PgPool) -> Self {
        Self(pool)
    }

    pub fn inner(&self) -> &PgPool {
        &self.0
    }
}

pub async fn create_app_pool(database_url: &str) -> Result<AppPool, sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(20)
        .connect(database_url)
        .await?;
    Ok(AppPool::new(pool))
}

pub async fn create_system_pool(database_url: &str) -> Result<SystemPool, sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await?;
    Ok(SystemPool::new(pool))
}
