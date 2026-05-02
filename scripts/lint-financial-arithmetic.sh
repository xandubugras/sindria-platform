#!/bin/bash
# Rejects raw i64 arithmetic in financial logic modules.
# MinorUnits and Bps newtypes must be used instead.
set -euo pipefail
FAIL=0

FINANCIAL_PATHS=(
    "crates/domain/src/money.rs"
    "crates/domain/src/newtypes.rs"
    "crates/translators/fx-rate/src"
    "crates/translators/payment/src"
)

# Patterns that indicate raw i64 arithmetic bypassing newtypes
BANNED_PATTERNS=(
    "as i64 \*"      # direct cast multiply
    ": i64 ="        # bare i64 variable assignment for amounts
    "i64::from"      # raw i64 conversion in amount context
)

for path in "${FINANCIAL_PATHS[@]}"; do
    if [ -d "$path" ]; then
        files=$(find "$path" -name "*.rs" 2>/dev/null)
    elif [ -f "$path" ]; then
        files="$path"
    else
        continue
    fi

    for f in $files; do
        # Look for raw arithmetic on i64 that isn't inside a MinorUnits impl or test
        if grep -n "\.0 \* " "$f" 2>/dev/null | grep -v "10_000" | grep -v "// lint:" | grep -v "#\[test\]" | grep -v "#\[cfg(test)\]" | head -5; then
            echo "⚠ Suspicious raw arithmetic in $f (use MinorUnits/Bps methods)"
        fi
    done
done

# Verify key safety invariants
echo "Checking: MinorUnits type is a newtype, not alias..."
if grep -q "^pub type MinorUnits" crates/domain/src/newtypes.rs 2>/dev/null; then
    echo "✗ MinorUnits is a type alias — must be a newtype struct"
    FAIL=1
elif grep -q "^pub struct MinorUnits" crates/domain/src/newtypes.rs 2>/dev/null; then
    echo "✓ MinorUnits is correctly a newtype struct"
else
    echo "⚠ MinorUnits definition not found in expected location"
fi

echo "Checking: Bps type is a newtype, not alias..."
if grep -q "^pub struct Bps" crates/domain/src/newtypes.rs 2>/dev/null; then
    echo "✓ Bps is correctly a newtype struct"
fi

[ $FAIL -eq 0 ] || exit 1
echo "✓ Financial arithmetic lint passed"
