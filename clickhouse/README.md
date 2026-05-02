# ClickHouse Schema — Sindria Platform

## Overview

Three fact tables store the financial event history:

| Table | Purpose |
|---|---|
| `fact_economic_flow_flat` | All debit/credit legs for monetary events |
| `fact_hierarchy_closure_flat` | Org/account hierarchy closure table |
| `fact_price_observation_flat` | Price observations for resources |

All tables share three design invariants: **VersionedCollapsingMergeTree**, **sentinel open-ended periods**, and **Int64 minor-unit amounts**.

---

## Why VersionedCollapsingMergeTree, not ReplacingMergeTree

`ReplacingMergeTree` keeps only the row with the highest `_version` per primary key and silently discards all previous versions. That is fine for "give me the current state" but destroys the bitemporal audit trail: you can never reconstruct what the system knew at a past transaction time.

`VersionedCollapsingMergeTree` stores both the cancellation row (`_sign = -1`) and the replacement row (`_sign = +1`) and sums them. Queries that need the current state use `WHERE _sign = 1` after ClickHouse has merged the pairs; queries that need full history read all rows. This lets us answer both:

- "What is the balance today?" (`WHERE _sign = 1 AND valid_until = '9999-12-31...'`)
- "What did the system record as the balance on 2025-01-15 for the 2025-01-14 close?" (point-in-time query on `tx_from`/`tx_until`)

**Correction flow:**
1. Emit cancellation row: copy the original row, set `_sign = -1`, increment `_version`.
2. Emit replacement row: new values, `_sign = +1`, increment `_version` again.

ClickHouse merges the `-1`/`+1` pair during background compaction; until then both rows coexist and aggregate functions (`SUM`, `COUNT`) cancel correctly because `(-1) + 1 = 0`.

---

## Why sentinel `9999-12-31`, not NULL

ClickHouse primary indexes (`ORDER BY` columns) use skip indexes and bloom filters optimised for range predicates (`valid_until >= now()`). `NULL` values sort last but cannot participate in equality or range comparisons without `isNull()` guards, which defeat index pruning and force full-segment scans.

With the sentinel:

```sql
-- Index-friendly: uses the primary index range scan
WHERE valid_until = toDateTime64('9999-12-31 00:00:00', 6)

-- Index-hostile: forces full-column scan even with indexes
WHERE valid_until IS NULL
```

The sentinel also works identically across JDBC drivers, REST clients, and Cube.js adapters without special NULL handling.

---

## Why Float64 is banned

Financial amounts stored as floating-point accumulate rounding error. `0.1 + 0.2` in IEEE-754 is `0.30000000000000004`. For a ledger that must balance to zero, even a single off-by-one-cent error is a reconciliation failure.

All amounts are stored as **Int64 in minor units** (e.g., cents for USD, pence for GBP, centavos for BRL). Conversion to display format happens in the application layer, never in the database. The minor-unit scale per currency is stored in a separate currency reference table.

---

## How the `_sign` column works for corrections

Each row carries `_sign Int8` with value `+1` (live row) or `-1` (tombstone/cancellation).

**Insert:** `_sign = +1`, `_version = <current LSN or monotonic counter>`

**Correct a past row:**
```
Row A:  _sign=+1, _version=100, amount_minor=1000  -- original
Row B:  _sign=-1, _version=101, amount_minor=1000  -- cancellation (exact copy, _sign flipped)
Row C:  _sign=+1, _version=102, amount_minor=1050  -- correction with new value
```

After ClickHouse background merge, rows A and B cancel out, leaving only row C.

Before merge, aggregate queries must handle both states:

```sql
-- Correct way: respect _sign in aggregations
SELECT party_id, SUM(amount_minor * _sign) AS net
FROM fact_economic_flow_flat
GROUP BY party_id

-- Wrong way: ignores pending cancellations
SELECT party_id, SUM(amount_minor) AS net
FROM fact_economic_flow_flat
WHERE _sign = 1
GROUP BY party_id
```

The materialized view `mv_daily_position` uses `WHERE _sign = 1` because it processes the stream incrementally — each batch arrives already collapsed by the upstream CDC (Debezium) before being written.

---

## Row-Level Tenant Isolation

`0004_row_policies.sql` creates a `ROW POLICY` on each table. The policy filters rows server-side before they reach the query engine:

```sql
USING tenant_id = currentSetting('app.tenant_id', true)
```

The application sets `app.tenant_id` in the session before any query:

```sql
SET app.tenant_id = 'acme-corp-uuid';
SELECT * FROM fact_economic_flow_flat; -- only sees acme-corp rows
```

The second argument `true` to `currentSetting` means "return empty string if not set" rather than throwing an error, so admin connections without the setting see no rows (fail-safe isolation).

---

## Applying Migrations

```bash
# Apply in order — ClickHouse does not have a migration runner built in
clickhouse-client --query "$(cat clickhouse/migrations/0001_fact_economic_flow.sql)"
clickhouse-client --query "$(cat clickhouse/migrations/0002_fact_hierarchy_closure.sql)"
clickhouse-client --query "$(cat clickhouse/migrations/0003_fact_price_observation.sql)"
clickhouse-client --query "$(cat clickhouse/migrations/0004_row_policies.sql)"
clickhouse-client --query "$(cat clickhouse/migrations/0005_materialized_views.sql)"
```
