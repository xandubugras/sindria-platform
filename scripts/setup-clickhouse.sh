#!/bin/bash
set -euo pipefail

CH_URL="${CLICKHOUSE_URL:-http://localhost:8123}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
MIGRATIONS_DIR="$REPO_ROOT/clickhouse/migrations"

echo "Waiting for ClickHouse at $CH_URL ..."
until curl -sf "$CH_URL/ping" > /dev/null; do
  echo "  still waiting..."
  sleep 2
done
echo "ClickHouse is up."

# Apply migrations in lexicographic order
for migration_file in "$MIGRATIONS_DIR"/*.sql; do
  echo "Applying $(basename "$migration_file") ..."
  curl -sf "$CH_URL" --data-binary @"$migration_file"
done

echo "ClickHouse setup complete."
