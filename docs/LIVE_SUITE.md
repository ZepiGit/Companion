# The Live Suite

Canonical policy and architecture reference for LoLCompanion's browser-based
verification environment. `docs/DEVELOPMENT.md` has exact commands and scenario URLs.
This document defines when the Live Suite is mandatory and how it gates CI/releases.

## What it is

The Live Suite is five pieces working together, none of which require a running League client or a Tauri build:

1. **Vite dev server** (`vite.config.mjs`) serving `ui/` with HMR.
2. **Browser-only mock Tauri runtime** (`tools/preview/mock-bootstrap.js`,
   `tools/preview/fixtures.js`) with deterministic scenarios and loud failures for unknown commands.
3. **Development control panel** (`tools/preview/dev-preview.html`) linking every mandatory scenario.
4. **Isolated HMR smoke** (`tests/preview/hmr-smoke.mjs`) proving CSS HMR and HTML/JavaScript reload, latency, restoration, and repository-source cleanliness.
5. **Playwright regression suite** (`tests/preview/`) proving automatic runtime/network failure gating, every scenario, invoke/event parity, touchpoint classification, keyboard behavior, WCAG A/AA axe checks, native/fullscreen viewports, DOM/production boundaries, and reviewed visual baselines.

The real Tauri/LCU runtime (`npm run tauri:dev` / `scripts/dev-tauri.ps1`) is
only needed for native-only concerns
(tray, global hooks, overlay windows, SQLite, foreground detection). The Live
Suite exists so that verifying everything else never requires that runtime,
a full `cargo tauri build`, or a live League session.

## Mandatory usage policy

Effective immediately, the Live Suite is the required verification gate for
LoLCompanion, in two layers.

### 1. Every implementation — local/manual gate

Any change to `ui/`, `tools/preview/`, `vite.config.mjs`,
`playwright.config.js`, `src-tauri/tauri.conf.json`, or a Rust command whose
payload shape is visible to the frontend, MUST be verified with the Live
Suite before it is committed or handed off:

```powershell
npm run verify
# equivalent to: npm test && npm run test:hmr && npm run test:ui
```

At minimum:

1. Start or reuse the Vite preview (`npm run dev` / `scripts/dev-preview.ps1 -Port <port>`).
2. Open the `?preview=` fixture(s) that exercise the changed state.
3. Run the matching Playwright test(s) and read console/runtime/network output.
4. Run `npm test` and `npm run test:hmr`.
5. For Rust changes, additionally run `cargo check` and `cargo test` in `src-tauri/`.

This is the named, authoritative gate; automated enforcement (below) makes
sure it cannot be silently skipped before a release.

Commit messages / CHANGELOG entries for UI/preview-affecting work should cite
the exact commands and results. Doc-only or Rust-only changes with no
frontend-visible payload change may skip the Playwright run — say so
explicitly in the commit message.

### 2. Every build/release — automated CI gate

`.github/workflows/verify.yml` runs its `windows` job on every push to `main`
and every pull request into `main`. It installs Chromium and runs
`npm run verify` — which includes `npm test`, `npm run test:hmr`, and
`npm run test:ui` — followed by the Rust checks. A red HMR or Playwright run
fails the `windows` job.

This turns "check every new build/release with the Live Suite" from a
convention into an enforced pipeline step: no installer or release asset can
be produced from a commit whose Playwright suite failed.

The job runs on `windows-latest` by necessity, not preference: Playwright
appends the platform to every screenshot baseline
(`…-chromium-win32.png`). A Linux runner would look for
`…-chromium-linux.png`, find nothing, and fail all four visual tests.
Windows is also the product's only shipping target (WebView2 + NSIS), so the
browser gate runs on the same platform family as the release. On failure the
job uploads `playwright-report/` and `test-results/` (traces, screenshots,
videos) as the `live-suite-failure-artifacts` artifact.

## Architecture

```mermaid
flowchart LR
    subgraph Preview["Browser preview — daily loop"]
        VITE["Vite dev server"] --> MOCK["mock-bootstrap.js + fixtures.js"]
        MOCK --> UI["ui/*.js, *.html"]
        PANEL["dev-preview.html"] --> VITE
        PW["Playwright tests"] --> VITE
    end
    subgraph Native["Real runtime — native smoke"]
        TAURI["Tauri / LCU runtime"] --> UI2["ui/*.js, *.html"]
        LCU["LCU WebSocket / Live Client API"] --> TAURI
    end
    subgraph CI["verify.yml"]
        PWCI["windows job: npm run verify"]
    end
```

## Release checklist

Before tagging `v<version>` or trusting a `main` build/release:

1. `windows` and `supply-chain` are green in CI for the release commit
   (GitHub Actions status on `verify.yml`).
