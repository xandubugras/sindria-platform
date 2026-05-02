# Sindria Platform

Global financial data platform. Rust + Cala + Lana + Postgres. Connects any financial system to a canonical REA event model.

**Full plan:** `/Users/alexandredubugras/.claude/plans/plan-global-financial-platform.md`

## Stack

- **Language:** Rust + Tokio + Axum + SQLx (matches Cala/Lana exactly)
- **Ledger:** Cala (Apache-2.0, embedded as Rust library)
- **Reference:** Lana Bank (Apache-2.0, kernel/app patterns)
- **DB:** PostgreSQL (canonical event store), ClickHouse (analytics, Phase 2)
- **Testing:** `cargo nextest`, `sqlx::test`, `proptest`, `wiremock`
- **Python sidecar:** Splink (entity resolution) + QuantLib (pricing) + CCXT (exchanges)

## Running

```bash
make up          # Docker Compose: Postgres + all OSS services
make migrate     # Run SQLx migrations
make test        # cargo nextest run --profile ci
make e2e         # cargo nextest run --profile e2e (Docker Compose required)
make ci-local    # Full CI: test + clippy + deny + sqlx-prepare check
```

## Development Methodology

Multi-agent Red-Green-TDD:
1. **Red Agent** writes failing tests (`sqlx::test`, `proptest`, `wiremock`)
2. **Green Agent** writes minimal implementation to pass them
3. **Review Agent** hardens (clippy, edge cases, cargo-mutants)

## Critical Rules

1. **No raw `i64` arithmetic in financial modules** — use `MinorUnits` and `Bps` newtypes
2. **All DB queries inside `with_tenant()` wrapper** — never `SET LOCAL` outside a transaction
3. **Conservation law is a Postgres trigger** (`DEFERRABLE INITIALLY DEFERRED`) — test with commit-based `SchemaHarness`, not `sqlx::test`
4. **`observed_at` is stamped by the gateway** — translators never set it
5. **Cargo.lock is always committed** — this is a binary workspace
6. **`cargo deny check` must pass** — no banned licenses (ELv2 allowed for Marble only)

## Committed OSS Projects

| Core | Role |
|------|------|
| Hyperswitch | PSP orchestration (upstream-tracked, never modified) |
| Cala | Ledger engine (embedded Rust library) |
| Lana Bank | Reference architecture (not a runtime dep) |
| PostgreSQL | Canonical event store |
| QuantLib | Securities/derivatives pricing (Python sidecar) |
| Splink | Entity resolution (Python sidecar) |
| Moov Watchman + OpenSanctions | Sanctions/PEP screening |
| Cube Core | Semantic layer + metrics |
| ClickHouse | Analytical warehouse (Phase 2) |
| Marble | AML/fraud rules engine (ELv2, self-hosted) |
| dbt Core | Warehouse transformations |

## Testing Patterns

```rust
// Database tests — per-test schema, real Postgres, auto-rollback
#[sqlx::test(migrations = "../../migrations")]
async fn my_test(pool: PgPool) { ... }

// Conservation law tests — must COMMIT to fire deferred trigger
// Use SchemaHarness from crates/test-support, NOT #[sqlx::test]

// Financial invariant tests — simplex BPS sampling
proptest! {
    fn bps_allocation_conserves(gross in 1i64..=1_000_000_000i64, bps in bps_simplex(5)) {
        let allocations = allocate_bps(gross, &bps).unwrap();
        prop_assert_eq!(allocations.iter().map(|(_, a)| a).sum::<i64>(), gross);
    }
}
```

## Architecture

```
crates/
  kernel/         # REA model, Cala integration, compliance events
  translators/    # One crate per data source (Hyperswitch, Belvo, Plaid, Xero, NetSuite...)
  services/       # API gateway, event store, derivation, KYC orchestrator...
  adapters/       # Postgres, ClickHouse, Watchman, Marble, Temporal...
  testing/        # Shared test utilities (SchemaHarness, wiremock fixtures, proptest strategies)
python-sidecar/   # FastAPI: Splink + QuantLib + CCXT (one process)
migrations/       # SQLx migrations (shared workspace root)
dbt/              # Warehouse transformations
cube/             # Semantic layer definitions
infra/            # Kubernetes, Helm, Docker Compose
