#!/bin/bash
set -euo pipefail

PASS=0
FAIL=0

check() {
  local name="$1"
  local cmd="$2"
  if eval "$cmd" > /dev/null 2>&1; then
    echo "  [ok] $name"
    ((PASS++))
  else
    echo "  [FAIL] $name"
    ((FAIL++))
  fi
}

echo "=== Sindria Platform — Stack Verification ==="

check "Postgres reachable"      "pg_isready -h localhost -p 5433 -U postgres"
check "sindria_platform DB"     "psql postgresql://app_user:app_password_dev@localhost:5433/sindria_platform -c 'SELECT 1'"
check "sindria_test DB"         "psql postgresql://test_admin:test_password_dev@localhost:5433/sindria_test -c 'SELECT 1'"
check "ClickHouse ping"         "curl -sf http://localhost:8123/ping"
check "ClickHouse query"        "curl -sf 'http://localhost:8123/?query=SELECT+1'"
check "Redpanda Kafka port"     "nc -z localhost 9092"
check "Schema Registry"         "curl -sf http://localhost:8081/subjects"
check "Debezium Connect"        "curl -sf http://localhost:8083/connectors"
check "Temporal gRPC port"      "nc -z localhost 7233"
check "Temporal UI"             "curl -sf http://localhost:8080"
check "Watchman ping"           "curl -sf http://localhost:8084/ping"

echo ""
echo "Result: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
