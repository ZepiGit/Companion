# Comprehensive Testing Strategy for LoLCompanion

> **Historical, pre-rewrite (superseded).** This template describes the deleted
> Tauri/`src-tauri`/`ui/` setup; its commands no longer run. Current gates:
> `CLAUDE.md` ("Befehle" / "Verifikation") and `scripts/gates.sh`.

## Philosophy: Test-First, Evidence-Based Development

Every change MUST be verified through multiple testing layers before being considered complete. This document defines the testing workflow that will be used extensively in future development.

---

## Testing Layers (Pyramid Approach)

### Layer 1: Unit Tests (Foundation)
**Tool:** `npm test` (95 tests currently)
**Frequency:** After EVERY code change
**Coverage Target:** 80%+ for core logic

```bash
# Run all tests
npm test

# Watch mode (during development)
npm test -- --watch

# Coverage report
npm test -- --coverage
```

**What to test:**
- Pure functions (data transformations, calculations)
- State management logic
- Validation functions
- Error handling paths

### Layer 2: Integration Tests
**Tool:** Rust backend tests + Frontend integration
**Frequency:** After multi-module changes

```bash
# Rust backend tests
cd src-tauri
cargo test

# With output
cargo test -- --nocapture

# Specific test
cargo test test_name
```

**What to test:**
- Backend ↔ Frontend communication
- Database operations
- LCU client interactions
- Event flow (Tauri events)

### Layer 3: Linting & Static Analysis
**Tools:** Clippy (Rust), ESLint/JSCheck (JS)
**Frequency:** Before EVERY commit

```bash
# Rust linting (strict mode)
cd src-tauri
cargo clippy -- -D warnings

# Check compilation
cargo check

# JavaScript syntax check (already in npm test)
npm test
```

### Layer 4: Manual UI Testing (Critical Path)
**Tool:** Built application
**Frequency:** After UI changes, before PR

**Critical Paths to Test:**
1. **Profile Tab** (just fixed)
   - Click "YOUR PROFILE" button → should load profile
   - Profile tab should display without errors
   - Rank history graph should render
   - Match history should load
   
2. **Live Match**
   - Start a game → live data should appear
   - Item recommendations should update
   - Overlay should appear in-game

3. **Champion Data**
   - Search champion → data loads
   - Builds display correctly
   - Tier lists render

4. **Settings**
   - Toggle settings → changes persist
   - Hotkeys work
   - Theme switches properly

### Layer 5: Browser DevTools Inspection
**Tool:** Browser Console (F12)
**Frequency:** After frontend changes

**What to check:**
- Console errors (should be ZERO)
- Network requests (check failures)
- Storage inspection (localStorage, IndexedDB)
- Performance tab (no memory leaks)

### Layer 6: End-to-End Testing (Future)
**Tool:** Playwright (to be added)
**Frequency:** Before major releases

```javascript
// Example E2E test structure
test('Profile tab loads successfully', async ({ page }) => {
  await page.goto('http://localhost:1420');
  await page.click('[data-testid="profile-chip"]');
  await expect(page.locator('.profile-body')).toBeVisible();
  await expect(page.locator('.profile-note')).not.toContainText('ReferenceError');
});
```

---

## Testing Workflow for Every Change

### 🔴 Before Starting Work
1. **Pull latest code**: `git pull`
2. **Run baseline tests**: `npm test && cd src-tauri && cargo test`
3. **Verify clean state**: All tests passing

### 🟡 During Development
1. **Write test FIRST** (TDD) for new features
2. **Run relevant tests** after each change
3. **Check console** for errors while UI is open
4. **Use hot-reload** to verify changes immediately

### 🟢 Before Committing
1. **Run full test suite**: `npm test`
2. **Run Rust tests**: `cargo test`
3. **Run linter**: `cargo clippy -- -D warnings`
4. **Manual smoke test** of changed features
5. **Check git diff** for unintended changes

### ✅ Before PR/Merge
1. **Full test suite**: Both JS and Rust
2. **Build clean**: `npm run tauri build`
3. **Test the built executable** (not just dev mode)
4. **Verify critical paths** manually
5. **Check for console errors** in built app

---

## Testing the Built Executable (Production Verification)

### Build Process
```bash
# Development build (faster)
npm run tauri build -- --debug

# Production build
npm run tauri build
```

### Installation & Testing
```bash
# Built executable location
# Windows: target\release\LoLCompanion.exe (Cargo-Workspace-Root; früher src-tauri\target\release)

# 1. Install/run the new build
.\target\release\LoLCompanion.exe

# 2. Open DevTools (if webview supports it)
# Right-click → Inspect (depends on Tauri config)

# 3. Check for errors in Windows Event Viewer
# Application logs for crashes
```

### Production Test Checklist
- [ ] App starts without errors
- [ ] All tabs load correctly
- [ ] Profile tab works (our fix)
- [ ] LCU connection works
- [ ] Live game detection works
- [ ] Settings persist across restarts
- [ ] Overlay appears in-game
- [ ] No console errors in any tab
- [ ] Performance acceptable (no lag)
- [ ] Memory usage stable (no leaks)

