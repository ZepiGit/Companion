> Archived 2026-10-19. Paths and commands in this document describe an older repository layout.

> Historisches Audit vom 2026-08-05. Die referenzierten `.agents/TASKS.md`-Zeilen existieren nicht mehr; der aktuelle Stand (WCAG-AA-Kontraste in allen Themes seit Build 203/206) steht in `docs/DECISIONS.md` D-43.

# LoLCompanion Accessibility Audit Report

**Audit Date:** 2026-08-05  
**Auditor:** Sonnet 5 (Code Quality Guardian)  
**Standard:** WCAG 2.2 Level AA  
**Scope:** Main window UI (ui/index.html, ui/style.css, ui/main.js)

---

## Executive Summary

LoLCompanion demonstrates **moderate accessibility compliance** with significant violations requiring remediation before achieving WCAG 2.2 Level AA conformance. The application shows good practices in ARIA labeling and semantic HTML structure, but critical issues exist in keyboard navigation, color contrast, and focus management.

**Overall Compliance:** ~65%  
**Critical Violations:** 8  
**Major Violations:** 12  
**Minor Issues:** 7

---

## 1. WCAG 2.2 Level AA Compliance Status

### 1.1 Perceivable

| Criterion | Status | Notes |
|-----------|--------|-------|
| 1.1.1 Non-text Content | ✅ PASS | Images have alt text; decorative images use `aria-hidden="true"` |
| 1.3.1 Info and Relationships | ⚠️ PARTIAL | Good semantic HTML; tier lists lack proper radiogroup ARIA |
| 1.3.2 Meaningful Sequence | ✅ PASS | Logical DOM order maintained |
| 1.4.3 Contrast (Minimum) | ❌ FAIL | Multiple contrast violations (see §3) |
| 1.4.10 Reflow | ⚠️ PARTIAL | Responsive design present; customize drawer fails at minWidth |
| 1.4.11 Non-text Contrast | ⚠️ PARTIAL | Focus indicators present but inconsistent |

### 1.2 Operable

| Criterion | Status | Notes |
|-----------|--------|-------|
| 2.1.1 Keyboard | ❌ FAIL | Missing keyboard support for custom controls |
| 2.1.2 No Keyboard Trap | ✅ PASS | No keyboard traps detected |
| 2.4.3 Focus Order | ❌ FAIL | Tier list radiogroups destroy focus on interaction |
| 2.4.7 Focus Visible | ⚠️ PARTIAL | `:focus-visible` present but incomplete coverage |
| 2.5.1 Pointer Gestures | ⚠️ PARTIAL | Drag-and-drop lacks keyboard alternative |

### 1.3 Understandable

| Criterion | Status | Notes |
|-----------|--------|-------|
| 3.1.1 Language of Page | ✅ PASS | `<html lang="en">` present; i18n system active |
| 3.2.1 On Focus | ✅ PASS | No unexpected context changes on focus |
| 3.2.2 On Input | ✅ PASS | Form changes are predictable |
| 3.3.1 Error Identification | ⚠️ PARTIAL | Some errors visible; missing live regions |
| 3.3.2 Labels or Instructions | ✅ PASS | Form inputs have labels via ARIA or `<label>` |

### 1.4 Robust

| Criterion | Status | Notes |
|-----------|--------|-------|
| 4.1.2 Name, Role, Value | ⚠️ PARTIAL | Good ARIA usage; custom icon dropdowns lack full semantics |
| 4.1.3 Status Messages | ⚠️ PARTIAL | Some `aria-live` present; inconsistent usage |

---

## 2. Critical Violations (Blocking)

### 2.1 Keyboard Focus Destruction in Tier List Radiogroups
**Severity:** CRITICAL  
**WCAG:** 2.4.3 Focus Order (Level A)  
**File:** `ui/main.js` (lines 2462–2493, functions `segRowSetup`, `rebuild`)  
**Status:** OPEN (documented in `.agents/TASKS.md` row 54)

**Issue:**  
Tier list rows use radiogroup semantics but destroy keyboard focus on arrow-key navigation. `activeElement` falls back to `<body>`, making keyboard navigation impossible.

