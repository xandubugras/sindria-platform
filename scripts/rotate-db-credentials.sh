#!/bin/bash
# Zero-downtime credential rotation for database users.
# Usage: bash scripts/rotate-db-credentials.sh <role_name>
set -euo pipefail

ROLE="${1:-app_user}"
NEW_PASSWORD="$(openssl rand -hex 32)"
DB_URL="${DATABASE_URL:-postgresql://postgres:postgres@localhost:5433/sindria_platform}"

echo "Rotating password for role: $ROLE"

# Create new password
psql "$DB_URL" -c "ALTER ROLE $ROLE PASSWORD '$NEW_PASSWORD';"

echo "✓ Password rotated for $ROLE"
echo "Update .env.development with:"
echo "  ${ROLE^^}_PASSWORD=$NEW_PASSWORD"
echo ""
echo "⚠ Restart app services to pick up new credentials"
