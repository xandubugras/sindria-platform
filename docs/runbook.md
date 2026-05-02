# Sindria Platform — Operational Runbook

## Quick Start

```bash
# Start all core services
make up

# Apply migrations
make migrate

# Verify stack
make verify-stack

# Register Debezium CDC
make debezium-register

# Setup ClickHouse Kafka integration
bash scripts/setup-debezium-kafka-to-clickhouse.sh

# Run tests
make test
make e2e  # requires docker stack
```

## Service URLs (Development)

| Service | URL | Notes |
|---------|-----|-------|
| Postgres | localhost:5433 | Port 5433 to avoid conflicts |
| ClickHouse | localhost:8123 | HTTP API |
| Redpanda | localhost:9092 | Kafka-compatible |
| Schema Registry | localhost:8081 | |
| Debezium | localhost:8083 | Kafka Connect |
| Temporal UI | localhost:8080 | Workflow dashboard |
| Watchman | localhost:8084 | Sanctions screening |
| Python Sidecar | localhost:8090 | Splink+QuantLib+CCXT |
| Cube.js | localhost:4000 | Semantic layer |

## Database Roles

| Role | Purpose | BYPASSRLS |
|------|---------|-----------|
| `app_user` | App queries (tenant-scoped) | No |
| `platform_system` | Internal cross-tenant | Yes |
| `test_admin` | sqlx::test (CREATEDB) | Yes |
| `replication_user` | Debezium CDC | No (REPLICATION) |

## CRITICAL: with_tenant() — always required for app queries

```rust
// CORRECT
with_tenant(&pool, tenant_id, |conn| Box::pin(async move {
    sqlx::query!("SELECT * FROM financial_events").fetch_all(conn).await
})).await?;

// WRONG — SET LOCAL outside transaction is a no-op → cross-tenant leak
sqlx::query("SET LOCAL app.tenant_id = $1").bind(tid).execute(&pool).await?;
sqlx::query("SELECT * FROM financial_events").fetch_all(&pool).await?; // LEAK!
```

## Conservation Law Trigger

The trigger is DEFERRABLE INITIALLY DEFERRED. It fires at COMMIT, not per-row.

Verify with:
```bash
psql postgresql://postgres:postgres@localhost:5433/sindria_platform \
  -c "SELECT tgname, tgdeferrable, tginitdeferred FROM pg_trigger WHERE tgname = 'enforce_conservation_law';"
```

## Debezium Replication Slot

Monitor WAL accumulation (must stay below 50GB):
```bash
psql postgresql://postgres:postgres@localhost:5433/sindria_platform \
  -c "SELECT slot_name, pg_size_pretty(pg_wal_lsn_diff(pg_current_wal_lsn(), confirmed_flush_lsn)) AS lag FROM pg_replication_slots;"
```

Alert: if lag > 10GB, check Debezium connector status.

## Common Failure Scenarios

### Debezium connector DOWN
```bash
make debezium-register  # re-register connector
curl http://localhost:8083/connectors/sindria-platform-connector/status
```

### ClickHouse tables empty after Debezium starts
```bash
bash scripts/setup-debezium-kafka-to-clickhouse.sh  # creates Kafka engine + MV
```

### Conservation law trigger missing after migration reset
```bash
make migrate  # re-applies migrations including 0009_conservation_trigger.sql
bash scripts/assert-trigger-deferrable.sql | psql postgresql://postgres:postgres@localhost:5433/sindria_platform
```

### sqlx::test fails with "too many connections"
- nextest.toml CI profile limits to 8 threads
- Each sqlx::test creates a fresh DB — needs CREATEDB on test_admin
- If still failing, reduce pool size: DATABASE_URL="...?pool_max_connections=3"

## MinorUnits / Financial Type Safety

NEVER use raw `i64` for monetary amounts:
```rust
// WRONG — can silently mix amounts with BPS values
let amount: i64 = 10000;
let bps: i64 = 1200;
let result = amount * bps;  // compiles but wrong!

// CORRECT — type system prevents mixing
let amount = MinorUnits::new(10000);
let bps = Bps::new(1200).unwrap();
let result = apply_bps(amount, bps);
```

## Release Process

1. Run `make release-gate` — must pass all Phase 1 criteria
2. Tag release: `git tag -a v0.x.0 -m "Release notes"`
3. Push tag: `git push origin v0.x.0`

See `scripts/release-gate.sh` for the full checklist of release criteria.

## Secrets Rotation

See `scripts/rotate-db-credentials.sh` and `scripts/rotate-api-keys.sh`.

```bash
# Rotate a database role password (zero-downtime)
bash scripts/rotate-db-credentials.sh app_user

# Rotate API keys (follow printed procedure)
bash scripts/rotate-api-keys.sh
```
