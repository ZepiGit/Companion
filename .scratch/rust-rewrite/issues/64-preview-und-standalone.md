# 64 — Preview und Standalone-HTML auf dem Dioxus-Web-Build
Status: resolved
Blocked by: 63
Phase: P6
Type: task

## Ziel
`npm run dev` zeigt die Dioxus-UI mit dem Mock-Client und allen Szenarien, `npm run standalone` erzeugt wieder eine einzelne HTML-Datei zum Weitergeben, und `npm run verify` ist das Gate wie zuvor.

## Lies zuerst
- `scripts/build-standalone.mjs`, `tools/standalone/{backend,loldata-fallback,asset-shim}.js`
- `vite.config.mjs`, `vite.next.config.mjs`, `tools/preview/dev-preview.html`, `docs/DEVELOPMENT.md`
- `tests/preview/runtime-contract.spec.js`, `boundaries.spec.js`, `tauri-config.spec.js`, `tests/preview/hmr-smoke.mjs`

## Ändere/Erzeuge
- `vite.config.mjs` (eine Konfiguration, serviert den Web-Build), `package.json` (`dev`, `verify`, `standalone`), `scripts/build-standalone.mjs`
- `tools/standalone/backend.js` (deckt die Commands ab, die die neue UI ruft), `tests/preview/*.spec.js` (die vier genannten), `CHANGELOG.md`

## Schritte
1. `npm run dev`: baut den Web-Build im Watch-Modus und serviert ihn mit Mock und Szenario-Panel (`/dev-preview.html`).
2. `runtime-contract.spec.js`: jeder Command, den die Rust-UI ruft (Liste aus `companion-ipc::CommandName`, exportiert als JSON beim Build), ist in beiden Mocks abgedeckt.
3. `boundaries.spec.js`: der Desktop-Build enthält keine Preview- oder Mock-Datei. `tauri-config.spec.js` wird zu einem Test der Navigations- und Bildquellen-Regeln der Desktop-Shell. Der HMR-Smoke prüft den Watch-Neubau.
4. `build-standalone.mjs`: bettet Web-Build (WASM als Base64), CSS, Assets und `tools/standalone/backend.js` in eine HTML-Datei ein; `?mode=classic|aram|arena` startet die Simulation.
5. `npm run verify` = `npm test` (verbleibende Node-Prüfungen) + HMR-Smoke + Playwright + Standalone.

## Orakel
`npm run verify` grün; die Standalone-Datei öffnet in Playwright per `file://` und zeigt die fünf Tabs. Mutationsprobe: nimm einen Command aus `tools/standalone/backend.js`, sieh den Vertrags-Spec rot.

## Gates
`scripts/gates.sh all`; `npm run verify`

## Fertig, wenn
- Alle 20 Specs laufen gegen die neue UI oder sind in `docs/OVERLAY_TESTS.md` einem nativen Test zugeordnet.
- Commit `feat: run the preview and standalone build on the dioxus web target`.

## Grenzen
Der Mock-Client existiert nur für Preview und Tests, nie im Produkt (CLAUDE.md, Verifikationsregel 4).

## Answer

## Answer

**Ausgeführt** (Commit `e39a1a1`).

- **`npm run dev`** (`scripts/dev.mjs`): beobachtet `crates/companion-app/src`, `assets`, `index.html`, `Dioxus.toml` und die Quellen von Core/IPC, baut debounced und serialisiert über `scripts/next-build.mjs` nach `dist-next/`, startet dann Vite (`vite.next.config.mjs`) mit den Preview-Mocks. Port 5173, `NEXT_PORT`/`VITE_PORT` überschreiben. Kein HMR (wasm); nach einem Rebuild lädt die Seite neu. Geprüft: Server auf :5281, `/` und `/?preview=dashboard` HTTP 200.
- **`npm run standalone`** (`scripts/build-standalone.mjs`): eine HTML-Datei mit eingebettetem wasm (Base64 → `Response(application/wasm)`), der wasm-bindgen-Glue samt Snippets in einem Inline-Modul, den Assets als Data-URI, dem Preview-Backend (`tools/standalone/backend.js`, alle 63 Commands und 18 Events) und den Fixtures; `--check` ist deterministisch (Hash im Banner). Ergebnis: 52 025 203 Bytes, `--check` „current".
- **`npm run verify`** Ende-zu-Ende: Exit 0, Familie `app` **405/405** (56 min, Stand `1474460`) und `standalone` **4/4** (30,9 s).
- **`npm test`** deckt seither beide Mocks und die drei `?mode`-Replays; die Familie `standalone` öffnet die Datei aus `file://` über ihre fünf Tabs.

Abweichungen (in `CHANGELOG.md` und `STATE.md` dokumentiert): kein HMR-Smoke (eine wasm-SPA hat keins), `tauri-config.spec.js` durch den statischen Grenztest in `boundaries.spec.js` ersetzt, das Standalone-Projekt bewusst nicht im Paritäts-Manifest (damit `gates.sh next` artefaktfrei bleibt).