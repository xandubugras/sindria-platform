#!/bin/bash
set -euo pipefail

DEBEZIUM_URL="${DEBEZIUM_URL:-http://localhost:8083}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
CONFIG_FILE="$REPO_ROOT/infra/debezium/connector-config.json"

# Wait for Debezium Connect REST API to be reachable
echo "Waiting for Debezium Connect at $DEBEZIUM_URL ..."
until curl -sf "$DEBEZIUM_URL/connectors" > /dev/null; do
  sleep 2
done
echo "Debezium Connect is up."

# Extract just the "config" block for PUT (update) calls
CONFIG_BLOCK=$(python3 -c '
import json, sys
d = json.load(sys.stdin)
print(json.dumps(d["config"]))
' < "$CONFIG_FILE")

# Try POST first (create); fall back to PUT (update) if connector already exists
if curl -sf -X POST "$DEBEZIUM_URL/connectors" \
     -H "Content-Type: application/json" \
     -d @"$CONFIG_FILE" > /dev/null 2>&1; then
  echo "Connector created."
else
  echo "Connector already exists — updating config..."
  curl -sf -X PUT \
    "$DEBEZIUM_URL/connectors/sindria-platform-connector/config" \
    -H "Content-Type: application/json" \
    -d "$CONFIG_BLOCK" > /dev/null
  echo "Connector config updated."
fi

# Verify the connector is RUNNING
STATUS=$(curl -sf "$DEBEZIUM_URL/connectors/sindria-platform-connector/status" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin); print(d["connector"]["state"])')
echo "Connector status: $STATUS"
[ "$STATUS" = "RUNNING" ] || { echo "ERROR: connector not running"; exit 1; }
