---
name: bug-fix-tdd
description: Use when the user reports a bug, UI issue, or broken behavior. Reproduces with agent-browser, writes a failing test (E2E, unit, or integration), fixes the code, verifies the fix, and commits. TDD style — test fails first, then passes after fix.
---

# Bug Fix TDD — Reproduce, Test, Fix, Verify

When the user reports a bug, follow this exact cycle:

## 1. Reproduce with agent-browser

```bash
source scripts/agent-browser-env.sh
agent-browser open http://localhost:3000/{page} --session bug-fix
agent-browser wait --load networkidle --session bug-fix
# Dismiss Julius chat if it opens
agent-browser eval "document.querySelector('[aria-label=Minimizar]')?.click()" --session bug-fix
# Follow the steps to trigger the bug
agent-browser screenshot /tmp/bug-fix/before.png --session bug-fix
```

If the bug is viewport-specific (tablet, mobile), set the viewport:
```bash
agent-browser set viewport 768 1024 --session bug-fix  # tablet
agent-browser set viewport 375 812 --session bug-fix   # mobile
```

Account: `pimentagabriel@sindria.test` / `qa-gabriel-123` (app3) or `testee2e@gmail.com` / `testee2e` (dev)

## 2. Write a FAILING test first

Choose the right test type:

**E2E test** (UI/interaction bugs) → `src/app/{feature}/tests/qa-{bugname}.spec.ts`
```typescript
import { test, expect } from "@playwright/test";
test("bug description", async ({ page }) => {
  await page.goto("/{route}");
  await page.waitForLoadState("networkidle");
  // Assert the CORRECT behavior (this will FAIL before the fix)
  await expect(page.locator("[data-testid='element']")).toBeVisible();
});
```

**Unit test** (logic/data bugs) → co-located `*.test.ts` next to the file
```typescript
test("bug description", () => {
  const result = functionUnderTest(input);
  expect(result).toBe(expectedCorrectOutput); // FAILS before fix
});
```

**Integration test** (store/action bugs) → co-located `*.test.ts`
```typescript
test("bug description", async () => {
  installDrizzleMock();
  mockDbResult([...]);
  const result = await serverAction(session);
  expect(result.success).toBe(true); // FAILS before fix
});
```

Run the test to confirm it FAILS:
```bash
# E2E:
npx playwright test src/app/{feature}/tests/qa-{bugname}.spec.ts --project=standard
# Unit:
bun test src/app/{feature}/{file}.test.ts
```

## 3. Find and fix the root cause

- Read the relevant components/stores/actions
- Identify the exact line(s) causing the bug
- Make the minimal fix
- Don't refactor unrelated code

## 4. Verify the fix

```bash
# Run the test again — should PASS now
npx playwright test src/app/{feature}/tests/qa-{bugname}.spec.ts --project=standard
# or
bun test src/app/{feature}/{file}.test.ts

# Verify with agent-browser visually
agent-browser open http://localhost:3000/{page} --session bug-fix
agent-browser screenshot /tmp/bug-fix/after.png --session bug-fix

# Gate1 must pass
bun run test:gate1
```

## 5. Update the flow registry

If this bug scenario wasn't in `qa/registry.yaml`, add it as an edge case:
```yaml
    edge_cases:
      - name: Bug description
        added: YYYY-MM-DD
        description: What was broken and how it manifested
```

## 6. Commit

```
fix({feature}): {what was broken}

{Root cause explanation}
{What was fixed}

Includes failing E2E/unit test that verifies the fix.

Co-Authored-By: Claude Opus 4.6 (1M context) <noreply@anthropic.com>
```

## Rules
- ALWAYS reproduce before fixing — don't guess
- ALWAYS write the test before the fix — TDD
- ALWAYS verify with agent-browser after — visual confirmation
- ALWAYS run gate1 before committing
- Choose the right test type: E2E for UI bugs, unit for logic bugs, integration for data flow bugs
- If the dev server isn't running, start it: `mise run dev:nosync` (don't use app3 unless instructed)
