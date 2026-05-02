-- 0006_rls.sql
-- Row Level Security (RLS): tenant isolation.
--
-- How it works:
--   1. The application calls `with_tenant(tenant_uuid)` which sets the
--      session-local GUC `app.tenant_id` inside a transaction.
--   2. Every RLS policy checks `tenant_id = current_setting('app.tenant_id', true)`.
--   3. Superuser / admin roles bypass RLS (Postgres default) — only the
--      `app` role (application service account) is subject to these policies.
--
-- NOTE: `current_setting('app.tenant_id', true)` returns NULL when the GUC is not
-- set (the `true` arg suppresses the error), so an unauthenticated connection
-- sees NO rows on any tenant-isolated table.

ALTER TABLE financial_events         ENABLE ROW LEVEL SECURITY;
ALTER TABLE event_legs               ENABLE ROW LEVEL SECURITY;
ALTER TABLE parties                  ENABLE ROW LEVEL SECURITY;
ALTER TABLE party_identity_records   ENABLE ROW LEVEL SECURITY;

-- financial_events: tenant isolation
CREATE POLICY tenant_isolation_events ON financial_events
  FOR ALL
  USING (tenant_id = current_setting('app.tenant_id', true));

-- event_legs: tenant isolation
CREATE POLICY tenant_isolation_legs ON event_legs
  FOR ALL
  USING (tenant_id = current_setting('app.tenant_id', true));

-- parties: tenant isolation
CREATE POLICY tenant_isolation_parties ON parties
  FOR ALL
  USING (tenant_id = current_setting('app.tenant_id', true));

-- party_identity_records: tenant isolation
CREATE POLICY tenant_isolation_identity ON party_identity_records
  FOR ALL
  USING (tenant_id = current_setting('app.tenant_id', true));

COMMENT ON POLICY tenant_isolation_events ON financial_events IS
  'Prevents any connection from reading or writing another tenant''s events. '
  'Set app.tenant_id via SET LOCAL inside with_tenant() before any query.';
