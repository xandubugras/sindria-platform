#!/bin/bash
# Rotate API keys without downtime.
# Uses the key-set pattern: add new key, deploy, remove old key.
set -euo pipefail

echo "API key rotation procedure:"
echo ""
echo "1. Generate new key:"
echo "   NEW_KEY=\$(openssl rand -hex 32)"
echo ""
echo "2. Add to Container App secrets (Azure):"
echo "   az containerapp secret set --name <app> --secrets service-api-key-v2=\$NEW_KEY"
echo ""
echo "3. Update env vars to include both keys:"
echo "   SERVICE_API_KEYS=\$OLD_KEY,\$NEW_KEY"
echo ""
echo "4. Deploy and verify new key works"
echo ""
echo "5. Remove old key from env vars, redeploy"
echo ""
echo "For local dev, simply update .env.development"
