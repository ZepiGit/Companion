# LoLCompanion Development Guide

This document provides exact commands and scenario URLs for developing and testing LoLCompanion in the browser mock (Live Suite).

## Quick Start

```bash
# Start the preview dev server on default port 5173
npm run dev

# Open the scenario control panel in your browser
# http://127.0.0.1:5173/dev-preview.html
```

## Scenario URL Reference

Every fixture in `tools/preview/fixtures.js` is reachable via the `?preview=` query parameter. The control panel at `/dev-preview.html` lists all scenarios grouped by app state.

### Main Shell (Tabs: Live / Tiers / Recs / Builds / Profile / Settings)

| Route | Meaning |
|-------|---------|
| `/?preview=dashboard` | Connected client at the main menu. |
| `/?preview=disconnected` | No LCU connection; status badge shows "Disconnected". |
| `/?preview=lobby` | Connected client in a lobby. |
| `/?preview=matchmaking` | Queue active, searching for match. |
| `/?preview=ready-check` | Match found, ready prompt shown. |
| `/?preview=end-of-game` | Game complete; "Ending" banner displayed. |

### Champion Select (Tabs: Live / Tiers / Recs / Builds / Profile / Settings)

| Route | Meaning |
|-------|---------|
| `/?preview=champ-select-ahri` | Mid-lane recommendation for Ahri vs Yasuo. |
| `/?preview=champ-select-jinx` | ADC recommendation for Jinx vs Garen. |
| `/?preview=degraded-backend` | Champion Select where recommendation/tier/mayhem commands fail. |
| `/?preview=ingame-jinx` | Running Summoner's Rift game as Jinx (bot lane vs Caitlyn/Lulu) — design handoff reference 01. |

### Appearance overrides (main window only)

Every main-window route accepts the prototype's debug switches from the 2026-09-04 design handoff.
They override the persisted setting for that page load only; the Tauri build loads without a query
string, so there the setting alone applies.

| Query | Effect |
|-------|--------|
| `?tight=0` / `?tight=1` | Terminal × Tight palette off/on (`data-tight` on `<html>`, setting `themeTight_v1`). |
| `?scale=0` / `?scale=1` | Window autoscale off/on (`data-autoscale` + CSS `zoom`, setting `uiAutoscale_v1`). |
| `?pet=off` | Companion crawler off for this load. |
| `?pet=debug` | Companion debug overlay: occupancy map, path, HUD (`window.LoLPet.state()`). |
| `?pethour=2` | Force the companion's time of day (0–23), e.g. night visitor at 02:00. |

### Loadscreen (Page: /loadscreen.html)

| Route | Meaning |
|-------|---------|
| `/loadscreen.html?preview=loadscreen` | Five players per team. Self player: Zeptarus#EUW. |

### In-game Overlay (Page: /overlay.html)

| Route | Meaning |
|-------|---------|
| `/overlay.html?preview=ingame-early` | Early-game overlay state. |
| `/overlay.html?preview=ingame-mid` | Mid-game overlay with one completed item. |
| `/overlay.html?preview=ingame-late` | Late-game overlay with two completed items. |
| `/overlay.html?preview=ingame-gold-short` | Target item almost affordable. |
| `/overlay.html?preview=ingame-full-build` | Completed recommendation hides the item panel. |
| `/overlay.html?preview=overlay-visible` | Explicit visible-state contract. |
| `/overlay.html?preview=overlay-hidden` | Explicit out-of-game hidden-state contract. |

## Test Commands

All commands are run from the repo root (`C:\Users\miche\Desktop\Companion` on Windows).

```bash
# Run all JS unit tests
npm test

# Run the HMR smoke test (Vite dev server must be running)
npm run test:hmr

# Run the full Playwright Live Suite (chromium, workers=1)
npm run test:ui

# Run all gates: JS unit + HMR + Playwright
npm run verify

# Run Playwright in headed mode for debugging
npm run test:ui:headed

# Run Playwright with the interactive UI
npm run test:ui:watch

# Regenerate screenshots deliberately (after a layout change)
npm run test:ui -- --update-snapshots
# Then re-run without the flag to confirm stability
npm run test:ui
```

### Port Configuration

The default dev server port is **5173**. The test suite respects these environment variables:

- `VITE_PORT` — the port Vite listens on (default 5173)
- `PORT` — fallback if `VITE_PORT` is unset
- `PLAYWRIGHT_BASE_URL` — full base URL for tests (overrides host/port)

The PowerShell helper scripts set these automatically:

```powershell
# Start the preview server on a custom port
.\scripts\dev-preview.ps1 -Port 5174

# Run the Playwright suite against that port
.\scripts\test-preview.ps1 -Port 5174
```

When `scripts/test-preview.ps1` is run without arguments, it defaults to port 5173 and sets `PLAYWRIGHT_BASE_URL=http://127.0.0.1:5173`.

## Troubleshooting

- **Port already in use**: The Vite dev server will fail to start if another process holds the port. Kill the existing process or choose a different port with `.\scripts\dev-preview.ps1 -Port <port>`.
- **Self-signed certificate warnings**: The preview server runs on HTTP (`http://127.0.0.1`), so HTTPS is not required locally.
- **Tests hitting the wrong server**: Ensure `PLAYWRIGHT_BASE_URL` matches the running dev server. The `versions.spec.js` test explicitly asserts that the host is `127.0.0.1`/`localhost` and the port matches `VITE_PORT`/`PORT`.
- **Server already running locally**: Playwright's `webServer` configuration (`reuseExistingServer: !CI`) will reuse an existing dev server when running locally. In CI, a fresh server is always started.

## CI Flow

The GitHub Actions workflow (`.github/workflows/build-windows.yml`) includes a `test-live-suite` job that mirrors `npm run verify`:

1. `npm test` — JS unit tests and static checks
2. `npm run test:hmr` — HMR smoke test
3. `npm run test:ui` — Playwright Live Suite across all pages

The CI job enforces the Live Suite gate before any release build.
