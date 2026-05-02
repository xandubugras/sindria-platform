-- assert-trigger-deferrable.sql
-- CI assertion: verifies enforce_conservation_law trigger exists on event_legs
-- and is configured as DEFERRABLE INITIALLY DEFERRED.
--
-- Usage:
--   psql $DATABASE_URL -f scripts/assert-trigger-deferrable.sql
--
-- Exits non-zero if the trigger is missing or misconfigured.
-- Run after migrations to confirm the conservation law is correctly wired.

DO $$
DECLARE
    v_count INTEGER;
BEGIN
    SELECT COUNT(*) INTO v_count
    FROM pg_trigger t
    JOIN pg_class c ON c.oid = t.tgrelid
    WHERE c.relname      = 'event_legs'
      AND t.tgname        = 'enforce_conservation_law'
      AND t.tgdeferrable  = true
      AND t.tginitdeferred = true;

    IF v_count = 0 THEN
        RAISE EXCEPTION
            'ASSERTION FAILED: enforce_conservation_law trigger on event_legs '
            'is missing or is not DEFERRABLE INITIALLY DEFERRED. '
            'Run migration 0009_conservation_trigger.sql.';
    END IF;

    RAISE NOTICE 'OK: enforce_conservation_law is DEFERRABLE INITIALLY DEFERRED on event_legs';
END;
$$;
