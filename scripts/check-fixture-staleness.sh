#!/bin/bash
# Fails if any fixture JSON is older than 90 days
set -euo pipefail
MAX_AGE_DAYS=90
FAIL=0

find fixtures/ -name "*.json" 2>/dev/null | while read -r file; do
    captured_at=$(python3 -c "
import json, sys
with open('$file') as f:
    data = json.load(f)
meta = data.get('_meta', {})
print(meta.get('captured_at', ''))
" 2>/dev/null || echo "")

    if [ -z "$captured_at" ]; then
        echo "✗ $file: missing _meta.captured_at"
        FAIL=1
        continue
    fi

    age_days=$(python3 -c "
from datetime import datetime, timezone
import sys
captured = datetime.fromisoformat('$captured_at'.replace('Z', '+00:00'))
now = datetime.now(timezone.utc)
print((now - captured).days)
")

    if [ "$age_days" -gt "$MAX_AGE_DAYS" ]; then
        echo "✗ $file: $age_days days old (max $MAX_AGE_DAYS)"
        FAIL=1
    else
        echo "✓ $file: $age_days days old"
    fi
done

[ $FAIL -eq 0 ] || exit 1
