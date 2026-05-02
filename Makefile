.PHONY: up down migrate test e2e ci-local check fmt lint deny sqlx-check

# Start all local services (Postgres, ClickHouse, Redpanda, etc.)
up:
	docker compose up -d --wait

down:
	docker compose down

# Run SQLx migrations
migrate:
	cargo sqlx migrate run

# Run unit + integration tests (no Docker required for unit tests)
test:
	cargo nextest run --profile ci

# Run E2E wiring assertions (Docker Compose required)
e2e:
	cargo nextest run --profile e2e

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
