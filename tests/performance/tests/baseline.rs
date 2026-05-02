//! Performance baseline tests.
//!
//! These tests are **not** run in CI — they exist to document and guard the
//! ingestion throughput target of ≥ 1,000 events/second at P99 ≤ 100ms.
//!
//! # Running
//! ```bash
//! make perf-test
//! ```
//!
//! Results are written to `docs/performance-baseline.md` for tracking over time.

use std::time::{Duration, Instant};

const TARGET_EVENTS_PER_SEC: u64 = 1_000;
const TEST_DURATION: Duration = Duration::from_secs(10);
const P99_LATENCY_TARGET: Duration = Duration::from_millis(100);

/// Measure raw INSERT throughput against the `financial_events` table.
///
/// Runs for [`TEST_DURATION`] seconds using a 20-connection pool and reports:
/// - Achieved TPS (warn if below [`TARGET_EVENTS_PER_SEC`])
/// - P50 and P99 per-event latency
/// - Total events inserted
///
/// Results are written to `docs/performance-baseline.md`.
#[tokio::test]
#[ignore = "performance test — run with: make perf-test"]
async fn perf_ingestion_throughput_1k_events_per_second() {
    let db_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgresql://postgres:postgres@localhost:5433/sindria_platform".to_string()
    });

    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(20)
        .connect(&db_url)
        .await
        .expect("perf-test: failed to connect to database");

    // Seed an isolated tenant for this run
    let tenant_id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO tenants(id, name) VALUES($1, 'perf-test')")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .expect("perf-test: failed to seed tenant");

    let start = Instant::now();
    let mut event_count = 0u64;
    let mut latencies: Vec<Duration> = Vec::new();

    while start.elapsed() < TEST_DURATION {
        let event_start = Instant::now();

        let event_id = uuid::Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO financial_events(\
                 id, tenant_id, event_type, source_system, \
                 source_event_id, idempotency_key, occurred_at, effective_at\
             ) VALUES($1, $2, 'payment', 'perf-test', $3, $4, NOW(), NOW())",
        )
        .bind(&event_id)
        .bind(&tenant_id)
        .bind(&event_id) // source_event_id == event_id for uniqueness
        .bind(&event_id) // idempotency_key == event_id for uniqueness
        .execute(&pool)
        .await
        .expect("perf-test: INSERT failed");

        latencies.push(event_start.elapsed());
        event_count += 1;
    }

    let total_elapsed = start.elapsed();
    let achieved_tps = event_count as f64 / total_elapsed.as_secs_f64();

    latencies.sort_unstable();
    let p50_latency = latencies[latencies.len() / 2];
    let p99_index = (latencies.len() as f64 * 0.99) as usize;
    let p99_latency = latencies[p99_index.min(latencies.len() - 1)];

    eprintln!("=== Performance Baseline ===");
    eprintln!("  Total events : {event_count}");
    eprintln!("  Elapsed      : {total_elapsed:.2?}");
    eprintln!("  TPS          : {achieved_tps:.0}");
    eprintln!("  P50 latency  : {p50_latency:.2?}");
    eprintln!("  P99 latency  : {p99_latency:.2?}");
    eprintln!("  TPS target   : {TARGET_EVENTS_PER_SEC}");
    eprintln!("  P99 target   : {P99_LATENCY_TARGET:.2?}");

    if achieved_tps < TARGET_EVENTS_PER_SEC as f64 {
        eprintln!(
            "⚠ TPS {achieved_tps:.0} is below target {TARGET_EVENTS_PER_SEC}"
        );
    } else {
        eprintln!("✓ TPS {achieved_tps:.0} meets target {TARGET_EVENTS_PER_SEC}");
    }

    if p99_latency > P99_LATENCY_TARGET {
        eprintln!(
            "⚠ P99 latency {p99_latency:.2?} exceeds {P99_LATENCY_TARGET:.2?} target"
        );
    } else {
        eprintln!(
            "✓ P99 latency {p99_latency:.2?} within {P99_LATENCY_TARGET:.2?} target"
        );
    }

    // Persist results for tracking
    let doc_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/performance-baseline.md");
    let markdown = format!(
        "# Performance Baseline\n\n\
         Generated: {}\n\n\
         | Metric | Value | Target |\n\
         |--------|-------|--------|\n\
         | TPS | {achieved_tps:.0} | ≥ {TARGET_EVENTS_PER_SEC} |\n\
         | P50 latency | {p50_latency:.2?} | — |\n\
         | P99 latency | {p99_latency:.2?} | ≤ {P99_LATENCY_TARGET:.2?} |\n\
         | Total events | {event_count} | — |\n\
         | Duration | {total_elapsed:.2?} | {TEST_DURATION:.2?} |\n",
        chrono::Utc::now().format("%Y-%m-%d %H:%M UTC"),
    );
    if let Err(err) = std::fs::write(&doc_path, &markdown) {
        eprintln!("⚠ Failed to write performance baseline doc: {err}");
    } else {
        eprintln!("✓ Results written to {}", doc_path.display());
    }

    // Cleanup: remove perf-test tenant and its events
    sqlx::query("DELETE FROM financial_events WHERE tenant_id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("DELETE FROM tenants WHERE id = $1")
        .bind(&tenant_id)
        .execute(&pool)
        .await
        .ok();
}