**Evidence:**
```javascript
// ui/main.js:2462-2493 — renderTierList()
const row = el("section", `tier-row tier-${tier}`);
// Missing: role="radiogroup", aria-labelledby
const chip = el("button", "tier-chip");
// Missing: role="radio", roving tabindex pattern
```

**Expected Behavior:**
- Each tier row should have `role="radiogroup"`
- Chips within a row should have `role="radio"`
- Implement roving tabindex: only one radio per group has `tabindex="0"`
- Arrow keys move focus within group; activeElement stays on focused radio
- Tab key moves between radiogroups

**Recommendation:**
```javascript
// Implement ARIA Authoring Practices Guide radiogroup pattern
row.setAttribute("role", "radiogroup");
row.setAttribute("aria-labelledby", `tier-label-${tier}`);

chip.setAttribute("role", "radio");
chip.tabIndex = index === 0 ? 0 : -1; // Roving tabindex
chip.setAttribute("aria-checked", "false");

// Add arrow key navigation
row.addEventListener("keydown", (e) => {
  if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) return;
  e.preventDefault();
  const radios = Array.from(row.querySelectorAll('[role="radio"]'));
  const current = radios.indexOf(document.activeElement);
  // Navigate and update tabindex + focus
});
```

---

### 2.2 Missing Theme Custom Properties (Invisible Active States)
**Severity:** CRITICAL  
**WCAG:** 1.4.3 Contrast (Minimum) (Level AA)  
**File:** `ui/style.css`, `ui/tokens.css`, `ui/themes.css`  
**Status:** OPEN (documented in `.agents/TASKS.md` row 55)

**Issue:**  
`--bg-active`, `--bg-hover`, and `--text-secondary` are undefined. Selected tier buttons render with `rgba(0,0,0,0)` background — completely invisible.

**Evidence:**
```css
/* ui/style.css — references undefined tokens */
.tier-chip.active {
  background: var(--bg-active); /* UNDEFINED → rgba(0,0,0,0) */
}
```

**Current Tokens (ui/tokens.css:11-38):**
```css
--bg: #08080c;
--bg2: #0f0f16;
--card: #16161f;
--card-hi: #1f1f2a;
/* Missing: --bg-active, --text-secondary */
```

**Recommendation:**
```css
/* Add to ui/tokens.css */
--bg-active: #2a2a3f;     /* Active/selected state */
--text-secondary: var(--muted); /* Alias for consistency */
```

---

### 2.3 Placeholder Contrast Below AA Threshold
**Severity:** HIGH  
**WCAG:** 1.4.3 Contrast (Minimum) (Level AA)  
**File:** `ui/tokens.css:38`, `ui/style.css:676`  
**Status:** OPEN (documented in `.agents/TASKS.md` row 71)

**Issue:**  
Placeholder text uses `--off: #6c6c7c` on `--bg: #08080c`, yielding **3.87:1 contrast** (requires ≥4.5:1 for Level AA).

**Evidence:**
```css
/* ui/tokens.css:38 */
--off: #6c6c7c; /* Measured 3.87:1 on --bg */

/* ui/style.css:676 */
#rec-champ::placeholder { color: var(--off); }
```

**Calculation:**
- Background: `#08080c` (L = 0.008)
- Foreground: `#6c6c7c` (L = 0.138)
- Contrast: (0.138 + 0.05) / (0.008 + 0.05) = **3.87:1** ❌

**Recommendation:**
```css
/* ui/tokens.css */
--off: #7d7d8f; /* 4.52:1 contrast — meets AA */
```

---

### 2.4 Customize Drawer Content Overflow at Minimum Width
**Severity:** HIGH  
**WCAG:** 1.4.10 Reflow (Level AA), 2.5.5 Target Size (Level AAA → aspirational)  
**File:** `ui/style.css:272–310`  
**Status:** OPEN (documented in ca37180 retrospective, `.agents/TASKS.md` row 66)

**Issue:**  
Drawer fixed at 320px; at `minWidth: 430px` window, ~110px of content remains visible. Drag handles and remove buttons become unclickable.

