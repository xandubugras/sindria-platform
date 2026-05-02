//! Worker error type.

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("worker stopped unexpectedly")]
    Stopped,
}
