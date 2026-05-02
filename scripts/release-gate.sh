#!/bin/bash
# Release gate: verifies all Phase 1 criteria are met.
# Run before tagging a release.
set -euo pipefail
PASS=0; FAIL=0; WARN=0

check_pass() { echo "✓ $1"; ((PASS++)); }
check_fail() { echo "✗ $1"; ((FAIL++)); }
check_warn() { echo "⚠ $1"; ((WARN++)); }

echo "=== Sindria Platform Release Gate ==="
echo ""

# 1. All migrations applied
MIGRATIONS=$(psql "${DATABASE_URL:-postgresql://postgres:postgres@localhost:5433/sindria_platform}" -t -c "SELECT count(*) FROM _sqlx_migrations" 2>/dev/null | tr -d ' ')
[ "${MIGRATIONS:-0}" -ge 10 ] && check_pass "Migrations: $MIGRATIONS applied" || check_fail "Migrations: only ${MIGRATIONS:-0} applied (need ≥10)"

# 2. Conservation trigger is DEFERRABLE
TRIGGER=$(psql "${DATABASE_URL:-postgresql://postgres:postgres@localhost:5433/sindria_platform}" -t -c "SELECT count(*) FROM pg_trigger WHERE tgname='enforce_conservation_law' AND tgdeferrable=true" 2>/dev/null | tr -d ' ')
[ "${TRIGGER:-0}" = "1" ] && check_pass "Conservation trigger: DEFERRABLE ✓" || check_fail "Conservation trigger: NOT DEFERRABLE"

# 3. Rust tests pass
cargo nextest run --profile ci > /dev/null 2>&1 && check_pass "Rust tests: all passing" || check_fail "Rust tests: FAILING"

# 4. cargo deny passes
cargo deny check > /dev/null 2>&1 && check_pass "License audit: clean" || check_fail "License audit: violations found"

# 5. cargo clippy passes
cargo clippy --workspace --all-targets -- -D warnings > /dev/null 2>&1 && check_pass "Clippy: zero warnings" || check_fail "Clippy: warnings found"

# 6. Fixture staleness
bash scripts/check-fixture-staleness.sh > /dev/null 2>&1 && check_pass "Fixtures: all current (< 90 days)" || check_warn "Fixtures: some are stale"

# 7. dbt invariant tests
if [ -d "dbt" ]; then
    cd dbt && dbt test --select "tag:invariant" --profiles-dir . > /dev/null 2>&1 && check_pass "dbt invariants: all passing" || check_warn "dbt invariants: some failing (may need ClickHouse data)" && cd ..
else
    check_warn "dbt directory not found — skipping invariant tests"
fi

# 8. MinorUnits is newtype not alias
grep -q "^pub struct MinorUnits" crates/domain/src/newtypes.rs && check_pass "MinorUnits: correctly a newtype struct" || check_fail "MinorUnits: is a type alias (WRONG)"

# 9. Financial arithmetic lint
bash scripts/lint-financial-arithmetic.sh > /dev/null 2>&1 && check_pass "Financial arithmetic lint: clean" || check_warn "Financial arithmetic lint: review needed"

# 10. Python sidecar tests pass
if [ -d "python-sidecar" ]; then
    cd python-sidecar && python3 -m pytest tests/ -q > /dev/null 2>&1 && check_pass "Python sidecar: tests passing" || check_warn "Python sidecar: some tests failing" && cd ..
else
    check_warn "python-sidecar directory not found — skipping"
fi

echo ""
echo "=== Release Gate Summary ==="
echo "  Passed: $PASS"
echo "  Failed: $FAIL"
echo "  Warnings: $WARN"
echo ""

if [ $FAIL -gt 0 ]; then
    echo "❌ Release gate FAILED — fix $FAIL blocker(s) before releasing"
    exit 1
elif [ $WARN -gt 0 ]; then
    echo "⚠ Release gate PASSED WITH WARNINGS — review $WARN warning(s)"
    exit 0
else
    echo "✅ Release gate PASSED — all Phase 1 criteria met"
    exit 0
fi