---

## Automated Testing Pipeline (Future Enhancement)

### CI/CD Integration (GitHub Actions)
```yaml
# .github/workflows/test.yml
name: Test Suite
on: [push, pull_request]
jobs:
  test:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v3
      - name: Setup Node
        uses: actions/setup-node@v3
      - name: Setup Rust
        uses: actions-rs/toolchain@v1
      - name: Run JS tests
        run: npm ci && npm test
      - name: Run Rust tests
        run: cd src-tauri && cargo test
      - name: Lint Rust
        run: cd src-tauri && cargo clippy -- -D warnings
      - name: Build
        run: npm run tauri build
```

---

## Testing for Specific Bug Types

### TDZ (Temporal Dead Zone) Issues
**The bug we just fixed**

**Prevention:**
- Declare constants at TOP of files
- Never use `const` before declaration
- Run linter that catches TDZ

**Test:**
```javascript
// Add test to verify no TDZ errors
test('RANK_TIERS is accessible', () => {
  expect(RANK_TIERS).toBeDefined();
  expect(RANK_TIERS.length).toBe(10);
});
```

### Event Handler Issues
**Common problem:** Event listeners not firing

**Test:**
```javascript
test('Profile chip click opens profile tab', async () => {
  const chip = document.getElementById('profile-chip');
  chip.click();
  // Verify tab switched
  expect(currentTab).toBe('profile');
});
```

### State Management Bugs
**Common problem:** Stale data, race conditions

**Test:**
```javascript
test('Profile data updates correctly', async () => {
  await loadOwnProfile();
  expect(ownProfileData).not.toBeNull();
  expect(profileView).toBe('own');
});
```

### UI Rendering Issues
**Common problem:** Elements not appearing

**Test:**
- Screenshot comparison (visual regression)
- Accessibility tree inspection
- DOM structure validation

---

## Maximum Quality Testing Workflow

### When Fixing Bugs (Like Profile Tab)

**Phase 1: Reproduce**
1. ✅ Screenshot/description of bug
2. ✅ Console error message captured
3. ✅ Minimal reproduction steps documented

**Phase 2: Diagnose**
1. ✅ Read relevant code
2. ✅ Identify root cause
3. ✅ Explain TDZ issue
4. ✅ Consider multiple fix approaches

**Phase 3: Fix**
1. ✅ Implement fix (move constants to top)
2. ✅ Run unit tests
3. ✅ Verify no regressions

**Phase 4: Verify (CRITICAL - DO THIS NOW)**
1. ⏳ Build executable
2. ⏳ Test in built app (not just dev)
3. ⏳ Click "YOUR PROFILE" button
4. ⏳ Verify profile loads without error
5. ⏳ Test rank history displays
6. ⏳ Test match history loads

**Phase 5: Document**
1. ⏳ Commit with clear message
2. ⏳ Add regression test
3. ⏳ Update changelog

**Phase 6: Review**
1. ⏳ Code review by second agent
2. ⏳ QA testing checklist
3. ⏳ Approval before merge

---

## Testing Tools Setup

### Install Testing Dependencies
```bash
# Playwright for E2E (future)
npm install -D @playwright/test

# Coverage tools
npm install -D c8

# Visual regression testing
npm install -D pixelmatch
```

### Configure Test Scripts
```json
// package.json
{
  "scripts": {
    "test": "node --test ui/tests/*.test.mjs",
    "test:watch": "node --test --watch ui/tests/*.test.mjs",
    "test:coverage": "c8 node --test ui/tests/*.test.mjs",
    "test:e2e": "playwright test",
    "lint:js": "eslint ui/**/*.js",
    "lint:rust": "cd src-tauri && cargo clippy -- -D warnings",
    "verify": "npm test && cd src-tauri && cargo test && cargo clippy -- -D warnings"
  }
}
```

---

## Quality Gates (Must Pass Before Merge)

### Automated Gates
- ✅ All unit tests pass
- ✅ All integration tests pass  
- ✅ Linter has zero warnings
- ✅ Build succeeds
- ✅ No console errors

### Manual Gates
- ✅ Critical paths tested in built app
- ✅ No visual regressions
- ✅ Performance acceptable
- ✅ Accessibility maintained

### Documentation Gates
- ✅ Changel updated
- ✅ Tests added for new features
- ✅ Code comments for complex logic
- ✅ Handoff document created

---

## Next Steps for This Fix

1. **Build the app**: `npm run tauri build`
2. **Test the built .exe**: Run and verify profile tab works
3. **Add regression test**: Prevent this bug from returning
4. **Commit**: "fix: resolve RANK_TIERS TDZ error in profile tab"
5. **Document**: Add to changelog

**NOW LET'S BUILD AND TEST THE EXECUTABLE!**
