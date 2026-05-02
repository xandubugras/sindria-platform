-- 0009_conservation_trigger.sql
-- Conservation law trigger: Σdebit = Σcredit per (event_id, currency_code)
--
-- MUST be DEFERRABLE INITIALLY DEFERRED — fires at COMMIT, not per-row.
-- Without DEFERRABLE, inserting the first debit leg rejects before any credit
-- exists, making every double-entry transaction impossible.
--
-- Implementation note: CONSTRAINT TRIGGER is required to use DEFERRABLE.
-- Regular triggers cannot be deferred.

CREATE OR REPLACE FUNCTION check_conservation_law()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_net        BIGINT;
    v_currency   TEXT;
    v_event_id   TEXT;
BEGIN
    -- Check all (event_id, currency_code) groups touched by this transaction.
    -- We look at all legs for the affected event_id so the check is correct
    -- even when multiple legs are inserted in the same transaction.
    FOR v_event_id, v_currency, v_net IN
        SELECT
            event_id,
            currency_code,
            SUM(CASE direction
                    WHEN 'credit' THEN  amount_minor
                    ELSE               -amount_minor
                END)
        FROM  event_legs
        WHERE event_id = NEW.event_id
        GROUP BY event_id, currency_code
    LOOP
        IF v_net <> 0 THEN
            RAISE EXCEPTION
                'conservation_law_violated: event_id=% currency=% net=%',
                v_event_id, v_currency, v_net
            USING ERRCODE = 'P0001';
        END IF;
    END LOOP;

    RETURN NEW;
END;
$$;

-- CONSTRAINT TRIGGER is required to support DEFERRABLE.
CREATE CONSTRAINT TRIGGER enforce_conservation_law
AFTER INSERT OR UPDATE ON event_legs
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW EXECUTE FUNCTION check_conservation_law();

COMMENT ON FUNCTION check_conservation_law() IS
    'Enforces Σdebit = Σcredit per (event_id, currency_code). '
    'Called by DEFERRABLE INITIALLY DEFERRED constraint trigger so it fires '
    'at COMMIT, not after each INSERT, enabling multi-leg double-entry writes.';
