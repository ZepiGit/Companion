# 09 — Spike: Dioxus-Shell als Web-Build und Desktop-exe
Status: ready
Blocked by: 03
Phase: P0
Type: spike

## Ziel
`crates/companion-app` rendert eine Hello-Shell mit der echten Titelleiste: als Web-Build, den Playwright auf der VM testet, und als Desktop-exe mit rahmenlosem Fenster, Tray und Smoke-Modus.

## Lies zuerst
- `ui/index.html:1-110` (Kopf, Titelleiste, Skripte), `ui/window-chrome.js`, `ui/tokens.css`, `ui/themes.css`, `ui/terminal.css` (erste 60 Zeilen)
- `playwright.config.js`, `vite.config.mjs`, `tests/preview/versions.spec.js` (Aufbau eines Specs)
- Doku (Quelle im Answer nennen): Dioxus 0.7 Desktop (`dioxus::desktop::Config`, `WindowBuilder`, `with_decorations(false)`, `trayicon::init_tray_icon`, `WindowCloseBehaviour`, `with_windows_browser_args`), Dioxus 0.7 Web und `dx`-CLI (Installation, `dx build --platform web`), `dioxus-ssr`.

## Ändere/Erzeuge
- `Cargo.toml` (Mitglied `crates/companion-app`)
- `crates/companion-app/Cargo.toml`, `Dioxus.toml`, `src/lib.rs`, `src/main.rs`, `tests/ssr.rs`
- `tests/preview/next/hello.spec.js`, `playwright.config.js` (Projekt `next`), `package.json` (Skripte `next:build`, `next:serve`, `test:next`)
- `scripts/gates.sh` (Stufe `next`; `NEUTRAL_CRATES` um `companion-app`), `.gitignore` (Build-Ausgabe), `CHANGELOG.md`

## Dependencies
`dioxus = "0.7"` mit zielabhängigen Features: `web` für `wasm32`, `desktop` für `cfg(windows)`; ohne Renderer auf Linux. Dev: `dioxus-ssr = "0.7"`. Werkzeug: `dx` in der zur Crate passenden 0.7-Version (nach Doku installieren; Version im Answer notieren).

## Schritte
1. **lib:** Komponente `App` mit der Titelleiste aus `ui/index.html` — gleiche ids und Klassen: `#window-titlebar`, `#patch-pill`, `#window-minimize`, `#window-maximize`, `#window-close` — und einem `<main id="main">` mit dem Text `Companion next`. Das CSS kommt per `include_str!` aus `ui/tokens.css`, `ui/themes.css`, `ui/terminal.css`, `ui/style.css` in ein `<style>`-Element; `data-theme="terminal"` steht am Wurzelelement.
2. **SSR-Test zuerst** (`tests/ssr.rs`): `dioxus_ssr::render` liefert HTML, das `id="window-titlebar"` und `id="window-close"` enthält.
3. **Web-Build:** `npm run next:build` baut nach `dist-next/`; `npm run next:serve` serviert das Verzeichnis auf Port 5174. `hello.spec.js` öffnet die Seite, erwartet `#window-titlebar` sichtbar und den Text `Companion next`. Das Playwright-Projekt `next` nutzt `NEXT_BASE_URL` (Default `http://127.0.0.1:5174`) und läuft nur über `tests/preview/next/`.
4. **Desktop-bin** (`cfg(windows)`): Fenster 1080×720, Mindestgröße 1080×720, ohne Dekoration; Tray-Icon mit Linksklick „Fenster zeigen"; `--smoke` beendet die App 5 Sekunden nach dem ersten Render mit Exit 0; `--remote-debugging-port=<n>` reicht das Argument an WebView2 durch.
5. **D3 prüfen:** Baut der Workspace mit `src-tauri` und `companion-app` zusammen (`scripts/gates.sh win`)? Meldet Cargo einen `links`-Konflikt (zwei Versionen einer nativen Bibliothek), nimm `companion-app` aus dem Workspace (`exclude`) und gib ihm ein eigenes Lockfile; dokumentiere das Ergebnis für D3.
6. Passe `stage_win` in `scripts/gates.sh` an, falls `--all-features` die Features `web` und `desktop` gleichzeitig einschaltet und das nicht baut.

## Orakel
- `cargo test -p companion-app` (SSR) grün; Mutationsprobe: benenne `window-close` um, sieh Test und Spec rot.
- `scripts/gates.sh next` grün auf der VM.
- Windows: „Offen bis Push: `lol-companion.exe --smoke` und CDP-Smoke".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- SSR-Test und `hello.spec.js` sind grün.
- D3 ist unter `## Answer` beantwortet (gemeinsamer Workspace: ja/nein, mit Fehlermeldung bei nein).
- Commit `feat: add the dioxus shell spike with a web preview and desktop smoke mode`.

## Grenzen
Kein Backend, keine Daten. `ui/` bleibt unverändert.

## Answer