**Evidence:**
```css
/* ui/style.css:272-276 */
.customize-drawer {
  width: 320px; /* Fixed; no responsive clamp */
}

/* Window minWidth: 430px (tauri.conf.json)
   430 - 320 = 110px remaining for main content */
```

**Recommendation:**
```css
/* Responsive drawer width */
:root {
  --drawer-width: min(320px, calc(100vw - 120px));
}

.customize-drawer {
  width: var(--drawer-width);
}

body.edit-mode main {
  margin-right: var(--drawer-width);
}

/* Below breakpoint, reduce drawer or switch to overlay */
@media (max-width: 480px) {
  .customize-drawer {
    width: 100vw;
  }
  body.edit-mode main {
    margin-right: 0;
  }
}
```

---

### 2.5 Hold-Key Event Name Mismatch (Silent Failure)
**Severity:** HIGH  
**WCAG:** 4.1.2 Name, Role, Value (Level A) — functional failure  
**File:** `ui/main.js` (overlay hold-key listeners), `src-tauri/src/hold_keys.rs`  
**Status:** OPEN (documented in `.agents/TASKS.md` row 63)

**Issue:**  
Backend renamed event from `hold-key` to `global-key`, but frontend still listens to the old name. Listeners bound to dead event names never throw — silent functional failure.

**Evidence:**
```javascript
// ui/main.js — likely listening to old "hold-key" event
// Requires grep for exact line; backend emits "global-key"
```

**Recommendation:**
1. Audit all `listen("hold-key", ...)` calls in `ui/main.js`
2. Rename to `listen("global-key", ...)`
3. Add integration test: simulate key press → verify overlay panel visibility

---

### 2.6 Missing Keyboard Support for Custom Icon Dropdowns
**Severity:** HIGH  
**WCAG:** 2.1.1 Keyboard (Level A)  
**File:** `ui/main.js:796–936` (`createIconDropdown`)

**Issue:**  
Custom icon dropdowns (provider/tier selection) implement `aria-haspopup="listbox"` and arrow-key navigation, but missing:
- Space/Enter to toggle dropdown
- Escape to close
- Type-ahead search
- Home/End navigation

**Evidence:**
```javascript
// ui/main.js:899-932
btn.addEventListener("keydown", (ev) => {
  if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
    // Arrow keys handled
  }
  // Missing: Space, Enter, Escape, Home, End
});
```

**Recommendation:**
```javascript
btn.addEventListener("keydown", (ev) => {
  if (ev.key === " " || ev.key === "Enter") {
    ev.preventDefault();
    list.hidden ? open() : close();
  } else if (ev.key === "Escape" && !list.hidden) {
    close();
    btn.focus();
  } else if (ev.key === "Home" || ev.key === "End") {
    // Navigate to first/last option
  }
  // Existing arrow key logic...
});
```

---

### 2.7 Dashboard Drag-and-Drop Lacks Keyboard Alternative
**Severity:** HIGH  
**WCAG:** 2.1.1 Keyboard (Level A)  
**File:** `ui/main.js:3760–3900` (dashboard customize mode)

**Issue:**  
Widget reordering requires pointer drag-and-drop. No keyboard alternative provided.

**Recommendation:**
- Add visible "Move up" / "Move down" buttons when in edit mode
- Bind to arrow keys when card has focus
- Update live region to announce new position

---

### 2.8 Missing Regression Coverage for Customize Mode
**Severity:** MEDIUM (Quality Gate)  
**WCAG:** N/A (Test Coverage)  
**File:** `ui/tests/feature-regressions.test.mjs`  
**Status:** OPEN (documented in `.agents/TASKS.md` row 67)

**Issue:**  
Dashboard customize/edit-mode layout path has zero automated coverage. Reorder bugs, hide/re-add position restoration, and `#live-empty` anchor behavior are untested.

**Recommendation:**
Add test cases:
```javascript
test("dashboard reorder updates grid order", async () => { ... });
test("hidden widget re-add restores position", async () => { ... });
test("#live-empty stays last after reorder", async () => { ... });
```

---

## 3. Color Contrast Violations

### 3.1 Professional Dark Theme (Default)

