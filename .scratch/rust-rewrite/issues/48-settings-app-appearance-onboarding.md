# 48 — Dioxus: Einstellungen › App und Darstellung, Onboarding
Status: resolved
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

**Ergebnis:** Der Tab Einstellungen steht in der Dioxus-App mit Suche, Sub-Tab-Leiste (`settingsSubtab_v3`, Migration aus v2/v1), Appearance, App und einem leeren Overlay-Rumpf (`#overlay-cards-host`, Inhalt in Ticket 49). Der Erststart-Dialog läuft. Die beiden toten Schalter sind Prefs, „Über" zeigt die echte Version. Alle Storage-Keys sind byte-gleich zur alten UI.

**Umfang**
- `companion-core::settings_model` (pur): Sub-Tab-Wahl samt Legacy-Migration und Tastenführung, Suchfilter (JS-`trim`/`toLowerCase`), Game-Config-Status als Schlüssel plus Werte (Sprachwechsel übersetzt neu ohne Command), `BusyGate`, Backup-Modi `merge`/`replace`, Export-Dateiname, Import-Argumente und Status, Fokusfalle und Sichtbarkeit des Dialogs, 13 Regionen, 5 Sprachen, Build-Label, Diagnoselog (Grenzen 8000/6000), Zusatztexte.
- `companion-core::prefs`: `minimizeTray_v1` und `autoStart_v1` (Default aus), `KEYS` 52 → 54, `PrefStore::entries()`. `contract.md` Abschnitt 4: Überschrift (54) und eine Zeile.
- `companion-app::settings::{mod, app, appearance, search, backup, game_config, log, hook}` und `onboarding.rs`. `game_config::run_action` ist ein async Ablauf über `Backend` und eine kleine `ConfigSurface`; `set_borderless_windowed` und `restore_game_config` laufen nur aus dem Klick des eigenen Buttons, der Restore fragt zuerst (Abbruch sendet nichts), Apply und Restore wiederholen den Status im Dialog wie heute. Export lädt über einen Download-Anker, Import liest die Datei über das Datei-Input; Standard ist `merge`, `replace` nur nach der Rückfrage. Der Riot-API-Key verlässt das Gerät nie (das Backend filtert ihn aus `export_settings`; die UI hat kein Feld dafür, SSR-Test pinnt das).
- „Über": `env!("CARGO_PKG_VERSION")` in `#about-version`, `option_env!("LOLCOMPANION_BUILD_NUMBER")` als eigenes `#about-build`, nur wenn gesetzt.
- Tote Schalter: `#auto-start` (im Web-Build `disabled`, Hinweistext) und `#minimize-tray` schreiben `autoStart_v1`/`minimizeTray_v1`; Wirkung in Ticket 62.
- Verdrahtung: `settings.css` im eingebetteten Stylesheet (Reihenfolge wie `index.html`), `SettingsTab` im Panel `#tab-settings`, `Onboarding` hinter dem Toast, `provide_diagnostic_log()` in `App`, `AppState::backend()` und `AppState::store_set` öffentlich.
- Test-Hook des Web-Builds: `window.AppStorage.getItem` (Spiegel des `PrefStore`), weil Specs den Global der alten UI lesen (Spec-Regel 6).

**Orakel**
- Golden `tests/golden/settings.json` aus dem laufenden JS (`tools/oracle/cases/settings.mjs`): 30 Game-Config-Fälle (der echte Klick-Handler aus `ui/main.js`, alle 5 Sprachen, Fehler, Burst mit geteiltem Busy-Zustand) und 21 Sub-Tab-Fälle (der echte Block aus `ui/main.js`). `oracle:check` Exit 0. Sub-Tab-Replay in `companion-core/tests/settings_model.rs`, Klick-Ablauf in `companion-app/tests/settings_game_config.rs` (Fake-`Backend`, Fake-Dialoge, ein Executor ohne neue Dependency).
- SSR: `companion-app/tests/settings_ssr.rs` (15 Tests: ids/Rollen/aria, gespeicherter Sub-Tab, Region/Sprache, Suchleiste, versteckte Karten, Kartentext = gerenderter Text in en/de/ko, About, Schalter, Autoscale-Schalter unter `?scale`-Override, Dialog, Region-Quelle, Sprachwechsel, Dialog erst nach Boot), `companion-app/tests/settings_backup.rs` (6 Tests, überholende Antworten).
- Playwright `tests/preview/next/settings.spec.js` (26 Specs, `"all"` im Manifest) und die alten Specs `champ-detail.spec.js › Erststart-Onboarding erscheint einmalig und merkt sich den Abschluss` und `versions.spec.js › Settings shows the version the running preview runtime serves (not a stale literal)` im Manifest. `scripts/gates.sh next`: 39 passed (vorher 11).
- Rot-vor-Grün: `prefs.rs`-Test und `settings_model.rs`-Test zuerst als Kompilierfehler (fehlende Keys/Modul), `settings_game_config.rs` als Kompilierfehler (fehlendes Modul `settings`); danach grün.

