use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("currency mismatch: expected {expected}, got {got}")]
    CurrencyMismatch { expected: String, got: String },

    #[error("conservation law violated: net={net} for event {event_id}")]
    ConservationViolated { event_id: String, net: i64 },

    #[error("invalid state transition from {from} to {to}")]
    InvalidTransition { from: String, to: String },

    #[error("amount overflow")]
    AmountOverflow,
}
