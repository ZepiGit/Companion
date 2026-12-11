# LoLCompanion Development Guide

This document provides exact commands and scenario URLs for developing and testing LoLCompanion in the browser mock (preview suite).

## Quick Start

```bash
# Build the Dioxus web shell, then serve it with the mock on default port 5173.
# Every Rust change under crates/ is rebuilt in place; reload the page after.
npm run dev

# Open the scenario control panel in your browser
# http://127.0.0.1:5173/dev-preview.html

# A single HTML file for sharing: the web build, the wasm and the mock backend
# in one page that opens from file:// (?mode=classic|aram|arena)
npm run standalone
```

## Scenario URL Reference

Every fixture in `tools/preview/fixtures.js` is reachable via the `?preview=` query parameter. The control panel at `/dev-preview.html` lists all scenarios grouped by app state.

### Main Shell (Tabs: Live / Champions / Builds / Profile / Settings)

| Route | Meaning |
|-------|---------|
| `/?preview=dashboard` | Connected client at the main menu. |
| `/?preview=disconnected` | No LCU connection; status badge shows "Disconnected". |
| `/?preview=lobby` | Connected client in a lobby. |
| `/?preview=matchmaking` | Queue active, searching for match. |
| `/?preview=ready-check` | Match found, ready prompt shown. |
| `/?preview=end-of-game` | Game complete; "Ending" banner displayed. |

### Champion Select (Tabs: Live / Champions / Builds / Profile / Settings)

| Route | Meaning |
|-------|---------|
| `/?preview=champ-select-ahri` | Mid-lane recommendation for Ahri vs Yasuo. |
| `/?preview=champ-select-jinx` | ADC recommendation for Jinx vs Garen. |
| `/?preview=degraded-backend` | Champion Select where recommendation/tier/mayhem commands fail. |
| `/?preview=ingame-jinx` | Running Summoner's Rift game as Jinx (bot lane vs Caitlyn/Lulu) — design handoff reference 01. |

### Appearance overrides (main window only)

Every main-window route accepts the prototype's debug switches from the 2026-09-04 design handoff.
They override the persisted setting for that page load only; the desktop build loads without a query
string, so there the setting alone applies. There is no `?tight=` override: the Terminal × Tight
look is fixed (`data-tight="1"` in the desktop shell); the `themeTight_v1` key remains stored, but
no query parameter reads it.

| Query | Effect |
|-------|--------|
| `?scale=0` / `?scale=1` | Window autoscale off/on (`data-autoscale` + CSS `zoom`, setting `uiAutoscale_v1`). |
| `?pet=off` | Companion crawler off for this load. |
| `?pet=debug` | Companion debug overlay: occupancy map, path, HUD (`window.LoLPet.state()`). |
| `?pethour=2` | Force the companion's time of day (0–23), e.g. night visitor at 02:00. |

### Native Overlay and Loadscreen (separate process)

The overlay and the loadscreen are painted natively (`crates/companion-overlay`), so their
scenarios are not browser routes. Replay one in a normal window:

```bash
cargo run -p companion-overlay -- --preview ingame-mid
cargo run -p companion-overlay -- --preview loadscreen
cargo run -p companion-overlay -- --preview overlay-visible
```

The names are the scenario files of the frozen preview runtime
(`crates/companion-core/tests/fixtures/scenarios/`): `overlay-…`, `ingame-…`, `loading-…` and
`loadscreen`. `--fixtures <ordner>` points at another folder. The first frame plays the event round
once and both clocks start there (`--preview` is the frozen mode, not the 1-s ticks of the mock).
`--selftest` checks the renderer and its transparency, `--selftest-speech` the speech output.

## Test Commands

All commands are run from the repo root (`C:\Users\miche\Desktop\Companion` on Windows).

```bash
# Node checks: the wire contract of both mocks and the desktop boundaries
npm test

# Build dist-next/ and run the app suite registered in tests/preview/next-parity.json
npm run next:build
npm run test:next

# The single-file artifact: build it, then open it per file://
npm run standalone
npm run test:standalone

# Everything a change has to pass: design bundle, node checks, web build,
# standalone build, app suite and the standalone oracle
npm run verify

# One spec in headed mode, or with the interactive UI
npx playwright test --project="app:next/shell.spec.js" --headed
npx playwright test --project="app:next/shell.spec.js" --ui

# Regenerate screenshots deliberately (after a layout change)
npx playwright test --project="app:next/champs-detail.spec.js" --update-snapshots
# Then re-run without the flag to confirm stability
npx playwright test --project="app:next/champs-detail.spec.js"
```

### Port Configuration

`npm run dev` serves on **5173**; the app suite starts its own server on **5174**.

- `NEXT_PORT` — the port the server listens on (dev server and app suite)
- `VITE_PORT` — fallback for `npm run dev` if `NEXT_PORT` is unset; the app suite ignores it
- `NEXT_BASE_URL` — full base URL for the app suite (overrides host/port); its port wins over `NEXT_PORT`

`playwright.config.js` derives the one port of the app suite and starts the server on it, so
Playwright waits on and navigates to the same port. Parallel workers choose their own port,
so two checkouts never collide:

```bash
NEXT_PORT=6255 npm run dev
NEXT_PORT=6255 npm run test:next
```


## Troubleshooting

- **Port already in use**: The server fails to start when another process holds the port. Stop that process or pick another port with `NEXT_PORT`/`VITE_PORT`.
- **Self-signed certificate warnings**: The preview server runs on HTTP (`http://127.0.0.1`), so HTTPS is not required locally.
- **Tests hitting the wrong server**: The app suite starts its own server on the port of its base URL (`NEXT_BASE_URL`, else `NEXT_PORT`, else 5174); `versions.spec.js` asserts that the page is served from that port.
- **Server already running locally**: Playwright always starts its own server (`reuseExistingServer: false`), both locally and in CI. Stop a dev server occupying the test port or pick another one with `NEXT_PORT`/`NEXT_BASE_URL`. `npm run dev` serves on 5173 and rebuilds the wasm in place, so a page reload picks up source edits; the test server on 5174 stages `dist-next/` and never watches.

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

`.github/workflows/verify.yml` splits the gates by platform; `npm run verify` is the local equivalent of the browser-facing parts:

1. `npm test` — the wire contract of both mocks and the desktop boundaries
2. `npm run next:build` + `npm run test:next` — the Dioxus web build and its Playwright suite
3. `npm run standalone` + `npm run test:standalone` — the single file opened per `file://`

The workflow covers the Rust stages only: `scripts/gates.sh rust` (in `linux-core`, over both
workspaces), clippy and the tests of the app's Windows build (`windows-app`),
`scripts/gates.sh supply`, the Windows standalone build (`native-smoke`) and the
`npm test` node contracts (in the `windows` job). `scripts/gates.sh win` and
`scripts/gates.sh next` are local gates; the preview suite needs Linux baselines and a browser.
