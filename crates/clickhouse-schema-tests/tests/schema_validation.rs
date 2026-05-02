//! ClickHouse schema validation tests.
//!
//! These tests validate the SQL migration files without a live ClickHouse
//! connection. They parse/lint the SQL as strings and assert the required
//! structural patterns are present.
//!
//! Run with:
//!   cargo test -p clickhouse-schema-tests

const FLOW_TABLE_SQL: &str =
    include_str!("../../../clickhouse/migrations/0001_fact_economic_flow.sql");
const HIERARCHY_SQL: &str =
    include_str!("../../../clickhouse/migrations/0002_fact_hierarchy_closure.sql");
const PRICES_SQL: &str =
    include_str!("../../../clickhouse/migrations/0003_fact_price_observation.sql");
const ROW_POLICIES_SQL: &str =
    include_str!("../../../clickhouse/migrations/0004_row_policies.sql");

#[test]
fn flow_table_uses_versioned_collapsing_not_replacing() {
    assert!(
        FLOW_TABLE_SQL.contains("VersionedCollapsingMergeTree"),
        "Must use VersionedCollapsingMergeTree, not ReplacingMergeTree"
    );
    assert!(
        !FLOW_TABLE_SQL.contains("ReplacingMergeTree"),
        "Must NOT use ReplacingMergeTree — it doesn't preserve bitemporal history correctly"
    );
}

#[test]
fn no_float_columns_in_any_table() {
    let all_sql = [FLOW_TABLE_SQL, HIERARCHY_SQL, PRICES_SQL];
    for sql in &all_sql {
        assert!(!sql.contains("Float32"), "Float32 banned — use Int64 minor units for money");
        assert!(!sql.contains("Float64"), "Float64 banned — use Int64 minor units for money");
        assert!(!sql.contains("Decimal"), "Decimal banned — use Int64 minor units for money");
    }
}

#[test]
fn all_tables_have_sign_and_version_columns() {
    let tables = [FLOW_TABLE_SQL, HIERARCHY_SQL, PRICES_SQL];
    for sql in &tables {
        assert!(
            sql.contains("_sign") && sql.contains("Int8"),
            "VersionedCollapsingMergeTree requires _sign Int8 column"
        );
        assert!(
            sql.contains("_version") && sql.contains("UInt64"),
            "VersionedCollapsingMergeTree requires _version UInt64 column"
        );
    }
}

#[test]
fn all_tables_use_sentinel_not_null_for_open_periods() {
    let tables = [FLOW_TABLE_SQL, HIERARCHY_SQL, PRICES_SQL];
    for sql in &tables {
        assert!(
            sql.contains("9999-12-31"),
            "Open-ended periods must use sentinel '9999-12-31', not NULL — NULL breaks ClickHouse index predicates"
        );
        // valid_until should NOT have nullable type
        assert!(
            !sql.contains("Nullable(DateTime"),
            "valid_until must not be Nullable — use sentinel instead"
        );
    }
}

#[test]
fn all_tables_have_tenant_id_for_isolation() {
    let tables = [FLOW_TABLE_SQL, HIERARCHY_SQL, PRICES_SQL];
    for sql in &tables {
        assert!(
            sql.contains("tenant_id"),
            "All fact tables must have tenant_id for row-level isolation"
        );
    }
}

#[test]
fn row_policies_reference_current_setting() {
    assert!(
        ROW_POLICIES_SQL.contains("currentSetting('app.tenant_id'"),
        "ROW POLICY must use currentSetting('app.tenant_id', true) for tenant isolation"
    );
    assert!(
        ROW_POLICIES_SQL.contains("fact_economic_flow_flat"),
        "ROW POLICY must be on fact_economic_flow_flat"
    );
    assert!(
        ROW_POLICIES_SQL.contains("fact_hierarchy_closure_flat"),
        "ROW POLICY must be on fact_hierarchy_closure_flat"
    );
}

#[test]
fn flow_table_is_partitioned_by_tenant_and_month() {
    assert!(
        FLOW_TABLE_SQL.contains("PARTITION BY") && FLOW_TABLE_SQL.contains("tenant_id"),
        "fact_economic_flow_flat must partition by tenant_id for data isolation"
    );
    assert!(
        FLOW_TABLE_SQL.contains("toYYYYMM"),
        "fact_economic_flow_flat must partition by month for efficient pruning"
    );
}

#[test]
fn order_by_starts_with_tenant_id() {
    // Queries always filter by tenant_id first — it must be the leading ORDER BY key
    assert!(
        FLOW_TABLE_SQL.contains("ORDER BY (tenant_id,"),
        "ORDER BY must start with tenant_id so tenant-scoped queries use primary index"
    );
}

#[test]
fn hierarchy_closure_has_depth_column() {
    assert!(
        HIERARCHY_SQL.contains("depth"),
        "Hierarchy closure must have depth column for ancestor traversal queries"
    );
    assert!(
        HIERARCHY_SQL.contains("UInt8"),
        "depth should be UInt8 (max 255 levels, far more than any real hierarchy)"
    );
}
