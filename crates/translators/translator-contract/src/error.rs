/// Errors that can occur during translation of a raw payload into canonical events.
#[derive(Debug, thiserror::Error)]
pub enum TranslationError {
    #[error("unknown schema version: {0}")]
    UnknownSchemaVersion(String),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("missing required field: {0}")]
    MissingField(String),
    #[error("idempotency key generation failed: {0}")]
    IdempotencyKeyFailed(String),
}
