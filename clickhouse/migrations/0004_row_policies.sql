-- Tenant isolation via ClickHouse ROW POLICY
-- Each tenant gets its own policy using currentSetting('app.tenant_id', true)
CREATE ROW POLICY IF NOT EXISTS tenant_isolation_flow
    ON fact_economic_flow_flat
    FOR SELECT
    USING tenant_id = currentSetting('app.tenant_id', true)
    TO ALL;

CREATE ROW POLICY IF NOT EXISTS tenant_isolation_hierarchy
    ON fact_hierarchy_closure_flat
    FOR SELECT
    USING tenant_id = currentSetting('app.tenant_id', true)
    TO ALL;

CREATE ROW POLICY IF NOT EXISTS tenant_isolation_prices
    ON fact_price_observation_flat
    FOR SELECT
    USING tenant_id = currentSetting('app.tenant_id', true)
    TO ALL;
