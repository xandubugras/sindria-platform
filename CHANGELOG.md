# Changelog

All notable changes to this project will be documented in this file.

## [v0.1.0-phase1] — 2026-05-01

### Phase 1: Canonical Event Store + 13 OSS Integrations

This release completes Phase 1 of the Sindria Platform. Every integration is wired,
tested, and validated through the full release gate.

#### Infrastructure

- **Postgres 16** — canonical event store with row-level security (RLS), multi-tenant
  isolation via `app.tenant_id` session variable, and deferrable conservation law trigger
  on `event_legs` (DEFERRABLE INITIALLY DEFERRED — fires at COMMIT).
- **ClickHouse** — analytical warehouse receiving CDC events from Debezium via Kafka.
  `financial_events_raw` Kafka engine table + materialized view pipeline.
- **Redpanda** — Kafka-compatible event streaming. Topics: `sindria.financial_events`,
  `sindria.org_nodes`.
- **Debezium** — CDC connector capturing Postgres WAL changes and publishing to Redpanda.
  Connector: `sindria-platform-connector`.
- **Temporal** — durable workflow engine. UI at localhost:8080.
- **Watchman** — sanctions screening sidecar at localhost:8084.
- **Python sidecar** — Splink (entity resolution) + QuantLib (pricing) + CCXT (exchange
  connectivity) at localhost:8090.
- **Cube.js** — semantic layer for analytical queries at localhost:4000.
- **dbt** — transformation layer with invariant tests tagged `tag:invariant`.

#### Domain

- **MinorUnits newtype** — monetary amounts are `MinorUnits(i64)`, never bare `i64`.
  Prevents mixing with `Bps` values at compile time.
- **Bps newtype** — basis points with range validation (0–1_000_000).
- **`apply_bps(amount, bps)`** — checked multiplication with overflow protection.
- **Typed ID newtypes** — `PartyId`, `EventId`, `TenantId`, `FlowId`, `HierarchyId`,
  `NodeId` prevent ID type confusion.

#### Data Model

- **`financial_events`** — canonical append-only event ledger with idempotency key.
- **`event_legs`** — double-entry bookkeeping entries; conservation law enforced by
  deferrable trigger.
- **`tenants`** — multi-tenant root table.
- **`org_nodes`** + **`hierarchy_refresh_queue`** — async hierarchy computation.
- **RLS policies** — `app_user` role sees only rows matching `app.tenant_id`.

#### Translators

- **fx-rate translator** — converts FX rate payloads to canonical `financial_events`.
- **payment translator** — converts payment payloads to canonical `financial_events`.
- **`RawIngester` trait** — dyn-safe translator contract with JSON payload + metadata.

#### Testing

- **47+ unit tests** — all green, no DB required.
- **E2E wiring assertions** (13 total) — full integration tests against live stack.
- **E2E smoke test** (`e2e_37_full_system_smoke_test`) — exercises all 13 components
  end-to-end, must complete in < 5 minutes.
- **Mutation testing** — financial logic modules tested with `cargo-mutants`.

#### Tooling

- **`scripts/lint-financial-arithmetic.sh`** — CI grep check preventing raw `i64`
  arithmetic in financial modules; enforces newtype struct (not alias) invariant.
- **`scripts/release-gate.sh`** — 10-point checklist gate for release readiness.
- **`scripts/rotate-db-credentials.sh`** — zero-downtime DB credential rotation.
- **`scripts/rotate-api-keys.sh`** — key-set pattern for API key rotation.
- **`docs/runbook.md`** — operational runbook covering all services, failure scenarios,
  and operational procedures.

#### CI

- Financial arithmetic lint added after Clippy step in `.github/workflows/ci.yml`.
- Makefile targets: `lint-financial`, `release-gate`, `perf-test`.
