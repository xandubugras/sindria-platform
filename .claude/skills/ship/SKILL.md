---
name: ship
description: Run full CI-matching gates locally (tsc, tests, lint, Docker build), commit, push, and monitor GitHub Actions until deploy succeeds. Fix failures by fixing code, never by removing features.
---

# Ship

## Gate 1: `bun run test:gate1:full` (~35s)
Must pass. Fix code if it fails. Uses `--full` to include the slow SEO and visual tests that are skipped in the fast dev loop.

## Gate 2: Docker build (MANDATORY, ~30s)
```bash
set -a && source <(grep -v '^#' .env | grep -v '^$' | grep -v '{' | sed "s/=\(.*\)/='\1'/") && set +a
docker build --build-arg DATABASE_URL="" --build-arg BETTER_AUTH_SECRET="${BETTER_AUTH_SECRET:-dummy}" --build-arg BETTER_AUTH_URL="${BETTER_AUTH_URL:-http://localhost:3000}" --build-arg GOOGLE_CLIENT_ID="${GOOGLE_CLIENT_ID:-}" --build-arg GOOGLE_CLIENT_SECRET="${GOOGLE_CLIENT_SECRET:-}" --build-arg APP_ENV="dev" --build-arg NEXT_PUBLIC_APP_URL="${NEXT_PUBLIC_APP_URL:-http://localhost:3000}" --build-arg NODE_ENV="production" --build-arg RESEND_API_KEY="${RESEND_API_KEY:-}" --build-arg BACKEND_APP_URL="" --build-arg NEXT_PUBLIC_APP_VARIANT="default" --build-arg NEXT_PUBLIC_DEPLOY_TARGET="dev" --build-arg NEXT_PUBLIC_PAYMENT_MODE="live" --build-arg MOBILE_PUBLIC_APP_URL="" --build-arg NEXT_SERVER_ACTIONS_ENCRYPTION_KEY="" --build-arg NEXT_PUBLIC_MALGA_PUBLIC_KEY="" --build-arg NEXT_PUBLIC_MALGA_CLIENT_ID="" --build-arg NEXT_PUBLIC_MALGA_MERCHANT_ID="" --build-arg MALGA_WEBHOOK_SECRET="" --build-arg NEXT_PUBLIC_APPINSIGHTS_CONNECTION_STRING="" --progress=plain --tag sindria-local-test . 2>&1 | tail -50
```
Never use bare `bun run build` — it doesn't match CI and gives false failures.

## Commit + Push
Stage specific files (never `git add -A`), commit with conventional message + co-author tag, push.

## Monitor CI until deploy succeeds
```bash
RUN_ID=$(gh run list --limit 1 --json databaseId --jq '.[0].databaseId')
gh run watch $RUN_ID
```
If CI fails: `gh run view $RUN_ID --log-failed`, fix the code, re-run gates, push, monitor again. Loop until green. Never stop at "CI is running."
