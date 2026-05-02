.PHONY: up down setup migrate test e2e ci-local check fmt lint deny sqlx-check verify-stack lint-financial release-gate perf-test

# Start core services, wait for health, then run post-start setup
up:
	docker compose up -d postgres clickhouse redpanda debezium temporal temporal-ui watchman
	@echo "Waiting for core services to be healthy..."
	docker compose wait postgres clickhouse
	bash scripts/setup-clickhouse.sh
	bash scripts/setup-redpanda.sh
	@echo "✓ Stack ready — run 'make migrate' to apply SQLx migrations"

# Post-start setup only (ClickHouse tables + Redpanda topics)
# Useful when containers are already running but need re-initialization
setup:
	bash scripts/setup-clickhouse.sh
	bash scripts/setup-redpanda.sh

# Register Debezium connector (run after migrations)
debezium-register:
	bash infra/debezium/register-connector.sh

# Verify all services are reachable and functional
verify-stack:
	bash scripts/verify-stack.sh

down:
	docker compose down

# Run SQLx migrations (uses superuser so the _sqlx_migrations table can be created)
migrate:
	DATABASE_URL=postgresql://postgres:postgres@localhost:5433/sindria_platform cargo sqlx migrate run

# Run unit + integration tests (no Docker required for unit tests)
test:
	cargo nextest run --profile ci

# Run E2E wiring assertions (Docker Compose required)
e2e:
	DATABASE_URL=postgresql://postgres:postgres@localhost:5433/sindria_platform \
	TEST_DATABASE_URL=postgresql://test_admin:test_password_dev@localhost:5433/sindria_test \
	CLICKHOUSE_URL=http://localhost:8123 \
	cargo nextest run --profile e2e --include-ignored

# Full CI gate — matches GitHub Actions exactly
ci-local: check fmt lint deny sqlx-check test
	@echo "✓ All CI gates passed"

# Cargo check (fast compilation check)
check:
	cargo check --workspace

# Format check
fmt:
	cargo fmt --all -- --check

# Clippy — zero warnings allowed
lint:
	cargo clippy --workspace --all-targets -- -D warnings

# License + advisory check
deny:
	cargo deny check

# Verify sqlx offline cache is up to date
sqlx-check:
	SQLX_OFFLINE=true cargo sqlx prepare --workspace --check

# Generate/update sqlx offline cache (run after schema changes)
sqlx-prepare:
	cargo sqlx prepare --workspace

# Mutation testing on financial logic modules
mutation-test:
	cargo mutants --package domain --package crates/kernel/conservation-law \
	  --timeout 60 --output mutation-report/
	@grep -q "missed" mutation-report/summary.txt && exit 1 || exit 0

# cargo-audit security scan
audit:
	cargo audit

# Smoke test (all components, full stack)
smoke: up
	cargo nextest run --profile e2e tests::e2e::full_system_smoke

# Financial arithmetic lint — verifies MinorUnits/Bps newtype safety
lint-financial:
	bash scripts/lint-financial-arithmetic.sh

# Release gate — verifies all Phase 1 criteria before tagging
release-gate:
	bash scripts/release-gate.sh

# Performance baseline (requires Docker Compose up + migrations)
perf-test:
	DATABASE_URL=postgresql://postgres:postgres@localhost:5433/sindria_platform \
	cargo nextest run -p performance-tests -- --include-ignored
