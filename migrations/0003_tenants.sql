-- 0003_tenants.sql
-- Tenants are the top-level isolation boundary for Row Level Security.
-- Every table with multi-tenant data carries a tenant_id FK to this table.

CREATE TABLE tenants (
  id          TEXT PRIMARY KEY
                CHECK (id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'),
  name        TEXT NOT NULL,
  created_at  utc_timestamp NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE tenants IS
  'Top-level isolation boundary. Every multi-tenant row carries a tenant_id FK here.';
COMMENT ON COLUMN tenants.id IS
  'UUID stored as TEXT with a CHECK constraint — avoids the uuid extension dependency in tenant lookups.';