2. Locally, `scripts/test-preview.ps1` passes on
   port `5173` as an independent double-check.
3. A real Tauri smoke (`scripts/dev-tauri.ps1`) on a correctly provisioned
   Windows host (Visual Studio/MSVC + Windows SDK) or the documented
   LoLCompanion GCP VM: confirm the native window has no `DEV PREVIEW`
   badge, Vite HMR still updates it, and LCU/overlay/loadscreen paths work
   against a real client.
4. Only then push the tag / trust the `main` release asset.

Step 3 remains manual because it needs real League/LCU state that the Live
Suite intentionally does not depend on.

## Ownership and maintenance

- When a Rust command's payload shape changes, update the matching case in
  `tools/preview/mock-bootstrap.js` and any affected fixture in
  `tools/preview/fixtures.js` in the same change — an unmocked or
  stale-shaped command fails loudly (`[PreviewRuntime] Unhandled invoke
  command: ...`) instead of silently.
- When a new mandatory UI state is introduced, add its fixture, its link in
  `tools/preview/dev-preview.html`, and a Playwright assertion in
  `tests/preview/preview.spec.js` in the same change. The drift guard fails
  if a fixture has no control-panel link or vice versa. Scenario-specific
  backend failures belong in `fixtures.js`'s `failures` map; expected
  failures reject `invoke()` without masquerading as an unhandled mock gap.
- When a new main tab is added to `ui/index.html`, extend `MAIN_TABS` in
  `tests/preview/preview.spec.js` so the all-tab smoke test covers it.
- Screenshot baselines under `tests/preview/preview.spec.js-snapshots/` are
  reviewed evidence, not a substitute for the DOM/console assertions;
  regenerate them deliberately (`--update-snapshots`) and note why in the
  handoff. They are platform-suffixed, so regenerate them on Windows to stay
  compatible with the `windows-latest` CI job.
- Main-window routes run with the product defaults from the 2026-09-04 design
  handoff: theme `terminal`, `data-tight="1"` and `data-autoscale="1"` (CSS
  `zoom` on `<html>`, 1.07 at the 1280×720 Playwright default, 1.44 at
  1568×1029). Geometry assertions therefore measure the zoomed layout; use
  `?scale=0` only when a test deliberately targets the unzoomed CSS layout.
  The companion crawler (`pet.js`) is non-deterministic (position, time of
  day, star field), so `expectStableScreenshot` hides `#pet-sky`/`#pet-layer`;
  `?pet=off` disables it for a whole page load.

## Known limitations

- The degraded-backend scenario covers rejected recommendation, tier-list,
  and ARAM-Mayhem commands during Champion Select. Explicit timeout and
  partial-payload variants are not yet modeled.
- The merged General settings surface still exposes the pre-existing
  `auto-start` and `minimize-tray` toggles, but `ui/main.js` does not wire
  either control to state or backend commands. The About text also contains
  the pre-existing static `Build 146+` label. These are tracked separately;
  the duplicate-panel fix deliberately preserved existing behavior.
- Native `cargo tauri dev`/`cargo tauri build` need Visual Studio/MSVC +
  Windows SDK. From Git Bash use the GNU target for `cargo check`/`cargo test`
  (coreutils `link` shadows MSVC `link.exe`).
- The Live Suite cannot substitute for the real Tauri/LCU smoke — it is a browser-only functional/regression gate, not a
  replacement for the native runtime checks in release-checklist step 3.
- `verify.yml` is the single CI pipeline. The former
  `.github/workflows/ci.yml` was deleted because it duplicated
  `test-js`/`check-rust` on the same `main` push/PR triggers while being a
  strict subset (no `cargo fmt --check`, no `npm audit`/`cargo audit`, no
  `--all-targets --all-features`, no Live Suite). `main` carries no branch
  protection, so no required status check referenced it.

## Native overlay

The Rust rewrite paints the overlay and the loadscreen natively
(`crates/companion-overlay`). Its tests do not run in the browser: they replay
the same preview scenarios in the native shell (`crates/companion-overlay/tests/scenarios.rs`,
1920×1080 and 2560×1440, with the surfaces the real page shows after the same
round, recorded by `tools/oracle/export-preview-runtime.mjs`). Which native test
carries each old overlay case of this suite is listed in
[`docs/OVERLAY_TESTS.md`](OVERLAY_TESTS.md); `npm run oracle:check` fails when
an old case has no row or a row names a test that does not exist. The old
overlay specs stay in this suite and green until the cutover.

## Reference

- Exact commands, scenario URLs, and troubleshooting: `docs/DEVELOPMENT.md`.
- Old overlay cases → native tests: `docs/OVERLAY_TESTS.md`.
- Verification rules and gates: `CLAUDE.md` (section „Verifikation").
