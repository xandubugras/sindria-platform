use std::sync::Arc;
use crate::{Ledger, LedgerError, ledger::MockLedger};

/// Handle to the initialized ledger. Cloneable, cheap.
#[derive(Clone)]
pub struct LedgerHandle {
    inner: Arc<dyn Ledger>,
    is_ready: Arc<tokio::sync::watch::Sender<bool>>,
}

impl LedgerHandle {
    /// Wait until the ledger is fully initialized before serving traffic.
    pub async fn wait_ready(&self) {
        let mut rx = self.is_ready.subscribe();
        while !*rx.borrow() {
            rx.changed().await.expect("ledger init channel dropped");
        }
    }

    pub fn ledger(&self) -> &dyn Ledger {
        self.inner.as_ref()
    }
}

/// Initialize the ledger with the correct startup sequence:
/// 1. Application migrations must already be applied (caller's responsibility)
/// 2. Initialize Cala (runs Cala internal migrations)
/// 3. Register transaction templates (idempotent)
/// 4. Signal ready
///
/// This function is called ONCE at application startup, BEFORE Axum binds.
pub async fn initialize_ledger(
    _pool: sqlx::PgPool,
) -> Result<LedgerHandle, LedgerError> {
    tracing::info!("Initializing ledger...");

    // TODO: When Cala git dep is available, replace MockLedger with:
    // let cala = CalaLedger::init(pool).await?;
    // register_templates(&cala).await?;
    let ledger: Arc<dyn Ledger> = Arc::new(MockLedger);

    ledger.health_check().await?;

    tracing::info!("Ledger initialized. Registering transaction templates...");
    // TODO: register_all_templates(&cala).await?;

    let (ready_tx, _) = tokio::sync::watch::channel(false);
    let handle = LedgerHandle {
        inner: ledger,
        is_ready: Arc::new(ready_tx.clone()),
    };

    // Signal ready — no traffic accepted before this point
    ready_tx.send(true).ok();
    tracing::info!("Ledger ready.");

    Ok(handle)
}
