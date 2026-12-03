# The Preview Suite

Canonical policy and architecture reference for LoLCompanion's browser-based
verification environment. `docs/DEVELOPMENT.md` has exact commands and scenario URLs.
This document defines when the suite is mandatory and how it gates CI/releases.

## What it is

The suite verifies the **same Rust app code** the desktop build ships, compiled for
the web target (wasm) against deterministic mocks. It needs no League client and no
Windows host. Its pieces:

1. **The web build** — `scripts/next-build.mjs` runs `dx build --platform web` and
   stages `target/dx/lol-companion/debug/web/public` as `dist-next/`.
2. **The dev server** — `vite.next.config.mjs` serves `dist-next/` and injects
   `tools/preview/mock-bootstrap.js` plus `tools/preview/fixtures.js` before the app:
   a mock backend with loud failures for unknown commands, deterministic scenarios,
   and the frozen runtime snapshots.
3. **The development panel** — `tools/preview/dev-preview.html` links every scenario
   (`/?preview=<fixture>`).
4. **The Playwright family `app`** — `tests/preview/**` (excluding the standalone
   specs), one worker, port 5174, selection through `tests/preview/next-parity.json`:
   every main-window tab, overlay and loadscreen scenario, invoke/event parity,
   keyboard behaviour, WCAG A/AA axe checks, native/fullscreen viewports,
   DOM/production boundaries and reviewed visual baselines (408 cases).
5. **The node contracts** — `npm test`: the wire list (`runtime-contract`), the
   browser/production boundaries, the Live-Suite failure collector and the
   next-parity helper.
6. **The standalone file** — `scripts/build-standalone.mjs` inlines wasm, glue,
   assets and the preview backend into one HTML file; the Playwright family
   `standalone` opens it from `file://`.

A wasm page has no HMR: `npm run dev` rebuilds the module on a source change and the
page has to be reloaded. That is why there is no HMR smoke test any more.

The real runtime — Dioxus desktop, WebView2, LCU/Live Client, SQLite, tray, the
egui overlay process — is covered by the Rust tests, the Windows CI job (which runs
`--smoke`, the overlay and speech self-tests and a CDP walk of the main window) and,
finally, by Michel in a live game. The preview suite exists so that everything else
never needs that runtime.

## Mandatory usage policy

### 1. Every implementation — local/manual gate

Any change to `crates/companion-app/`, `crates/companion-core/` view models, the
preview mocks, `vite.next.config.mjs`, `playwright.config.js` or a command/event
payload visible to the app MUST be verified with the suite before it is committed:

```bash
npm run verify
# design → npm test → next:build → standalone → test:next → test:standalone
```

At minimum for UI work:

1. `npm run dev`, open the `?preview=` fixture(s) that exercise the changed state.
2. Run the matching Playwright test(s) and read console/runtime/network output.
3. Run `npm test`.
4. For Rust changes, additionally `scripts/gates.sh rust` (or `cargo test` in both
   workspaces).

Commit messages / CHANGELOG entries for UI-affecting work should cite the exact
commands and results. Doc-only changes may skip the Playwright run — say so
explicitly in the commit message.

### 2. Every build/release — automated CI gate

