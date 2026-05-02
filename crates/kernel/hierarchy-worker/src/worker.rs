//! Background worker loop that drains the `hierarchy_refresh_queue`.
//!
//! Polling strategy:
//! - If a job was processed → immediately check for the next one (drain burst).
//! - If the queue is empty → sleep 500 ms before polling again.
//! - On database error → log and back off 5 s to avoid spinning on a broken connection.
//!
//! Spawn this with `tokio::spawn(run_worker(pool))` in your service binary.

use std::time::Duration;

use crate::{error::WorkerError, recompute};

/// A single row from `hierarchy_refresh_queue`, fetched by the worker.
#[derive(sqlx::FromRow)]
struct QueueJob {
    id: String,
    node_id: String,
}

/// Run the hierarchy refresh worker. Polls the queue continuously.
///
/// This is a long-running async task. Spawn it with `tokio::spawn`.
/// It never returns `Ok(())` in normal operation — the only clean exit
/// is task cancellation.
pub async fn run_worker(pool: sqlx::PgPool) -> Result<(), WorkerError> {
    tracing::info!("hierarchy refresh worker started");

    loop {
        match process_next(&pool).await {
            Ok(true) => {
                // Processed a job — immediately check for more (drain the burst).
            }
            Ok(false) => {
                // Queue is empty — wait before polling again.
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            Err(worker_err) => {
                tracing::error!("hierarchy worker error: {worker_err}");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

/// Dequeue and process one job from `hierarchy_refresh_queue`.
///
/// Returns `Ok(true)` if a job was processed, `Ok(false)` if the queue
/// was empty.
async fn process_next(pool: &sqlx::PgPool) -> Result<bool, WorkerError> {
    // Fetch the oldest unprocessed job (FIFO by enqueued_at).
    // Use the non-macro form so this compiles without a live DB or offline cache.
    let job = sqlx::query_as::<_, QueueJob>(
        "SELECT id, node_id FROM hierarchy_refresh_queue
         WHERE processed_at IS NULL
         ORDER BY enqueued_at ASC
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let Some(job) = job else {
        return Ok(false); // Queue is empty.
    };

    let closure_row_count = recompute::recompute_subtree(pool, &job.node_id).await?;
    recompute::mark_processed(pool, &job.id).await?;

    tracing::debug!(
        node_id = %job.node_id,
        closure_rows = closure_row_count,
        "processed hierarchy refresh job"
    );

    Ok(true)
}