**Zuordnungstabelle: 15 Node-Fälle**

| Alter Fall | Neu |
|---|---|
| game-config 1: Status ist Live-Region, leer bis zur Nutzeraktion, Laden/Sprachwechsel ruft nichts auf | Golden `initial-status-is-empty-and-live`, `language-refresh-retranslates-the-stored-status`; `a_write_never_starts_without_its_click`; SSR `the_app_section_has_the_controls_of_the_old_markup` (role/aria-live, Buttons aktiv); Spec „game config: nothing writes before a click…" |
| game-config 2: Check mappt nur numerisch 0/1/2 | Core `window_mode_keys_accept_only_exact_numbers`; Golden `check-mode-{fullscreen,windowed,borderless,null,string-two,three,true,float-one}` |
| game-config 3: Modus erst nach explizitem `true` | Core `check_asks_the_window_mode_only_after_an_explicit_true`; Golden `check-config-missing`, `check-non-boolean-{string,null,number}`, `check-first-command-rejects`, `check-mode-command-rejects` |
| game-config 4: Apply nur auf Klick, true/false/anderes/Fehler, Alert spiegelt Status | Core `apply_maps_true_false_and_everything_else`; Golden `apply-{true,false,null,rejects}`; Spec „game config: nothing writes…" (Alert) |
| game-config 5: Restore bestätigt, Abbruch sendet nichts | Golden `restore-{confirmed,cancelled,rejects}`; `restore_asks_before_it_takes_the_gate_and_cancel_sends_nothing`; Specs „nothing writes…" (Abbruch) und „a confirmed restore runs once…" |
| game-config 6: ein geteilter Busy-Zustand für alle drei Buttons | Core `busy_gate_admits_one_action_at_a_time`; Golden `busy-serializes-a-click-burst`, `busy-burst-with-restore-first` (Zustand beim ersten Command und danach); Spec „a confirmed restore…" (Buttons wieder frei) |
| game-config 7: Sprachwechsel übersetzt den Status neu (en/de/es/ko/fr) ohne Command | Golden `language-refresh-retranslates-the-stored-status`, `apply-applied-in-{en,de,fr,ko,es}`; Core `config_status_texts_and_tones` |
| onboarding 1: einmalig (`onboarded_v1`) | Core `onboarding_shows_once_after_boot`; SSR `the_dialog_stays_closed_until_the_storage_snapshot_arrived`; Spec „a stored onboarded_v1 never shows the dialog"; Manifest-Eintrag `champ-detail.spec.js` |
| onboarding 2: Skip setzt Flag, Overlay weg | Spec „Escape and Skip close it for good…"; Core `onboarding_visible` (dismissed) |
| onboarding 3: Done setzt Flag, Overlay weg | Manifest-Eintrag `champ-detail.spec.js` (Erststart-Onboarding…); Spec „shows once with a trapped focus…" |
| onboarding 4: Escape schließt | Spec „Escape and Skip close it for good…" |
| onboarding 5: Fokus außerhalb wird beim Tab zurückgeholt | Core `focus_trap_keeps_tab_inside_the_dialog` (aktiver Stopp `None`), `trap_key_closes_on_escape_and_steers_tab_from_wherever_the_focus_is`; Specs „focus that slipped behind the dialog…", „focus on a rail tab / a titlebar button behind the dialog is pulled back on Tab", „Escape closes the dialog while the focus sits on …", „a click on a titlebar surface that holds no focus…", „a digit on Done routes the rail like the old UI…" |
| onboarding 6: Wrap Shift+Tab/Tab | Core `focus_trap_keeps_tab_inside_the_dialog`; Spec „shows once with a trapped focus…" |
| onboarding 7: beide Selects `aria-labelledby` auf vorhandene Titel-ids | SSR `the_onboarding_dialog_is_a_modal_with_two_labelled_selects_and_two_exits` |
| onboarding 8: Sprachwechsel zieht die Region-Labels nach | SSR `the_onboarding_region_choices_are_the_settings_regions_in_one_source` (eine Quelle `REGIONS`, die Labels sind in der alten UI reine Texte ohne i18n); Spec „a language change inside the dialog retranslates it…" |

