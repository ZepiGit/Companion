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

# Run the HMR smoke test (starts its own HMR-enabled server on a temporary UI copy)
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

- **Port already in use**: The Vite dev server will fail to start if another process holds the port. Stop the existing process or choose an unused test port with `.\scripts\test-preview.ps1 -Port <port>`.
- **Self-signed certificate warnings**: The preview server runs on HTTP (`http://127.0.0.1`), so HTTPS is not required locally.
- **Tests hitting the wrong server**: Ensure `PLAYWRIGHT_BASE_URL` matches the running dev server. The `versions.spec.js` test explicitly asserts that the host is `127.0.0.1`/`localhost` and the port matches `VITE_PORT`/`PORT`.
- **Server already running locally**: Playwright always starts its own server (`reuseExistingServer: false`), both locally and in CI. Stop a dev server occupying the test port, or choose an unused port with `.\scripts\test-preview.ps1 -Port <port>`. Its server-only `LOLCOMPANION_E2E=1` flag disables Vite HMR and file watching, so source edits cannot reload a page between test actions. Normal `npm run dev` and the isolated `npm run test:hmr` server keep HMR and watching enabled.

## Performance-Messung Jungle Tracker

Alles läuft ohne laufendes League-Spiel und misst den jeweils aktuellen Repo-Code; die Werkzeuge liegen bewusst außerhalb des Repos. Vorher/Nachher mit derselben Methode vergleichen (Baselines unter `C:\Temp\perf-baseline-*.txt`).

### Vision- und Schätzer-Microbench

Crate `C:\Temp\perf-bench-live` bindet `jungle_vision.rs`, `jungle_estimator.rs`, `jungle_map.rs` und `augment_vision.rs` per `#[path]` aus dem Repo ein (keine eingefrorene Kopie). Referenzicons stehen in `C:\Temp\perf-audit-opus-bench\icons.txt` (19 lokale PNGs, Umgebungsvariable `ICONS` überschreibt). Aufruf (Git Bash):

```bash
cd C:/Temp/perf-bench-live && CARGO_TARGET_DIR='C:\Temp\perf-bench-live-target' cargo build --release \
  && C:/Temp/perf-bench-live-target/release/jt-live-bench.exe
```

Ausgabe: `detect` Median/p95 für ROI 280/340/420 × Szenen (leer, 2 Ringe, 8 Ringe, 2 Ringe + 31 rote Punkte/Strukturen) gegen den produktiven `Detector`, `Estimator::update` über 10 800 Ticks und die Ergebnissignaturen (Champion, x/y/Confidence als Bits). Die Signaturen müssen vorher und nachher identisch sein; Median und p95 dürfen sich nicht verschlechtern.

### Overlay-Frontend (Playwright gegen die Vite-Preview)

Eigenen Vite-Port wählen (z. B. 5291) und die Probes aus `C:\Temp\perf-audit-opus-bench` ausführen:

- `overlay-probe.cjs`: Zustände tracking/spotted/mia/waiting_game, je 10 s mit rAF-Zählern, Canvas-Aufrufen, RecalcStyle, Layout und TaskDuration.
- `overlay-probe2.cjs`: realistischer 1-Hz-Snapshotstrom mit driftenden Zellen, DPR 1 und 1,5, zusätzlich hold-versteckt (rAF-getriebene Draws und `clearRect` pro 10 s).

### Hauptfenster

`main-probe.cjs` (`BASE=http://127.0.0.1:<port>`): Live-Tab aktiv gegen Einstellungstab aktiv gegen verborgenes Dokument; zählt Mutationen in `#jungle-live-body` und `#jungle-settings`, neu erzeugte `<img>` und Metriken pro 10 s. Bei aktivem Einstellungstab müssen die Mutationen in `#jungle-live-body` 0 sein.

### Optional ingame (Custom Game)

PowerShell-CPU-Zeitdelta von `lol-companion` und den `msedgewebview2`-Kindern über 60 s, Thread-Zeiten, `\GPU Engine(*)\Utilization Percentage` und PresentMon-Frametime p99; zusätzlich Event-Zähler für `waiting_game`/`loading_icons` (Live-TTL-Churn).

## CI Flow

The GitHub Actions workflow (`.github/workflows/build-windows.yml`) includes a `test-live-suite` job that mirrors `npm run verify`:

1. `npm test` — JS unit tests and static checks
2. `npm run test:hmr` — HMR smoke test
3. `npm run test:ui` — Playwright Live Suite across all pages

The CI job enforces the Live Suite gate before any release build.
