//! Cala ledger integration — single instance per database.
//!
//! # Startup contract
//! 1. Run application migrations (sqlx::migrate!)
//! 2. Initialize Cala (runs its own internal migrations)
//! 3. Register transaction templates (idempotent)
//! 4. Only THEN accept traffic
//!
//! Breaking this order causes undefined behavior.

pub mod batch_queue;
pub mod error;
pub mod ledger;
pub mod startup;
pub mod templates;

pub use error::LedgerError;
pub use ledger::Ledger;
pub use startup::{initialize_ledger, LedgerHandle};
pub use batch_queue::AccountBatchQueue;
