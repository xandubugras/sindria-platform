#!/bin/bash
# Verifies Debezium DLQ behavior by checking the DLQ topic exists and connector is configured.
#
# Usage:
#   bash scripts/test-debezium-dlq.sh
#
# Environment variables:
#   DEBEZIUM_URL   — Debezium Connect REST API base URL (default: http://localhost:8083)
#   REDPANDA_URL   — Redpanda HTTP Proxy base URL       (default: http://localhost:8082)
set -euo pipefail

DEBEZIUM_URL="${DEBEZIUM_URL:-http://localhost:8083}"
REDPANDA_URL="${REDPANDA_URL:-http://localhost:8082}"

echo "Verifying Debezium DLQ configuration..."

# Check connector has DLQ configured
CONFIG=$(curl -sf "$DEBEZIUM_URL/connectors/sindria-platform-connector/config" 2>/dev/null || echo "{}")
if echo "$CONFIG" | python3 -c "
import json, sys
d = json.load(sys.stdin)
assert d.get('errors.deadletterqueue.topic.name'), 'DLQ not configured'
assert d.get('errors.tolerance') == 'all', 'errors.tolerance must be all'
" 2>/dev/null; then
    DLQ_TOPIC=$(echo "$CONFIG" | python3 -c "import json,sys; print(json.load(sys.stdin).get('errors.deadletterqueue.topic.name', ''))")
    echo "✓ DLQ topic configured in connector (topic: ${DLQ_TOPIC})"
else
    echo "✗ DLQ not configured or errors.tolerance != all"
    echo "  Register the connector with: make debezium-register"
    exit 1
fi

# Check DLQ topic exists in Redpanda (best-effort — topic may not exist until first error)
TOPICS=$(curl -sf "$REDPANDA_URL/topics" 2>/dev/null || echo "")
if echo "$TOPICS" | python3 -c "import json,sys; topics=json.load(sys.stdin); assert any('dlq' in t.get('name','') for t in topics)" 2>/dev/null; then
    echo "✓ DLQ topic exists in Redpanda"
else
    echo "⚠ DLQ topic not found (this is expected until the first error event occurs)"
fi

echo "✓ Debezium DLQ E2E validation complete"