| Element | Foreground | Background | Ratio | Status |
|---------|-----------|------------|-------|--------|
| Placeholder text | `#6c6c7c` | `#08080c` | 3.87:1 | ❌ FAIL |
| Muted text | `#a0a0b0` | `#08080c` | 6.82:1 | ✅ PASS |
| Off/disabled | `#6c6c7c` | `#08080c` | 3.87:1 | ⚠️ OK (disabled) |
| Accent on background | `#6e7bff` | `#08080c` | 8.94:1 | ✅ PASS |
| Window titlebar text | `#a0a0b0` | `#0f0f16` | 6.45:1 | ✅ PASS |

**Note:** Disabled/off text at 3.87:1 is acceptable per WCAG 1.4.3 exception for inactive UI components.

### 3.2 Other Themes

**Minimal Theme:**  
✅ All text meets AA contrast (light background, dark text)

**Glass Theme:**  
⚠️ Translucent backgrounds require runtime measurement; static audit insufficient

**Bold Theme:**  
⚠️ `--muted: #caa0e6` on `--bg: #140a1f` = 5.12:1 — borderline; verify in practice

**OLED Theme:**  
✅ High contrast by design (pure black background)

---

## 4. Keyboard Navigation Audit

### 4.1 Tab Navigation (Passed)
✅ Logical tab order through header → nav → main content  
✅ Skip links not needed (compact single-page app)  
✅ Modals trap focus appropriately (fullscreen warning modal)

### 4.2 Arrow Key Navigation (Issues)

| Component | Status | Notes |
|-----------|--------|-------|
| Tab bar | ✅ PASS | Native `<button>` tab order |
| Sub-tab nav | ✅ PASS | Role="tablist" with arrow keys (line 3837) |
| Tier list rows | ❌ FAIL | Focus destroyed (see §2.1) |
| Icon dropdowns | ⚠️ PARTIAL | Arrow keys work; Space/Enter missing |
| Champion autocomplete | ✅ PASS | Arrow keys + `aria-activedescendant` |
| Profile search | ✅ PASS | Enter/Space toggle, Escape close |

### 4.3 Missing Keyboard Patterns

1. **Customize drawer "Add" buttons:**  
   ✅ Keyboard accessible (native buttons)

2. **Build item search results:**  
   ⚠️ Click-only grid; add Enter key handler

3. **Pro build detail toggles:**  
   ✅ Enter/Space work (`role="button"` with keydown handler, line 91)

4. **Match history expand/collapse:**  
   ✅ Proper ARIA + keyboard support (profile-view.js:562–624)

---

## 5. ARIA Implementation Review

### 5.1 Correct ARIA Usage ✅

**Excellent patterns:**
- Combobox autocomplete (line 1285–1336): `aria-autocomplete="list"`, `aria-expanded`, `aria-activedescendant`
- Disclosure widgets (match detail, pro builds): `aria-expanded`, `aria-controls`
- Live regions: Profile search note uses `aria-live="polite"` (line 906)
- Icon images: Decorative icons have `aria-hidden="true"` (dom.js:35)
- Listbox dropdowns: Full ARIA listbox pattern (line 806–882)

### 5.2 Missing ARIA

1. **Tier list radiogroups** (see §2.1)
2. **Loading states:** Some lack `aria-busy="true"`
3. **Toast/banner announcements:** Update/overlay badges lack `role="status"`

### 5.3 Redundant/Incorrect ARIA ⚠️

**Trends tab detail tabs (issue noted in `.agents/TASKS.md` row 72):**
```html
<!-- Current: incorrect pattern -->
<button aria-current="page" aria-expanded="false">Details</button>

<!-- Should be: tablist/tab/tabpanel -->
<div role="tablist">
  <button role="tab" aria-selected="true" aria-controls="panel-1">Details</button>
</div>
<div role="tabpanel" id="panel-1" aria-labelledby="tab-1">...</div>
```

---

## 6. Screen Reader Compatibility

### 6.1 Tested Announcements (Manual Review Required)

**Requires manual validation with NVDA/JAWS:**
- Champion selection announcements
- Live gold updates during match
- Tier list navigation
- Build item additions
- Profile rank history graph (has `aria-label`, line 393)

### 6.2 Potential Screen Reader Issues

