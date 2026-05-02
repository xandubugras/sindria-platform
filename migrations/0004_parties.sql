-- 0004_parties.sql
-- Parties are economic actors: legal entities, natural persons, smart contracts,
-- DAOs, clearinghouses, funds, custodians, and regulators.
--
-- PII lives in party_identity_records (a separate table), NOT in parties.
-- This supports LGPD / GDPR "right to erasure": nulling out the identity record
-- erases all PII while keeping the party reference intact in the event ledger.

CREATE TABLE parties (
  id          TEXT PRIMARY KEY,
  tenant_id   TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  party_type  TEXT NOT NULL CHECK (party_type IN (
                'legal_entity',
                'natural_person',
                'smart_contract',
                'dao',
                'clearinghouse',
                'fund',
                'custodian',
                'regulator'
              )),
  name        TEXT,         -- public/trade name, not PII (e.g. "Banco do Brasil S.A.")
  created_at  utc_timestamp NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_parties_tenant ON parties(tenant_id);

COMMENT ON TABLE parties IS
  'Economic actors. PII is intentionally absent — see party_identity_records for LGPD compliance.';
COMMENT ON COLUMN parties.name IS
  'Public/trade name only. CPF, CNPJ, email, and other PII live in party_identity_records.';

-- ---------------------------------------------------------------------------
-- PII separation table (LGPD / SOX)
-- ---------------------------------------------------------------------------
-- Columns may be set to NULL at any time for "right to erasure" compliance.
-- deleted_at records when erasure was requested.
-- The party row in `parties` is never deleted — it is referenced by event_legs.
-- ---------------------------------------------------------------------------

CREATE TABLE party_identity_records (
  id          TEXT PRIMARY KEY DEFAULT gen_random_uuid()::TEXT,
  party_id    TEXT NOT NULL REFERENCES parties(id) ON DELETE RESTRICT,
  tenant_id   TEXT NOT NULL REFERENCES tenants(id),
  full_name   TEXT,          -- nullable after LGPD erasure
  tax_id      TEXT,          -- CPF, CNPJ, EIN, etc. — nullable after erasure
  email       TEXT,          -- nullable after erasure
  deleted_at  utc_timestamp,
  created_at  utc_timestamp NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_party_identity_party ON party_identity_records(party_id);

COMMENT ON TABLE party_identity_records IS
  'Stores PII for LGPD/GDPR compliance. All columns can be set to NULL for right-to-erasure '
  'requests. ON DELETE RESTRICT prevents cascading deletion so the audit trail is preserved.';
