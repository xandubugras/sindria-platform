#!/bin/bash
set -euo pipefail

echo "Waiting for Redpanda to be healthy..."
until docker compose exec -T redpanda rpk cluster health 2>/dev/null | grep -q "Healthy:.*true"; do
  echo "  still waiting..."
  sleep 3
done
echo "Redpanda is healthy."

# Topics: 30-day retention, 3 partitions, 1 replica (single-node dev)
TOPICS=(
  "sindria.financial_events"
  "sindria.event_legs"
  "sindria.org_nodes"
  "sindria.org_closure"
  "sindria.dlq"
  "sindria.hierarchy.refresh"
  "sindria.ingestion.canonical"
  "debezium.configs"
  "debezium.offsets"
  "debezium.status"
)

for topic in "${TOPICS[@]}"; do
  docker compose exec -T redpanda rpk topic create "$topic" \
    --partitions 3 \
    --replicas 1 \
    --config retention.ms=2592000000 2>/dev/null \
    && echo "  created: $topic" \
    || echo "  already exists: $topic"
done

echo "Redpanda topics ready."