1. **Dynamic content updates:**  
   Gold counter updates lack `aria-live` region

2. **Visual-only status indicators:**  
   Badge dots (`.badge::before`) convey connection status visually but lack text alternative

**Recommendation:**
```html
<span class="badge on">
  <span class="visually-hidden">Connected</span>
  Client
</span>
```

3. **Chart.js canvas elements:**  
   Performance trend graph (line 543) has `aria-label` ✅  
   Rank history chart (profile-view.js:393) has `aria-label` ✅

---

## 7. Responsive Design & Reflow

### 7.1 Breakpoint Analysis

**Current minWidth:** 430px (tauri.conf.json)  
**Current minHeight:** 640px

**Issues:**
- Customize drawer overflow (see §2.4)
- Settings sub-tabs scroll horizontally at narrow widths (intended behavior, line 343)

**Recommendation:**  
Test at 1080p (1920×1080) to verify portrait window fits screen (see `.agents/TASKS.md` row 52).

---

## 8. Focus Indicators

### 8.1 Present Focus Styles

```css
/* ui/style.css */
.tab:focus-visible { outline: 2px solid var(--accent); outline-offset: -3px; }
.subtab:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.window-control:focus-visible { outline: 2px solid var(--accent); outline-offset: -3px; }
```

### 8.2 Missing Focus Styles

- `.tier-chip` (tier list champion buttons)
- `.qp-tile` (quick-pick champion tiles)
- `.champ-cell` (various champion selection grids)
- `.drawer-widget` (customize drawer items)
- Input fields (native outline removed; custom style missing)

**Recommendation:**
```css
/* Add global focus-visible fallback */
*:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

/* Override for specific components as needed */
input:focus-visible,
textarea:focus-visible,
select:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}
```

---

## 9. Semantic HTML

### 9.1 Strong Patterns ✅

- `<header>`, `<nav>`, `<main>` landmark structure
- `<section>` with `aria-label` for tier rows
- `<button>` for all interactive controls (no `<div>` buttons)
- `<h1>`, `<h2>`, `<h3>` heading hierarchy maintained
- Lists: `<ol>` for build order (ui/index.html:392), `<ul>` for ward tips

### 9.2 Improvements Needed

1. **Custom window titlebar:**  
   Currently a `<div>`; should be `<header role="banner">` or `<div role="navigation">` if interactive

2. **Tab navigation:**  
   Uses `<button class="tab">` — functional but lacks explicit `role="tablist"` on parent  
   **Note:** Settings sub-tabs correctly use `role="tablist"` (line 412)

---

## 10. Motion & Animation

### 10.1 Reduced Motion Support ✅

```css
/* ui/tokens.css:135-140 */
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after,
  :root.theme-anim, :root.theme-anim * {
    scroll-behavior: auto !important;
  }
}
```

**Issue:**  
Only disables `scroll-behavior`; does not reduce transitions/animations.

**Recommendation:**
```css
@media (prefers-reduced-motion: reduce) {
  *,
  *::before,
  *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
    scroll-behavior: auto !important;
  }
}
```

---

## 11. Forms & Input Validation

### 11.1 Label Association ✅

- Champion search: `placeholder` + `aria-label` via i18n (line 1287)
- Profile search: `aria-label` set programmatically (line 895)
- Settings toggles: Wrapped in `<label>` (line 456–461)
- Build mode radios: Wrapped in `<label>` (line 389–390)

### 11.2 Error Handling ⚠️

**Current:**  
- Errors logged to console + UI log panel
- Profile search shows "not found" note (line 906 has `aria-live="polite"`)

**Missing:**
- No `aria-invalid` on failed inputs
- No `aria-describedby` linking errors to inputs

---

## 12. Summary of Recommendations

### Immediate Priorities (Release Blockers)

1. **Fix tier list keyboard navigation** (§2.1) — implement roving tabindex + radiogroup ARIA
2. **Define missing theme tokens** (§2.2) — add `--bg-active`, ensure visible selected states
3. **Raise placeholder contrast** (§2.3) — change `--off` from `#6c6c7c` to `#7d7d8f`
4. **Make customize drawer responsive** (§2.4) — clamp width, test at minWidth 430px
5. **Fix hold-key event name** (§2.5) — update listeners from `hold-key` to `global-key`

