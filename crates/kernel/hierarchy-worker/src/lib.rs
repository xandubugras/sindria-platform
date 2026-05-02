//! Background worker that processes the `hierarchy_refresh_queue`.
//!
//! # Architecture
//!
//! ```text
//! org_nodes INSERT/UPDATE/DELETE
//!     → lightweight Postgres trigger: INSERT one row into hierarchy_refresh_queue  (O(1))
//!     → this worker polls the queue
//!     → recompute::recompute_subtree: incremental closure recompute               (O(subtree))
//!     → org_closure updated
//! ```
//!
//! The trigger is intentionally O(1): it only enqueues. Heavy work is here.
//!
//! # Usage
//!
//! ```rust,no_run
//! # use sqlx::PgPool;
//! # async fn example(pool: PgPool) {
//! tokio::spawn(hierarchy_worker::worker::run_worker(pool));
//! # }
//! ```

pub mod error;
pub mod recompute;
pub mod worker;
