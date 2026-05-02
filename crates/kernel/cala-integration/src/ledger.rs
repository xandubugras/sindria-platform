use async_trait::async_trait;
use crate::LedgerError;

/// Core ledger operations — implemented by CalaLedger in production,
/// MockLedger in tests. This abstraction lets us compile without Cala.
#[async_trait]
pub trait Ledger: Send + Sync {
    /// Post a balanced transaction. All legs must balance per currency.
    async fn post_transaction(
        &self,
        tx_id: &str,
        template_code: &str,
        params: serde_json::Value,
    ) -> Result<(), LedgerError>;

    /// Check if the ledger is healthy (DB connectivity, migrations applied).
    async fn health_check(&self) -> Result<(), LedgerError>;
}

/// A no-op ledger for tests and scaffolding phases.
pub struct MockLedger;

#[async_trait]
impl Ledger for MockLedger {
    async fn post_transaction(
        &self,
        _tx_id: &str,
        _template_code: &str,
        _params: serde_json::Value,
    ) -> Result<(), LedgerError> {
        Ok(())
    }

    async fn health_check(&self) -> Result<(), LedgerError> {
        Ok(())
    }
}
