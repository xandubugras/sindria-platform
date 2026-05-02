//! Compile-time verification that all 6 dbt financial invariant SQL files exist
//! and contain the required patterns.
//!
//! These tests use `include_str!` so they run without any database connection —
//! they simply verify the SQL files are present and structurally correct.
//!
//! To run:
//!   cargo nextest run -p db-tests --test dbt_tests

const INVARIANT_01: &str =
    include_str!("../../../dbt/tests/invariant_01_conservation.sql");
const INVARIANT_02: &str =
    include_str!("../../../dbt/tests/invariant_02_no_null_amounts.sql");
const INVARIANT_03: &str =
    include_str!("../../../dbt/tests/invariant_03_scd2_no_overlaps.sql");
const INVARIANT_04: &str =
    include_str!("../../../dbt/tests/invariant_04_scd2_no_gaps.sql");
const INVARIANT_05: &str =
    include_str!("../../../dbt/tests/invariant_05_no_float_amounts.sql");
const INVARIANT_06: &str =
    include_str!("../../../dbt/tests/invariant_06_tenant_isolation.sql");

// ---------------------------------------------------------------------------
// Test 1: All six invariant SQL files exist and are non-empty
// ---------------------------------------------------------------------------

#[test]
fn all_six_invariant_tests_exist() {
    assert!(!INVARIANT_01.is_empty(), "invariant_01_conservation.sql must not be empty");
    assert!(!INVARIANT_02.is_empty(), "invariant_02_no_null_amounts.sql must not be empty");
    assert!(!INVARIANT_03.is_empty(), "invariant_03_scd2_no_overlaps.sql must not be empty");
    assert!(!INVARIANT_04.is_empty(), "invariant_04_scd2_no_gaps.sql must not be empty");
    assert!(!INVARIANT_05.is_empty(), "invariant_05_no_float_amounts.sql must not be empty");
    assert!(!INVARIANT_06.is_empty(), "invariant_06_tenant_isolation.sql must not be empty");
}

// ---------------------------------------------------------------------------
// Test 2: Conservation test groups by event_id and currency_code
// ---------------------------------------------------------------------------

#[test]
fn conservation_test_groups_by_event_and_currency() {
    assert!(
        INVARIANT_01.contains("event_id"),
        "invariant_01 must group by event_id"
    );
    assert!(
        INVARIANT_01.contains("currency_code"),
        "invariant_01 must group by currency_code"
    );
}

// ---------------------------------------------------------------------------
// Test 3: All invariant tests reference the correct dbt model or source
// ---------------------------------------------------------------------------

#[test]
fn all_invariant_tests_reference_dbt_models() {
    // Financial invariants should reference stg_financial_events
    for (name, sql) in [
        ("01", INVARIANT_01),
        ("02", INVARIANT_02),
        ("05", INVARIANT_05),
        ("06", INVARIANT_06),
    ] {
        assert!(
            sql.contains("stg_financial_events"),
            "invariant_{name} must reference stg_financial_events"
        );
    }

    // Hierarchy invariants should reference org node models
    for (name, sql) in [("03", INVARIANT_03), ("04", INVARIANT_04)] {
        assert!(
            sql.contains("int_org_nodes_scd2") || sql.contains("stg_org_nodes"),
            "invariant_{name} must reference an org node model"
        );
    }
}

// ---------------------------------------------------------------------------
// Test 4: All invariant tests carry tags config
// ---------------------------------------------------------------------------

#[test]
fn all_invariant_tests_have_tags() {
    for (name, sql) in [
        ("01", INVARIANT_01),
        ("02", INVARIANT_02),
        ("03", INVARIANT_03),
        ("04", INVARIANT_04),
        ("05", INVARIANT_05),
        ("06", INVARIANT_06),
    ] {
        assert!(
            sql.contains("tags=") || sql.contains("'invariant'") || sql.contains("'financial'")
                || sql.contains("'hierarchy'") || sql.contains("'security'"),
            "invariant test {name} must have a tags config block"
        );
    }
}

// ---------------------------------------------------------------------------
// Test 5: Conservation test uses HAVING to surface violations
// ---------------------------------------------------------------------------

#[test]
fn conservation_test_uses_having_clause() {
    assert!(
        INVARIANT_01.contains("HAVING"),
        "invariant_01 must use HAVING to filter non-zero net amounts"
    );
    assert!(
        INVARIANT_01.contains("ABS("),
        "invariant_01 must use ABS() to catch both positive and negative imbalances"
    );
}

// ---------------------------------------------------------------------------
// Test 6: Tenant isolation test checks for NULL and empty string
// ---------------------------------------------------------------------------

#[test]
fn tenant_isolation_test_checks_null_and_empty() {
    assert!(
        INVARIANT_06.contains("IS NULL"),
        "invariant_06 must check for NULL tenant_id"
    );
    assert!(
        INVARIANT_06.contains("= ''") || INVARIANT_06.contains("= \"\""),
        "invariant_06 must check for empty-string tenant_id"
    );
}

// ---------------------------------------------------------------------------
// Test 7: SCD-2 overlap test joins the table to itself on business key
// ---------------------------------------------------------------------------

#[test]
fn scd2_overlap_test_self_joins_on_business_key() {
    assert!(
        INVARIANT_03.contains("ancestor_id"),
        "invariant_03 must join on ancestor_id"
    );
    assert!(
        INVARIANT_03.contains("descendant_id"),
        "invariant_03 must join on descendant_id"
    );
    assert!(
        INVARIANT_03.contains("node_surrogate_key"),
        "invariant_03 must exclude the same row via node_surrogate_key"
    );
}

// ---------------------------------------------------------------------------
// Test 8: No-float test guards against fractional amounts
// ---------------------------------------------------------------------------

#[test]
fn no_float_test_checks_integer_integrity() {
    assert!(
        INVARIANT_05.contains("amount_minor"),
        "invariant_05 must reference amount_minor"
    );
    assert!(
        INVARIANT_05.contains("toInt64") || INVARIANT_05.contains("isNaN"),
        "invariant_05 must use toInt64 cast or isNaN guard for ClickHouse integer check"
    );
}

// ---------------------------------------------------------------------------
// Test 9 (Step 31): Runtime filesystem check — exactly 6 invariant files
// ---------------------------------------------------------------------------

/// Verify at runtime that `dbt/tests/` contains exactly 6 `invariant_*.sql` files,
/// each non-empty and containing at least one SELECT statement.
///
/// This complements the compile-time `include_str!` checks above: it catches the
/// case where a file is added to the directory but not wired into `include_str!`.
#[test]
fn all_six_dbt_invariant_tests_are_syntactically_correct() {
    // Resolve relative to the workspace root (two levels up from this crate).
    let test_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../dbt/tests");

    assert!(
        test_dir.exists(),
        "dbt/tests directory must exist at {}",
        test_dir.display()
    );

    let mut invariant_files: Vec<_> = std::fs::read_dir(&test_dir)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", test_dir.display()))
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("invariant_")
        })
        .collect();

    // Sort for deterministic error messages
    invariant_files.sort_by_key(|entry| entry.file_name());

    assert_eq!(
        invariant_files.len(),
        6,
        "Must have exactly 6 invariant test files, found {}",
        invariant_files.len()
    );

    for entry in &invariant_files {
        let file_path = entry.path();
        let content = std::fs::read_to_string(&file_path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", file_path.display()));

        assert!(
            !content.trim().is_empty(),
            "{} must not be empty",
            file_path.display()
        );
        assert!(
            content.to_uppercase().contains("SELECT"),
            "{} must contain a SELECT statement",
            file_path.display()
        );
    }
}
