#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    #[error("ledger not initialized — call initialize_ledger() before use")]
    NotInitialized,
    #[error("template registration failed: {0}")]
    TemplateRegistration(String),
    #[error("transaction post failed: {0}")]
    TransactionPost(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("concurrent init: ledger already initializing")]
    AlreadyInitializing,
}
