# 46 — Dioxus: Shell, Router, Topbar, `WebMockBackend`, Paritäts-Manifest
Status: ready
Blocked by: 09, 19, 20
Phase: P5
Type: task

## Ziel
Die Dioxus-App zeigt Titelleiste, Tab-Leiste, Topbar und fünf leere Tab-Flächen mit den ids der alten UI; im Web-Build spricht sie über `WebMockBackend` mit dem bestehenden Mock, und die ersten Specs der Live Suite laufen gegen sie.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich", `porting-map.md` Abschnitt 6
- `ui/index.html:1-110` und die Hüllen der fünf Tabs, `ui/tab-router.js`, `ui/window-chrome.js`, `ui/theme.js`, `ui/dom.js` (`stateCard`), `ui/main.js` (Listener `status`, `gameflow`, `locale` um `:270-340`; Badges, Phase)
- `tools/preview/mock-bootstrap.js:1-120` und `:700-778` (wie `window.__TAURI__` und `previewRuntime` entstehen), `vite.config.mjs`, `playwright.config.js`
- `tests/preview/versions.spec.js`, `tests/preview/preview.spec.js` (Tab-Navigation)
- Dioxus-0.7-Doku zu `document::eval` (Senden/Empfangen), Signals, Context (Quelle im Answer)

## Ändere/Erzeuge
- `crates/companion-app/src/{app,router,topbar,titlebar,state,i18n_ctx,theme,state_card,toast}.rs`, `src/backend_web.rs`
- `vite.next.config.mjs` (serviert `dist-next/` auf 5174 und dieselben Pfade für `tools/preview`, `tests/fixtures`, `ui/assets` wie die bestehende Vite-Konfiguration), `package.json`
- `tests/preview/next-parity.json`, `playwright.config.js` (Projekt `next` liest das Manifest), `scripts/gates.sh`, `CHANGELOG.md`

## Schritte
1. `WebMockBackend` implementiert `Backend`: `invoke` ruft per `document::eval` `window.__TAURI__.core.invoke(cmd, args)` und gibt das Ergebnis als JSON zurück; `subscribe` registriert je `EventName` `window.__TAURI__.event.listen` und reicht Payloads weiter.
2. Die HTML-Vorlage des Web-Builds lädt vor der App `fixtures.js` und `mock-bootstrap.js`, sodass `/?preview=<szenario>` wie bei der alten UI funktioniert.
3. Shell: `#window-titlebar`, `nav#tabs-nav` mit Roving-Focus und den Tabs `live | recs | builds | profile | settings`, Topbar mit `#champ`, `#phase`, `#mode-control`, `#badge-lcu`, `#badge-live`, `#update-badge`, `#overlay-hint-badge`, `main#main` mit den fünf `#tab-*`-Flächen. Autoscale nach der Formel in `porting-map.md` Abschnitt 1; `uiAnim_v1`, `uiAutoscale_v1`.
4. Zustand: `PrefStore` als Context (Start über `storage_initialize`, Sync über `app-storage-changed`); Sprache aus `uiLang_v1`; `status`, `gameflow`, `locale` treiben Badges und Phase.
5. Routing und Modus (`mode_v1`) nach `tab-router.js`; View-Model dafür pur in `companion-core` mit Tests.
6. `next-parity.json`: `{ "specs": { "<datei>": "all" | ["Testtitel", …] } }`. Das Projekt `next` führt genau diese Tests aus. Trage ein: `versions.spec.js` und die Tab-Navigationsfälle aus `preview.spec.js`.

## Orakel
`scripts/gates.sh next` mit den eingetragenen Specs; SSR-Tests für Shell und Topbar; Unit-Tests für das Routing-Model. Mutationsprobe: ändere die id eines Tabs, sieh Spec und SSR-Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Die eingetragenen Specs sind grün; ihre Liste steht im Answer.
- Commit `feat(app): add the dioxus shell, router and mock backend bridge`.

## Grenzen
Tab-Inhalte folgen in 48–61. `ui/` bleibt unverändert.

## Answer
