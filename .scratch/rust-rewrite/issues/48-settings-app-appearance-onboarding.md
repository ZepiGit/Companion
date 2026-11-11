# 48 — Dioxus: Einstellungen › App und Darstellung, Onboarding
Status: ready
Blocked by: 47
Phase: P5
Type: task

## Ziel
Der Tab Einstellungen zeigt die Sub-Tabs „App" und „Darstellung" und den Erststart-Dialog mit demselben Verhalten wie die alte UI; zwei bisher tote Schalter funktionieren, und „Über" zeigt die echte Version.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`#tab-settings`, `#subtab-appear`, `#subtab-app`, `#settings-search`), `ui/settings.css`
- `ui/main.js` (`grep -n "settings-export\|settings-import\|check-game-config\|apply-borderless\|restore-config\|about-version\|layout-reset\|rec-region\|ui-lang\|settingsSubtab\|settings-search" ui/main.js`), `ui/theme.js`, `ui/onboarding.js`
- `docs/LIVE_SUITE.md:140-160` (unverdrahtete Schalter `auto-start`, `minimize-tray`)
- Tests: `ui/tests/game-config.test.mjs` (7), `onboarding.test.mjs` (8), `tests/preview/versions.spec.js`, Settings-Fälle in `preview.spec.js`

## Ändere/Erzeuge
- `crates/companion-app/src/settings/{mod,app,appearance,search,backup}.rs`, `src/onboarding.rs`, SSR-Tests
- `crates/companion-core/src/settings_model.rs` (pur: Suche/Filter, Backup-Modi), Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Sub-Tab-Leiste mit `settingsSubtab_v3`; Suche filtert Zeilen wie das JS.
2. **App:** Region (`recRegion_v1`, 13 Regionen), Sprache (`uiLang_v1`), Spielkonfiguration (`check_game_config`, `get_game_window_mode`, `set_borderless_windowed`, `restore_game_config` — jeder Schreibzugriff nur nach Klick, mit derselben Bestätigung wie heute), Backup (`export_settings`, `import_settings` mit `merge`/`replace`), Diagnoselog, Layout zurücksetzen (`liveLayout_v1`, `liveHidden_v1`).
3. **Über:** Version aus `CARGO_PKG_VERSION` plus Build-Nummer aus `LOLCOMPANION_BUILD_NUMBER` (falls gesetzt) statt eines festen Texts.
4. **Darstellung:** Animationen (`uiAnim_v1`), Autoscale (`uiAutoscale_v1`). Die Einstellungen des Haustiers folgen in Ticket 61.
5. **Tote Schalter:** „In den Tray minimieren" wird ein Pref `minimizeTray_v1` (Default aus), den die Desktop-Shell in Ticket 62 auswertet. „Mit Windows starten" wird ein Pref `autoStart_v1` (Default aus); der Schalter ist im Web-Build deaktiviert und bekommt in Ticket 62 seine Wirkung. Trage beide Keys in `contract.md` Abschnitt 4 und in `companion_core::prefs` ein.
6. Onboarding-Dialog nach `onboarding.js` (`onboarded_v1`).

## Orakel
Specs aus „Lies zuerst" im Paritäts-Manifest; SSR-Tests; Unit-Tests für Suche und Backup-Modi. Mutationsprobe am Backup-Modus.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für die 15 Node-Fälle; eingetragene Specs grün.
- Commit `feat(app): add settings (app, appearance) and onboarding`.

## Grenzen
`set_borderless_windowed` und `restore_game_config` bleiben nutzerausgelöst. Der Riot-API-Key wird nie exportiert.

## Answer
