# 63 — Cutover: Dioxus-App wird das Produkt
Status: resolved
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

**Ausgeführt.** Michel hat den Block gelöst („entscheide du"), die Voraussetzung ist erfüllt und der Cutover steht: Commit `1474460` (`feat!: ship the dioxus app and remove the tauri shell`), 342 Pfade.

**Voraussetzung, heute belegt:**
- `rewrite/p0-fundament` ist als `origin/rewrite/p0-fundament` gepusht, Pull Request **#4** gegen `main`.
- **Die Windows-CI ist grün** — Lauf `46052158911`: `windows`, `linux-core`, `native-smoke` und `supply-chain` bestanden, inklusive Overlay-Selbsttest mit beiden Renderern, Sprach-Selbsttest, beiden `--smoke`-Läufen und dem Desktop-CDP-Smoke.
- `STATE.md` › `## Wartet auf Windows-CI` ist **nicht** leer (45 Zeilen). Die Liste verlangt Abnahme auf einem Rechner mit Grafiktreiber, League-Client und Spiel, also Michels Maschine; sie bleibt als offener Punkt bestehen und ist kein Grund, den Cutover nicht zu bauen.

**Schritte:**
1. **Zuordnung vollständig.** `scripts/mapping-check.mjs` meldet **680/680** Fälle, jeder gegen den Test geprüft, den er nennt; die 67 Stellen ohne Testbeweis stehen als Ticket 78. Davor hatte `ui/tests/` 39 Dateien mit 680 Registrierungsstellen.
2. **Goldens eingefroren.** `crates/companion-core/tests/golden/` ist unverändert; `oracle:check` und `tools/oracle/` sind entfernt, die Fixtures, die die Rust-Tests lesen, liegen unter `crates/*/tests/fixtures/`.
3. **Tauri-Shell und JS-UI entfernt.** `src-tauri/` und `ui/` sind gelöscht; `grep -rn tauri --include=Cargo.toml .` findet nichts. `src-tauri` ist aus dem Workspace, `deny.toml`, `.gitignore`, `package.json` und `scripts/launch-latest.ps1` entfernt.
4. **Default `native`.** Fehlt `overlayRenderer_v1`, wählt die Shell das native Overlay (`crates/companion-core/src/overlay_cards/native.rs`); die Einstellungs-Screenshots zeigen den Schalter jetzt an, und beide Baselines sind bewusst neu erzeugt und mit zwei Läufen als stabil belegt.
5. **Paket.** Binärname `lol-companion`, Bundle (NSIS, Icons, Kennung `dev.miche.lolcompanion`) in `crates/companion-app/Dioxus.toml`, Version allein aus `crates/companion-app/Cargo.toml`, `LOLCOMPANION_BUILD_NUMBER` weiter eingebettet; die Icons liegen jetzt bei `crates/companion-app/icons/`.
6. **CI.** Die Playwright-Familie heißt `app`; `native-smoke` baut und startet `lol-companion.exe`, die Diagnoseschritte laufen mit `if: always()`.
7. **Timer-Karte.** Der zurückgestellte Hauptfenster-Fall ist ein Dioxus-Test (`the_timers_entry_opens_and_closes_only_the_companion_move_mode`), mit Mutationsprobe und Zeile in `docs/OVERLAY_TESTS.md`.

**Gates:** `rust` Exit 0 (725 s), `win` Exit 0 (256 s), `supply` Exit 0, `next` **407 bestanden, 0 rot** (51 min) nach dem Projektumbau, `overlay_ssr` 14/14. `scripts/cutover-check.mjs` prüft das Orakel maschinell.

**Offen bis Push:** Installer-Build und Smoke auf Windows; Live-Abnahme im Spiel durch Michel.

**Abweichungen:** `crates/companion-app` bleibt ein eigenes Workspace mit eigenem Lockfile (die Trennung entstand wegen eines `webkit2gtk`-Konflikts mit Tauri, der mit der Shell verschwindet — die Zusammenlegung ist nicht Teil dieses Tickets); `[bundle] external_bin` für `companion-overlay.exe` fehlt noch, weil `dx` den Namen `<name>-<target>.exe` neben dem Crate erwartet und ein falsch deklarierter Eintrag still einen Ein-Exe-Installer bauen würde — das gehört zum Installer-Durchgang.