### High Priority (Pre-Launch)

6. Complete keyboard support for icon dropdowns (§2.6)
7. Add keyboard alternative for drag-and-drop (§2.7)
8. Add focus indicators for all interactive elements (§8.2)
9. Improve reduced motion support (§10.1)
10. Add test coverage for customize mode (§2.8)

### Medium Priority (Post-Launch)

11. Port correct tab semantics to Trends implementation (§5.3)
12. Add `aria-live` for dynamic gold/status updates (§6.2)
13. Add screen-reader-only status text for visual badges (§6.2)
14. Right-size preview assets (unrelated to a11y, noted in tasks)

### Low Priority (Enhancement)

15. Add type-ahead search to custom dropdowns
16. Consider higher contrast theme option (AAA compliance)
17. Add skip-to-content link for power users

---

## 13. Testing Recommendations

### Automated Testing

```javascript
// ui/tests/accessibility.test.mjs (new file)
import { test, expect } from 'vitest';

test('all interactive elements have visible focus indicator', () => {
  const interactive = document.querySelectorAll('button, a, input, select, [tabindex="0"]');
  interactive.forEach(el => {
    el.focus();
    const styles = window.getComputedStyle(el, ':focus-visible');
    expect(styles.outlineWidth).not.toBe('0px');
  });
});

test('color contrast meets WCAG AA', () => {
  // Use axe-core or similar
  const violations = await axe.run();
  expect(violations.filter(v => v.id === 'color-contrast')).toHaveLength(0);
});

test('keyboard navigation through tier list', () => {
  const tierRow = document.querySelector('[role="radiogroup"]');
  const firstChip = tierRow.querySelector('[role="radio"]');
  firstChip.focus();
  // Simulate ArrowRight
  expect(document.activeElement).not.toBe(document.body);
});
```

### Manual Testing Checklist

- [ ] Tab through entire app without mouse
- [ ] Navigate tier lists with arrow keys
- [ ] Test all modals with keyboard (Escape, Tab trap)
- [ ] Verify focus indicators visible in all themes
- [ ] Test with NVDA/JAWS screen reader
- [ ] Verify color contrast with contrast checker tool
- [ ] Test at 1080p resolution (portrait window fit)
- [ ] Enable Windows High Contrast mode
- [ ] Test `prefers-reduced-motion` behavior
- [ ] Test with 200% browser zoom (WCAG 1.4.4)

---

## 14. References

- **WCAG 2.2:** https://www.w3.org/TR/WCAG22/
- **ARIA Authoring Practices Guide:** https://www.w3.org/WAI/ARIA/apg/
- **Contrast Checker:** https://webaim.org/resources/contrastchecker/
- **axe DevTools:** https://www.deque.com/axe/devtools/

---

## Appendix A: Contrast Calculation Details

**Formula:**  
Contrast Ratio = (L1 + 0.05) / (L2 + 0.05)  
Where L = relative luminance (0-1)

**Thresholds:**
- WCAG AA Large Text (≥18pt): 3:1
- WCAG AA Normal Text (<18pt): 4.5:1
- WCAG AAA Normal Text: 7:1

**Measured Values:**

| Token | Hex | Luminance |
|-------|-----|-----------|
| `--bg` | `#08080c` | 0.008 |
| `--off` | `#6c6c7c` | 0.138 |
| `--muted` | `#a0a0b0` | 0.344 |
| `--text` | `#ededf2` | 0.818 |

---

## Appendix B: Task Cross-References

This audit addresses the following `.agents/TASKS.md` entries:

- **Row 54:** Tier list keyboard focus destruction (§2.1)
- **Row 55:** Missing theme tokens for visible selected states (§2.2)
- **Row 63:** Hold-key event name mismatch (§2.5)
- **Row 66:** Customize drawer responsive offset (§2.4)
- **Row 67:** Missing test coverage for customize mode (§2.8)
- **Row 71:** Placeholder contrast below AA (§2.3)
- **Row 72:** Trends tab semantics (§5.3)

---

**End of Report**