**Zuordnung: Settings-Fälle der Playwright-Specs**

| Alter Fall | Neu |
|---|---|
| `versions.spec.js › Settings shows the version the running preview runtime serves` | im Manifest, grün (Crate-Version 0.2.0 wie der Mock); dazu SSR `the_about_card_shows_the_real_version_and_an_optional_build_number` und Spec „About shows a real version and no stale text or build label" |
| `versions.spec.js` (2 weitere Fälle) | schon im Manifest, laufen grün |
| `preview.spec.js › Settings exposes only supported controls and an authoritative version` | nicht im Manifest: er verlangt `#auto-start`/`#minimize-tray` = 0, das Ticket macht beide zu Prefs-Schaltern. Ersatz: SSR `the_desktop_switches_default_off_and_the_start_switch_is_disabled_on_the_web`, Spec „the desktop switches are stored prefs…", Spec „About shows a real version…" (kein „Build 146+") |
| `preview.spec.js › Terminal is the fixed design and autoscale toggles from Settings` | Spec gleichen Namens in `next/settings.spec.js` (ohne die Overlay-/Loadscreen-Routen, die es im Dioxus-Build nicht gibt) |
| `preview.spec.js › every main tab activates…` (Settings-Teil: Overlay-Karten), `rec-act-overlay`/`live-act-overlay`, `Overlay opacity slider` | Ticket 49 |
| `preview.spec.js › companion crawler … settings card` | Ticket 61 |
| `preview.spec.js › every control-panel scenario boots…` (Szenario `onboarding`) | Spec „shows once with a trapped focus…" |
| `preview.spec.js › unknown preview scenarios…`, die beiden `main navigation fits…` | schon im Manifest, laufen grün |
| `champ-detail.spec.js › Erststart-Onboarding erscheint einmalig und merkt sich den Abschluss` | im Manifest (`champ-detail.spec.js`), grün |

**Mutationsproben (jede danach zurückgesetzt, Byte-Vergleich der Datei)**
- Backup-Modus: `import_mode` vertauscht → `import_mode_is_merge_unless_the_replace_prompt_is_confirmed` und `import_arguments_use_the_wire_names` rot; Wire-Schreibweise `replace` → `overwrite`: dieselben zwei rot; in der UI `import_mode(!browser_confirm(..))` → Spec „backup: export downloads…" rot (`Expected: "merge", Received: "replace"`), nach Rückbau grün.
- `prefs.rs`: `autoStart_v1` → `autostart_v1` → `desktop_shell_switches_are_off_until_written` und `every_contract_key_exists_exactly_once` rot.
- Sub-Tab: v2-Migration, Auto-Repeat-Prüfung entfernt, End → Home: je `subtab_selection_reproduces_the_main_js_golden` rot.
- Suche: Kleinschreibung entfernt, JS-`trim` durch `trim()` ersetzt; Fensterodus 2 → windowed; `check_step` true/false vertauscht; `apply_status` true/false vertauscht; `BusyGate` lässt immer ein; `focus_trap` Wrap-Bedingung; `onboarding_visible` ohne `dismissed`; Export-Datum 10 → 8 Zeichen; Log-Grenze 8000 → 8001 (zuerst grün: Lücke, Test um den Fall „ein Zeichen über der Grenze" ergänzt, danach rot); Region-Label; deutscher Zusatztext: je der passende Test rot.
- Ablauf `run_action`: Restore ohne Rückfrage → `restore_asks_before_it_takes_the_gate…` und Golden rot; Gate nie genommen → Golden rot; Apply ruft den Check → Golden rot.

**Gates (alle Exit 0, im Worktree):** `scripts/gates.sh rust` (563 Tests, davon core `settings_model` 25, `prefs` 6; app `settings_ssr` 15, `settings_game_config` 3, `settings_backup` 6), `win`, `next` (39 passed), `js` (720/720 plus `oracle:check` inkl. `golden/settings.json ok (51 cases)`).

**Abweichungen**
1. Die Crate `companion-app` trägt jetzt die Produktversion 0.2.0 (wie `src-tauri`), damit `#about-version` sie zeigt; die App ist das Hauptfenster des Produkts. Der Spec-Ersatz, der die Version aus `Cargo.toml` las, ist durch den registrierten `versions.spec.js`-Fall überflüssig und entfällt; der SSR-Test gegen `CARGO_PKG_VERSION` bleibt (er pinnt, dass kein Literal gerendert wird).
2. Neue Texte (Karte „Start & Tray", 5 Texte in en/de/es/ko, fr als Baguette) stehen in `settings_model::extra_text`, weil der i18n-Katalog aus `ui/i18n.js` exportiert wird (`oracle:check` pinnt ihn) und `ui/*.js` tabu ist. Beim Cutover (Ticket 63) wandern sie in den Katalog.
3. Weitere Dateien: `settings/{game_config,log,hook}.rs`, `settings_ssr.rs`, `settings_game_config.rs`, `settings_backup.rs`, `next/settings.spec.js`, `tools/oracle/cases/settings.mjs` und das Golden; Eingriffe in `app.rs`, `router.rs`, `lib.rs`, `theme.rs` (`ScaleOverride`), `state.rs` (zwei Sichtbarkeiten), `prefs.rs` (`entries()`), `next-parity.json` in eigenen Zeilenblöcken.
4. Layout zurücksetzen entfernt `liveLayout_v1`/`liveHidden_v1` und protokolliert, zeigt aber statt des Toasts mit Undo eine Statuszeile `#layout-reset-status` (Toast samt Undo gehört zur Dashboard-Fläche, Ticket 55).
5. Der `?scale`-Override wird einmal je Seitenaufruf gelesen (`theme::ScaleOverride`, nicht mehr je Anwendung des Themes); die alte UI liest ihn je Aufruf, die Query ändert sich zur Laufzeit aber nicht. Bis die Seite geantwortet hat, wendet das Theme nichts an.
6. Die Fokusfalle ist zweistufig statt eines einzelnen Dokument-Listeners: jeder Stopp behandelt seine Tasten selbst, der Shell-Root fängt Tab und Escape aller anderen Foki im Baum (Overlay, Rail, Titelleiste) und läuft in beiden Renderern; im Browser hängt zusätzlich ein Dokument-Listener, der Tasten ohne fokussiertes Element nimmt. Das Overlay trägt `tabindex="-1"`, ein Attribut mehr als in der alten UI. Ziffern auf den Dialogbuttons routen die Rail wie in der alten UI, denn `tab-router.js` kennt den Dialog nicht (an der alten UI geprüft: Ziffer 2 auf „Done" wählt und fokussiert den Tab, Tab holt den Fokus zurück, Escape schließt).
7. Diagnoselog: die Anbieter-Maskierung von `providerDiagnosticText` (`ui/dom.js`) ist nicht portiert; bisher schreibt nur diese Fläche ins Log. Die Kürzung zählt wie die alte UI UTF-16-Einheiten.
8. Die Unterleiste folgt dem Store (abgeleitet), also auch einer fremden Änderung von `settingsSubtab_v3`; die Migration schreibt `settingsSubtab_v3` nach dem Boot wie `selectSubtab`.

**Offen bis Push:** Auf Windows (WebView2) prüfen: `window.confirm`/`alert` über `document::eval` (Restore-Rückfrage, Import-Rückfrage, Dialoge nach Apply/Restore), der Blob-Download des Exports, `input[type=file].click()` des Imports, dass die Fokusfalle im Desktop-Renderer hält (dort fängt nur der Shell-Root; Tasten ohne fokussiertes Element erreichen keinen Handler, weil der Dokument-Listener ein Browser-Bauteil ist), und dass `FormData::files()` samt `read_string()` die Import-Datei im Desktop-Renderer liefert. Bis das Desktop-Backend (Ticket 44/62) den `StubBackend` ersetzt, enden Check, Apply, Restore, Export und Import dort im Fehlerzustand. `autoStart_v1`/`minimizeTray_v1` haben noch keine Wirkung (Ticket 62).

### Nachbesserung (Review)
- Befund 1 (Backup, major): Export und Import laufen als `backup::export`/`backup::import` über `BackupSurface` und `PickedFile`; jede Aktion zieht eine Nummer aus `companion_core::sequence`, nur die jüngste schreibt `#settings-backup-status`. Die Datei kommt aus dem eigenen Change-Ereignis (`FormData::files()`), der veränderliche Slot `window.__companionImportFile` entfällt; die bestätigte Schreiboperation und der Download laufen genau einmal, auch wenn die Antwort veraltet ist (nur der Status entfällt). Test `settings_backup.rs` (6, u. a. überholende Antwort, ältere Antwort bei noch offener neuerer, späte Fehlermeldung, langsamer Export mit schnellem Import) plus Spec „backup: a slow earlier import neither overwrites…"; Mutationsproben: Guard im Import entfernt → 3 Tests rot und die Spec rot, im Export → 1 Test rot, veraltete Antwort löst den Schreibbefehl erneut aus → 3 Tests rot, Download bei veraltetem Export übersprungen → 1 Test rot.
- Befund 2 (Fokusfalle, major): Tab und Escape gehören dem Dialog von jedem Fokus aus (Shell-Root für den Baum, Dokument-Listener im Browser; Entscheidung in `settings_model::trap_key`); Ziffern laufen wie in der alten UI an die Seiten-Shortcuts weiter. Specs: Fokus auf Rail-Tab und auf Titelleistenbutton, dann Tab/Shift+Tab und Escape; Klick auf eine Titelleistenfläche ohne Fokusziel; Ziffer auf „Done" mit anschließendem Tab/Escape (vorher 6 Specs rot). Mutationsproben: Dokument-Listener entfernt → nur die Spec „click on a titlebar surface…" rot (Rail und Titelleiste bleiben durch den Shell-Root grün); `trap_key`: Escape ignoriert, Ziffer verschluckt, Tab außerhalb nativ → je `trap_key_closes_on_escape_and_steers_tab_from_wherever_the_focus_is` rot.
- Befund 3 (Autoscale, major): Schalter und Theme lesen denselben effektiven Wert (`?scale`-Override vor gespeichertem Wert, `theme::ScaleOverride`); SSR `the_autoscale_switch_follows_the_effective_value_not_the_stored_one` (beide Override-Richtungen gegen das entgegenstehende Pref, dazu ohne Override) und Spec „a ?scale override moves the autoscale switch and the shell to the same value"; Mutationsprobe: Schalter mit `None` statt Override → SSR-Test und Spec rot.
- Befund 4 (Log-Kürzung, minor): `push_log_line` zählt und kürzt in UTF-16-Einheiten (8000 → 6000), ein halbes Surrogatpaar erscheint wie im DOM als U+FFFD (eine Einheit); Tests `diagnostic_log_counts_and_cuts_in_utf16_units` und `diagnostic_log_shows_a_halved_pair_as_the_replacement_character` (Nicht-BMP-Grenzfälle, vorher rot); Mutationsproben: Zählen nach Zeichen, Kürzen nach Zeichen, eine Einheit zu wenig → je beide neuen Tests rot.
- Befund 5 (Version): `crates/companion-app/Cargo.toml` und `Cargo.lock` auf 0.2.0; `versions.spec.js › Settings shows the version the running preview runtime serves (not a stale literal)` steht im Paritäts-Manifest und läuft grün; der Spec-Ersatz mit dem `Cargo.toml`-Lesen entfällt (Abweichung 1); Mutationsprobe: Version 0.1.0 → der Manifest-Fall rot.

#### Runde 2
- Befund (Fokusfalle im Desktop-Renderer, blocker): die Fokusfalle ist jetzt ein einziger Dokument-Listener über `document::eval` mit Nachrichtenkanal (`onboarding::run_trap_bridge`), im Browser und im Desktop-Webview gleich; das Skript hebt Tab synchron auf (Fokus außerhalb der Stopps, Shift+Tab am ersten, Tab am letzten Stopp), Escape und Fokusziel entscheidet `settings_model::trap_key` in Rust, `use_drop` entfernt den Listener beim Schließen; `DocumentTrap` und die Baum-Handler (`outside_keydown`, `onkeydown` an Stopps und Shell-Root) entfallen. Tests: 6 Lib-Tests in `onboarding.rs`, Specs „the document listener cancels Tab exactly where the dialog steers it" (Tabelle gegen `trap_key`) und „closing the dialog takes the document listener away"; Mutationsproben: Brücke nicht installiert → 10 Specs rot, Tab nur asynchron aufgehoben → 7 Specs und `the_script_cancels_tab_where_the_rust_rule_steers_it` rot, Listener beim Schließen nicht entfernt → die Release-Spec rot.

#### Runde 3
- Befund (Tab-Fokus asynchron, major): das Skript setzt den Tab-Fokus selbst im Keydown (Regel von `settings_model::focus_trap` gespiegelt, Stopps aus `STOPS`) und meldet nur noch Escape an Rust (`asks_to_close`); neue Specs „two Tab from the last stop typed back to back…" und das Shift+Tab-Pendant (zwei Tabs in einem `page.evaluate`), die Matrix prüft jetzt auch den Fokus beim Rücksprung des Keydowns; Mutationsprobe: Fokus wieder in Rust setzen → 3 Specs rot (Matrix und beide Doppel-Tab-Specs).

#### Runde 4
- Befund (zweite Tab-Regel, major): das Skript trägt keine eigene Regel mehr, `onboarding::trap_table` erzeugt aus `settings_model::focus_trap` die Entscheidungstabelle (jede Fokusposition × Tab/Shift+Tab → Ziel-Index oder nativ), sie steht im Skript und als `data-focus-trap` am Overlay; Unit-Tests vergleichen die eingesetzte Tabelle für alle Eingaben (und Ringe von 0 bis 6 Stopps) mit `focus_trap`, die Playwright-Matrix liest ihre Erwartung aus dem Attribut; Mutationsproben: Rust-Regel geändert → Skript und Spec folgen, nur die Kerntests zur Regel rot; Skript-Tabelle verfälscht → Unit-Tests und Spec rot.

CHANGELOG-Zeile: - **Einstellungen und Onboarding in der Dioxus-App (Ticket 48):** der Tab Einstellungen zeigt Suche, Sub-Tab-Leiste (`settingsSubtab_v3` mit Migration) sowie die Bereiche App (Region, Sprache, Spielkonfiguration nur nach Klick und mit derselben Rückfrage, Backup mit `merge`/`replace`, Über mit echter Version und optionaler Build-Nummer, Diagnoselog, Layout zurücksetzen) und Darstellung (Animationen, Autoscale); der Erststart-Dialog hält den Fokus und setzt `onboarded_v1`; „In den Tray minimieren" und „Mit Windows starten" sind jetzt die Prefs `minimizeTray_v1`/`autoStart_v1` (Default aus, Wirkung in der Desktop-Shell). Neu `companion-core::settings_model` (Suche, Backup-Modi, Status- und Fokuslogik) mit Golden `settings.json` (51 Fälle aus dem laufenden JS). Warum: die Einstellungen sind der erste Dioxus-Bereich mit Schreibzugriffen auf Spielkonfiguration und Storage. Backup-Abläufe tragen eine Sequenznummer (nur die jüngste Antwort schreibt den Status, jede Aktion behält ihre Datei), Tab und Escape des Dialogs gelten von jedem Fokus aus, der Autoscale-Schalter folgt dem wirksamen Wert samt `?scale`-Override, das Diagnoselog kürzt in UTF-16-Einheiten, und die App-Crate trägt die Produktversion 0.2.0. Gates: `rust`, `win`, `next` (39 Specs, 28 neu), `js` je Exit 0; Mutationsproben am Backup-Modus, an der Sequenzsicherung, der Fokusfalle und an jedem neuen Kerntest rot.
