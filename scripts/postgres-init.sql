-- postgres-init.sql
-- Runs once at first container startup via docker-entrypoint-initdb.d.
-- Creates all databases, roles, and grants needed by the platform.

-- ─── Databases ────────────────────────────────────────────────────────────────
CREATE DATABASE sindria_platform;
CREATE DATABASE keycloak;
CREATE DATABASE marble;
CREATE DATABASE temporal;
CREATE DATABASE sindria_test;
CREATE DATABASE opensanctions;

-- ─── Roles ────────────────────────────────────────────────────────────────────

-- app_user: tenant-scoped queries — no BYPASSRLS so RLS policies apply
CREATE ROLE app_user WITH LOGIN PASSWORD 'app_password_dev';
GRANT CONNECT ON DATABASE sindria_platform TO app_user;
GRANT CONNECT ON DATABASE sindria_test TO app_user;

-- platform_system: cross-tenant operations (CDC, hierarchy worker, migrations)
-- Note: "system_user" is a reserved keyword in PostgreSQL 16 — use platform_system.
CREATE ROLE platform_system WITH LOGIN PASSWORD 'system_password_dev' BYPASSRLS;
GRANT CONNECT ON DATABASE sindria_platform TO platform_system;
GRANT CONNECT ON DATABASE sindria_test TO platform_system;

-- test_admin: CREATEDB so sqlx::test can spin up per-test schemas
CREATE ROLE test_admin WITH LOGIN PASSWORD 'test_password_dev' CREATEDB BYPASSRLS;
GRANT CONNECT ON DATABASE sindria_platform TO test_admin;
GRANT CONNECT ON DATABASE sindria_test TO test_admin;

-- replication_user: used by Debezium for logical replication slot
CREATE ROLE replication_user WITH LOGIN PASSWORD 'replication_password_dev' REPLICATION;
GRANT CONNECT ON DATABASE sindria_platform TO replication_user;

-- ─── sindria_platform grants ──────────────────────────────────────────────────
\c sindria_platform

GRANT USAGE ON SCHEMA public TO app_user, platform_system, test_admin;
-- platform_system and test_admin need CREATE to manage the _sqlx_migrations table
GRANT CREATE ON SCHEMA public TO platform_system, test_admin;

-- app_user: read + insert only (RLS will further restrict per-tenant)
GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA public TO app_user;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT SELECT, INSERT ON TABLES TO app_user;

-- platform_system: full DML
GRANT ALL PRIVILEGES ON ALL TABLES IN SCHEMA public TO platform_system;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT ALL ON TABLES TO platform_system;

-- Sequences
GRANT USAGE ON ALL SEQUENCES IN SCHEMA public TO app_user, platform_system;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT USAGE ON SEQUENCES TO app_user, platform_system;

-- replication_user needs SELECT for logical replication
GRANT SELECT ON ALL TABLES IN SCHEMA public TO replication_user;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT SELECT ON TABLES TO replication_user;

-- ─── sindria_test grants ──────────────────────────────────────────────────────
\c sindria_test

GRANT ALL PRIVILEGES ON DATABASE sindria_test TO test_admin;
GRANT USAGE ON SCHEMA public TO test_admin;
GRANT ALL PRIVILEGES ON ALL TABLES IN SCHEMA public TO test_admin;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT ALL ON TABLES TO test_admin;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT ALL ON SEQUENCES TO test_admin;
