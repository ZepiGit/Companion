# 63 — Cutover: Dioxus-App wird das Produkt
Status: blocked
Blocked by: 39, 45, 61, 62
Phase: P6
Type: task

## Voraussetzung
Michel hat die Phasen P0–P5 gepusht, die Windows-CI ist grün, und in `STATE.md` ist die Liste „Wartet auf Windows-CI" leer. Fehlt eines davon: `Status: blocked`, Grund ins Answer, Arbeit beenden.

## Ziel
`lol-companion.exe` ist die Dioxus-App, das native Overlay ist Standard, und die Tauri-Shell samt JS-UI ist entfernt.

## Lies zuerst
- `docs/OVERLAY_TESTS.md`, `docs/APP_TESTS.md` (jeder alte Test hat ein Gegenstück oder eine Begründung)
- `package.json`, `scripts/launch-latest.ps1`, `src-tauri/tauri.conf.json` (`bundle`), `.github/workflows/verify.yml`
- Dioxus-Doku zu `dx bundle` für Windows/NSIS (Quelle im Answer)

## Ändere/Erzeuge
- Entfernen: `src-tauri/`, `ui/*.js`, `ui/*.html`, `ui/tauri-types.d.ts`, `ui/tests/` (nach Schritt 2), `tools/oracle/` (Golden-Dateien bleiben)
- Verschieben: `ui/*.css` und `ui/assets/` nach `crates/companion-app/assets/`
- `crates/companion-app/Cargo.toml` (bin-Name `lol-companion`), `Dioxus.toml` (Bundle: NSIS, Icons, Kennung `dev.miche.lolcompanion`), `Cargo.toml`, `package.json`, `scripts/`, `.github/workflows/verify.yml`, `scripts/gates.sh`, `CHANGELOG.md`

## Schritte
1. Prüfe mit einem Skript, dass jeder Node-Testfall aus `ui/tests/*.test.mjs` in einer Zuordnungstabelle steht (Answers der Tickets, `docs/OVERLAY_TESTS.md`, `docs/APP_TESTS.md`). Fehlt einer: halte an und nenne ihn.
2. Friere die Golden-Dateien ein: sie sind ab jetzt die Referenz; `oracle:check` entfällt.
3. Entferne die Tauri-Shell und die JS-UI. Die Includes der App zeigen auf `crates/companion-app/assets/`.
4. Defaults: `overlayRenderer_v1` fehlt → `native`.
5. Paket: `dx bundle` erzeugt den NSIS-Installer mit beiden exe; `scripts/launch-latest.ps1` und `npm run live:build` bauen und legen nach `%OUT%` ab; `LOLCOMPANION_BUILD_NUMBER` wird weiter eingebettet. Die Produktversion hat danach genau eine Quelle, `crates/companion-app/Cargo.toml` (seit Ticket 48 gleich `src-tauri/Cargo.toml` und `tauri.conf.json`); Installer, Über-Anzeige und Update-Prüfung (`updates.rs`) lesen sie von dort.
6. CI: der Job `windows` baut und testet den Workspace; `native-smoke` fährt Selbsttest und CDP-Smoke; Playwright läuft nur noch als Projekt `next` (umbenannt zu `app`).
7. Vor Schritt 3: Übernimm den aus Ticket 39 zurückgestellten Hauptfenster-Fall `tests/preview/minimap-timers.spec.js` › „the settings entry opens and closes only Companion timer mode“ als Dioxus-Test der Timer-Karte (`crates/companion-app/src/settings/overlay/card.rs`) und trage ihn in `docs/OVERLAY_TESTS.md` ein.

## Orakel
`scripts/gates.sh all` grün; `grep -rn "tauri" --include=Cargo.toml .` findet nichts; das Skript aus Schritt 1 meldet 0 fehlende Fälle.

## Gates
`scripts/gates.sh all`

## Fertig, wenn
- Der Workspace enthält kein Tauri mehr; `cargo deny check` ist grün.
- Unter `## Answer`: „Offen bis Push: Installer-Build und Smoke auf Windows; Live-Abnahme im Spiel durch Michel".
- Commit `feat!: ship the dioxus app and native overlay, remove the tauri shell`.

## Grenzen
`native-overlay/` bleibt unberührt. Datenordner, Storage-Keys und SQLite-Schema bleiben, wie sie sind.

## Answer

**Blockiert.** Die Voraussetzung fehlt: „Michel hat die Phasen P0–P5 gepusht, die Windows-CI ist grün, und in `STATE.md` ist die Liste „Wartet auf Windows-CI" leer." Nichts davon ist erfüllt — `rewrite/p0-fundament` existiert nicht remote (nur `origin/main`, `origin/chore/ci-supply-chain-gates`, `origin/HEAD`), und die Windows-CI ist nie gelaufen. Drei Revisionen sind auseinanderzuhalten: `2064806` ist der Merge von Ticket 61, `c23d45b` die Revision, die als letzte alle sechs zentralen Gates durchlaufen hat (das Gesamt-Review der Runde 6 lief über `cfa33e0..c23d45b`), und gepusht würde der aktuelle Kopf von `rewrite/p0-fundament` — der Stand, auf dem dieser Answer sitzt.

- `STATE.md` › `## Wartet auf Windows-CI` hat **45 Zeilen** (04, 08, 09, 21, 23, 24, 27–39, 41–45, 48–62, 67, 69–71, 75, 76); die Tabelle ist damit nicht leer.
- `Blocked by: 39, 45, 61, 62` ist erfüllt: alle vier stehen auf `resolved`, 61 seit dem Merge `2064806`.
- Kein Schritt ausgeführt: weder `## Orakel` noch `## Gates` (`scripts/gates.sh all`) sind für den Cutover gelaufen (der Übergabestand ist der aktuelle Kopf von `rewrite/p0-fundament`: Doku-Commit `2c14f8a`, danach die Gate-Fixes `cfa33e0`/`651563d` und `c23d45b`; nicht dieser Schritt), keine Datei geändert; `src-tauri/`, `ui/*.js` und `tests/preview/` sind für den Cutover unberührt.
- Die Windows-CI startet nicht auf einem Branch-Push: `verify.yml` läuft auf Push nach `main` und auf Pull Requests gegen `main`. Michel erreicht sie also über einen PR von `rewrite/p0-fundament` gegen `main` (oder über einen Push nach `main`), ohne dass dieser Schritt etwas zusammenführt.
- Entblockt, sobald Michel `rewrite/p0-fundament` gepusht hat, die Windows-CI grün ist und die Tabelle leer ist; danach in dieser Reihenfolge 63 → 64 → 65 → 66.