`.github/workflows/verify.yml` has five jobs: `windows` (fmt, Clippy and the tests of the root
workspace, the node contracts and the design check), `windows-app` (Clippy and the tests of
the app crate's Windows build), `linux-core` (`scripts/gates.sh rust` with one test thread),
`native-smoke` (`npm ci`, the build of overlay and app, both overlay renderers, the speech
self-test, both `--smoke` runs and the CDP walk of the main window on the real WebView2) and
`supply-chain` (`deny` + `audit`).

The preview suite itself is a Linux gate: its visual baselines are
`…-app-…-linux.png`, so a run must happen on Linux. No CI job runs it: the family stays a
local/Linux gate (`scripts/gates.sh next`, 408 cases) by decision — the node contracts
(`npm test`) do run in the `windows` job, and they guard the manifest selection the suite
is built from.

## Architecture

```mermaid
flowchart LR
    subgraph Preview["Web build — daily loop"]
        DX["dx build --platform web"] --> DIST["dist-next/"]
        DIST --> VITE["vite.next.config.mjs"]
        VITE --> MOCK["mock-bootstrap.js + fixtures.js"]
        MOCK --> APP["Dioxus wasm app"]
        PANEL["dev-preview.html"] --> VITE
        PW["Playwright family app"] --> VITE
        SA["Playwright family standalone"] --> FILE["lolcompanion_app.html"]
    end
    subgraph Native["Real runtime — Rust tests + Windows CI"]
        APP2["lol-companion.exe (WebView2)"] --> BACK["companion-backend in-process"]
        OV["lol-companion.exe overlay (egui)"] --> PIPE["Pipe"]
        LCU["LCU / Live Client API"] --> BACK
    end
    subgraph CI["verify.yml"]
        L["linux-core: gates.sh rust"]
        W["windows: build + smoke + CDP"]
        WA["windows-app: clippy + app tests"]
        S["supply: deny + audit"]
    end
```

## Release checklist

Before tagging `v<version>` or trusting a `main` build/release:

1. `linux-core`, `windows`, `windows-app`, `native-smoke` and `supply-chain` are green in CI
   for the release commit.
2. Locally: `scripts/gates.sh all` and `npm run verify` are green.
3. A real runtime smoke on a provisioned Windows host (MSVC + Windows SDK or the
   documented LoLCompanion GCP VM): the window has no `DEV PREVIEW` badge, LCU,
   overlay and loadscreen work against a real client.
4. Only then push the tag / trust the `main` release asset.

Step 3 remains manual because it needs real League/LCU state that the preview suite
intentionally does not depend on.

## Ownership and maintenance

- When a command's payload shape changes, update the matching case in
  `tools/preview/mock-bootstrap.js`, `tools/standalone/backend.js` and any affected
  fixture in `tools/preview/fixtures.js` in the same change — the node contract
  (`npm test`) fails when a mock misses a command, and an unmocked call fails loudly
  at runtime instead of silently.
- When a new mandatory UI state is introduced, add its fixture, its link in
  `tools/preview/dev-preview.html`, and a Playwright assertion in the same change.
  Scenario-specific backend failures belong in `fixtures.js`'s `failures` map.
- When a new tab is added, extend the tab smoke test and the manifest
  (`tests/preview/next-parity.json`) so the gate covers it.
- Screenshot baselines under `tests/preview/**/*-snapshots/` are reviewed evidence,
  not a substitute for the DOM/console assertions; regenerate them deliberately
  (`--update-snapshots`) with a second run as stability proof and note why. They are
  platform-suffixed (`-linux`), so regenerate on Linux.
- Main-window routes run with the product defaults: theme `terminal`, `data-tight="1"`
  and `data-autoscale="1"` (CSS `zoom` on `<html>`, 1.07 at the 1280×720 Playwright
  default, 1.44 at 1568×1029). Geometry assertions therefore measure the zoomed
  layout; use `?scale=0` only when a test deliberately targets the unzoomed CSS layout.
  The companion crawler is non-deterministic, so `expectStableScreenshot` hides its
  layers; `?pet=off` disables it for a whole page load.

## Known limitations

- The degraded-backend scenario covers rejected recommendation, tier-list and
  ARAM-Mayhem commands during Champion Select. Explicit timeout and partial-payload
  variants are not yet modeled.
- The preview suite is a browser-only functional/regression gate, not a replacement
  for the native runtime checks in release-checklist step 3.
- `verify.yml` is the single CI pipeline. `main` carries no branch protection, so no
  required status check references it.

## Native overlay

The overlay and the loadscreen are painted natively (`crates/companion-overlay`).
Their tests do not run in a browser: they replay the same preview scenarios in the
native shell (`crates/companion-overlay/tests/scenarios.rs`, 1920×1080 and 2560×1440)
against the frozen runtime snapshot in
`crates/companion-core/tests/fixtures/preview-runtime.json`. Which native test carries
each old overlay case is listed in [`docs/OVERLAY_TESTS.md`](OVERLAY_TESTS.md); which
of the 680 old node cases each test carries is listed in [`docs/APP_TESTS.md`](APP_TESTS.md).
`scripts/mapping-check.mjs` fails when a mapping row references a Rust path (`::name`)
that does not exist, and `scripts/cutover-check.mjs` proves the Tauri shell and the JS UI
stay gone.

## Reference

- Exact commands, scenario URLs, and troubleshooting: `docs/DEVELOPMENT.md`.
- Old cases → current tests: `docs/APP_TESTS.md`, `docs/OVERLAY_TESTS.md`.
- Verification rules and gates: `CLAUDE.md` (section „Verifikation").
