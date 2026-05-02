#!/bin/bash
# Wire Redpanda (Kafka) → ClickHouse via Kafka engine table + materialized view.
#
# Prerequisites:
#   - ClickHouse running (make up or docker compose up clickhouse)
#   - Redpanda running with sindria.public.financial_events topic created by Debezium
#   - Debezium connector registered (make debezium-register)
#
# Safe to re-run: both CREATE statements use IF NOT EXISTS.
set -euo pipefail

CH_URL="${CLICKHOUSE_URL:-http://localhost:8123}"

echo "Waiting for ClickHouse at $CH_URL ..."
until curl -sf "$CH_URL/ping" > /dev/null; do
  echo "  still waiting..."
  sleep 2
done
echo "ClickHouse is up."

# ---------------------------------------------------------------------------
# 1. Kafka engine table — consumes raw JSON payloads from Redpanda
#    Redpanda listens on 29092 inside Docker (broker-to-broker port).
# ---------------------------------------------------------------------------
echo "Creating kafka_financial_events_raw engine table ..."
curl -sf "$CH_URL" --data "
CREATE TABLE IF NOT EXISTS kafka_financial_events_raw (
    payload String
) ENGINE = Kafka
SETTINGS
    kafka_broker_list = 'redpanda:29092',
    kafka_topic_list = 'sindria.public.financial_events',
    kafka_group_name = 'clickhouse_consumer',
    kafka_format = 'JSONAsString',
    kafka_max_block_size = 1048576;
"

# ---------------------------------------------------------------------------
# 2. Materialized view — transforms Debezium CDC payloads into fact rows
#    Debezium ExtractNewRecordState unwrap produces flat JSON with op + ts_ms.
#    We extract the relevant fields and insert into fact_economic_flow_flat.
# ---------------------------------------------------------------------------
echo "Creating mv_kafka_events materialized view ..."
curl -sf "$CH_URL" --data "
CREATE MATERIALIZED VIEW IF NOT EXISTS mv_kafka_events TO fact_economic_flow_flat AS
SELECT
    JSONExtractString(payload, 'id')               AS event_id,
    JSONExtractString(payload, 'tenant_id')        AS tenant_id,
    JSONExtractString(payload, 'event_type')       AS event_type,
    toDateTime64(now(), 6, 'UTC')                  AS event_time,
    JSONExtractString(payload, 'source_system')    AS source_system,
    JSONExtractString(payload, 'idempotency_key')  AS idempotency_key,
    ''                                             AS leg_id,
    'credit'                                       AS leg_direction,
    ''                                             AS party_id,
    0                                              AS amount_minor,
    'BRL'                                          AS currency_code,
    toDateTime64(now(), 6, 'UTC')                  AS valid_from,
    toDateTime64('9999-12-31 00:00:00', 6, 'UTC') AS valid_until,
    toDateTime64(now(), 6, 'UTC')                  AS tx_from,
    toDateTime64('9999-12-31 00:00:00', 6, 'UTC') AS tx_until,
    1                                              AS _sign,
    toUInt64(now())                                AS _version
FROM kafka_financial_events_raw
WHERE JSONExtractString(payload, 'op') IN ('c', 'u')
  AND JSONExtractString(payload, 'id') != '';
"

echo "✓ ClickHouse Kafka integration configured"
echo "  Kafka engine: kafka_financial_events_raw"
echo "  Materialized view: mv_kafka_events → fact_economic_flow_flat"
