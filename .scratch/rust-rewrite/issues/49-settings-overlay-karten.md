# 49 — Dioxus: Einstellungen › Overlay (12 Karten)
Status: resolved
Blocked by: 48
Phase: P5
Type: task

## Ziel
Der Sub-Tab „Overlay" zeigt die elf schaltbaren Karten und die Vollbild-Infokarte mit Vorschaugrafiken, Hold-Tasten, Opacity, Move-Mode und Kalibrierung wie `overlay-cards.js`.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/overlay-cards.js` (ganz: `CardDefs`, `illustration()`, Hold-Zeilen, Disclosures), `ui/overlay-cards.css`, `ui/overlay-control.js`
- `ui/main.js` (`grep -n "OverlayCards\|detect_jungle_tracker_calibration\|minimapCalibration" ui/main.js`), `docs/research/overlays/2026-10-19/PREVIEW-DESIGN.md`
- Tests: `overlay-cards.test.mjs` (34), `settings-previews.test.mjs` (10), `tests/preview/settings-previews.spec.js`, `fullscreen-card.spec.js`, `overlay-control.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/overlay_cards.rs` (pur: Karten-Registry, Hold-Zeilen, Legenden; Golden-Fälle), `tools/oracle/cases/overlay_cards.mjs`
- `crates/companion-app/src/settings/overlay/{mod,card,illustration,hold,calibration}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Registry in core: die Karten mit Schalter-Key, Hold-Panel, Disclosure-Text, Vorschau-Typ; Zahlen laut Changelog Build 34/35: 11 CardDefs, 12 Gridkinder, 8 Hold-Zeilen, 11 Disclosures — ein Test hält diese Zahlen fest.
2. Vorschau-SVGs als RSX: je Knoten genau eine `preview-`-Klasse, keine Inline-Farben, `aria-hidden`, `focusable="false"`, Kopf mit Anker-Label und „SAMPLE".
3. Master-Schalter (`set_overlay_control`, Event `overlay-control`, Revisionsregel), Opacity (`overlayOpacity_v1`), Hold-Tasten (`overlayHold_v1`, `set_monitored_keys`), Move-Mode (`set_overlay_move_mode`, `preview_overlay`, Event `move-mode`), Loadscreen-Schalter (vier Commands), Relikt-Tracker, Jungle-Tracker-Config, Augment-Overlay, Kalibrierung (`detect_jungle_tracker_calibration`).
4. Neuer Schalter „Natives Overlay": schreibt `overlayRenderer_v1` (`webview`/`native`).
5. Vollbild-Karte mit den drei Spielkonfig-Knöpfen.

## Orakel
Die drei Specs im Paritäts-Manifest; Golden-Fälle für die Registry; SSR-Tests je Kartentyp. Mutationsprobe an der Zahl der Hold-Zeilen.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 44 Node-Fälle; die drei Specs grün (Screenshot-Baselines für `next` bewusst erzeugt und per zweitem Lauf stabil).
- Commit `feat(app): add the overlay settings cards`.

## Grenzen
Die Vorschauen zeigen nur, was das Overlay kann (Changelog Build 35, „Ehrlichkeit").

## Answer

**Ergebnis:** Der Sub-Tab „Overlay" der Dioxus-App zeigt die globalen Steuerungen (Master, Vorschau, Move-Mode, Deckkraft, Item-Modus, Checkliste, Hotkeys, neuer Schalter „Natives Overlay"), die elf schaltbaren Karten und die Vollbild-Infokarte mit allen zwölf Vorschau-SVGs als RSX. Alle Ketten (Master, Aktionen, Storage-Schalter, Augment-Übergabe, Relikt, Jungle-Tracker, Loadscreen, Hold-Zeilen, Hotkeys, Kalibrierung) laufen als async Abläufe mit Sequenznummern über das `Backend` und die globale FIFO-Schreibwarteschlange. Alle Storage-Keys sind byte-gleich zur alten UI, neu ist nur `overlayRenderer_v1` (`webview`/`native`, Standard `webview`).

**Hinweis zur Zahl der Node-Fälle:** Das Ticket nennt 44 (34 + 10). Die echten Zahlen sind 31 Fälle in `ui/tests/overlay-cards.test.mjs` und 9 in `ui/tests/settings-previews.test.mjs`, zusammen 40. Die Tabelle unten deckt alle 40 ab.

**Umfang**
- `companion-core::overlay_cards` (pur, 11 Untermodule): `registry` (11 `CARDS`, 8 `HOLD_ROWS`, 8 `OVERLAY_PANELS`, Vollbildkarte, Tasten- und Moduslisten), `illustration` (die zwölf Vorschauen als Formenlisten), `card` (Schalter-Zustandsmaschine, Statustexte), `control` (Master-/Aktions-/Move-Zustand über `OverlayControl` mit Revisionsregel), `relic`, `loadscreen` (Schalter, Live-Schalter, Kalibrierfelder), `hold` (Hold-Dokument, Hotkeys, überwachte Tasten, `MonitorSync`), `jungle` (Controller, Vorschlags-Validierung, Merge, Tracker-Einstellungen), `preflight`, `native`, `model` (`OverlayModel`: Bindung, Storage-Änderungen, Augment-Übergabe, Checkliste, Kartentexte für die Suche). `prefs.rs`: `overlayRenderer_v1`, `KEYS` 54 → 55, `WriteTicket::key()`. `contract.md`: Storage-Keys (55). `settings_model.rs`: drei Zusatztexte des nativen Schalters.
- `companion-app::settings::overlay::{mod,runtime,events,host,card,illustration,hold,globals,fullscreen,calibration,web_hooks}`: Komponenten und Ketten. `runtime` läuft gegen den Trait `OverlayHost` (echte Umsetzung `AppHost`, Fakes in den Tests). `state.rs`: `OverlayHandle`, Settle-Haken für Storage-Änderungen, `flush()`, Live-/`overlay-control`-/`relic-timers`-Ereignisse. `write_queue.rs`: `WriteQueue::settled()` (wartet auf alle bis dahin ausgegebenen Schreibvorgänge). `app.rs`: `loading-view.css`, `jungle-tracker.css`, `overlay-cards.css` im eingebetteten Stylesheet.
- Tastenbehandlung nur über die `document::eval`-Brücke; Vorschau-SVGs: je Knoten genau eine `preview-`-Klasse, keine Inline-Farben, `aria-hidden`, `focusable="false"`; Kopf mit Anker-Label und „SAMPLE".
- Web-Test-Haken (nur wasm): `window.I18N` (`t`, `setLang`, `getLang` mit derselben Sprachprüfung wie `I18N.getLang()`), `window.log`, `LolData.OVERLAY_PANELS`, `OverlayCards.list/refresh`, `jungleTracker.get`.
- `tools/preview/mock-bootstrap.js`: `storage_set`/`storage_remove` beachten `setCommandDelay` (für die Spec „a switch locks while its write runs").

**Orakel**
- Golden `crates/companion-core/tests/golden/overlay_cards.json` (255 Fälle) aus dem laufenden JS (`tools/oracle/cases/overlay_cards.mjs` + `_overlay_cards_env.mjs`: echtes `ui/index.html`, echte `overlay-cards.js`, `jungle-tracker.js`, `loading-view.js`, `overlay-control.js` in jsdom, DOM-Bäume als kanonische Zeilen). Gruppen: `registry/*`, `illustration/*` (12), `tree/{unbound,bound}`, `texts/{unbound,bound}/{en,de,es,ko,fr}`, `record/*`, `controls/*`, `relic/*`, `loadscreen/*`, `monitor/*`, `hold/*`, `hotkeys/*`, `preflight/*`, `jungle/*`, `calibration/*`. `oracle:check` Exit 0, deterministisch.
- Core: `companion-core/tests/overlay_cards.rs` (25 Tests) und 9 Unit-Tests in `overlay_cards/model.rs` (Storage-Änderung je Karte, abgefragte Tasten, Hotkey-Zeile, Augment-Watch und -Übergabe, Checkliste bei busy/Fehler, unbekannte Karten, Detail-Schreibvorgang, Tastenliste einmal pro Änderung).
- App: `companion-app/tests/overlay_ssr.rs` (11 Tests: unbound/bound DOM-Baum gleich dem Golden, Texte in 5 Sprachen, gespeicherte Zustände, busy/failed, Master-Zustand, Relikt/Jungler, Suche, Vollbildkarte, Illustrations-Klassen) und `companion-app/tests/overlay_chains.rs` (19 Tests: Golden-Replays von `controls/*` und `loadscreen/*` durch die echten Ketten plus Stale-Antworten, Augment, Hold, Hotkeys, Tastenliste, nativer Schalter, Jungle, Kalibrierung). `state.rs` 3 und `write_queue.rs` 5 neue Unit-Tests.
- Playwright `tests/preview/next/overlay.spec.js` (11 Specs, `"all"` im Manifest). Manifest `tests/preview/next-parity.json` nur erweitert: `settings-previews.spec.js` (10, alle), `fullscreen-card.spec.js` (4, alle), `overlay-control.spec.js` (3 von 6: „failed master persistence restores its authoritative check state and exposes the error", „off invalidates a delayed preview_overlay response", „off invalidates a delayed set_overlay_move_mode response"), `next/overlay.spec.js` (alle). Screenshot-Baselines `tests/preview/settings-previews.spec.js-snapshots/settings-graphics-{1080,1568}-next-settings-previews-spec-js-linux.png` bewusst mit `--update-snapshots` erzeugt und in einem zweiten Lauf unverändert.

**Rot-vor-Grün (Exit 101 jeweils vor der Umsetzung)**
- Core: `cannot find overlay_cards in companion_core` (`tests/overlay_cards.rs:16:21`).
- Karten-Replay: `unresolved import overlay_cards::card`; Native-Test: `unresolved import overlay_cards::native`.
- Prefs: `every_contract_key_exists_exactly_once` (`tests/prefs.rs:232`) rot, solange `overlayRenderer_v1` im Vertrag, aber nicht in `KEYS` stand.
- Warteschlange: `E0599: no method named settled` (`write_queue.rs`-Test).
- Die Core-Unit-Tests von `model.rs` und die App-Tests entstanden gegen bereits laufende Zustandsmaschinen; ihre Wirksamkeit belegen die Mutationsproben.

**Mutationsproben (jede danach zurückgesetzt, Byte-Vergleich gegen die gesicherte Datei)**
- Zahl der Hold-Zeilen: letzte Zeile (`jungle-route`) aus `HOLD_ROWS` entfernt, Länge 8 → 7: 5 Tests rot (`the_registry_counts_are_pinned` `left: 7, right: 8`, `the_registry_reproduces_the_js_golden` „hold rows", `the_keys_handed_to_the_backend_at_the_binding…`, `the_card_texts_…`, `a_hold_row_change_writes_the_document_like_the_js`).
- Ein Schalter-Key: `skills_v1` → `skills_v2` in der Registry: zuerst nur `the_preflight_reproduces_the_js_golden` rot. Lücke: Der Registry-Golden trägt die Storage-Keys nicht. Ergänzt: `every_storage_card_owns_the_key_the_old_page_writes`; danach rot: dieser Test und der Preflight-Test.
- Revisionsregel von `overlay_control.rs` (`<=` → `<`): `overlay_control_reproduces_the_js_golden` (`tests/profile.rs`) rot, aber kein Test dieses Tickets. Lücke: Der Master-Golden hatte keinen Fall mit gleicher Revision. Ergänzt: Orakel-Fall `controls/master-event-same-revision-is-dropped` (Golden neu erzeugt, 227 → 228 Fälle); danach rot: `the_master_and_action_machine_reproduces_the_js_golden`.

**Zuordnung: 31 Fälle `overlay-cards.test.mjs`**

| Alter Fall | Neu |
|---|---|
| 1 Fünf-Methoden-API mountet elf Karten ohne Nebenwirkung, keine Alt-Hosts | Golden `registry/definitions`, `tree/unbound`; Core `the_registry_reproduces_the_js_golden`, `the_registry_counts_are_pinned` (11/12/8/11); SSR `the_unbound_panel_renders_the_tree_of_the_old_page` |
| 2 Vollbild ist eine Info-Karte, nie Modul/Hold/Disclosure | Registry-Golden (`fullscreen`, `gridOrder`); SSR `the_fullscreen_card_is_information_only_and_its_buttons_wait_for_the_binding`; Spec `fullscreen-card.spec.js` |
| 3 Vollbild passiv inert, nur Button-Aktivierung löst die Aktion aus | SSR Vollbild-Test; Spec `fullscreen-card.spec.js` (Klick ruft genau den Command) |
| 4 Vollbild-Proxys spiegeln nur sicheren Status/Disabled, Prüfung beim Klick | Texte-Golden (`config_status` im Vollbildtext); `ConfigGate` aus Ticket 48; Spec `fullscreen-card.spec.js` |
| 5 Rebind: ein Listener je Proxy, ein Observer, pagehide trennt | entfällt: Dioxus hat keine Listener/Observer und kein Rebind, der Zustand lebt im `ConfigGate`-Kontext; Verhalten durch `fullscreen-card.spec.js` |
| 6 Vollbild-Texte in en/de/es/ko/fr ohne Knoten- oder Fokusverlust | Golden `texts/*/{en,de,es,ko,fr}`; SSR `every_card_says_what_the_old_page_says_in_every_language`; Spec `settings-previews.spec.js` (Sprachen) |
| 7 Jede Karte: benannte Schalter, dekorative Vorschau, Caption, vollständige Disclosure | Golden `tree/bound`; SSR `the_bound_panel_renders_the_tree_of_the_old_page`, `every_illustration_node_has_one_preview_class_and_no_colour_attribute` |
| 8 `define` mit Erweiterungen, Duplikate, genau ein Abo | entfällt: statische Registry, keine Erweiterungs-API; Anzahl und Schlüssel durch `the_registry_counts_are_pinned` und `every_storage_card_owns_the_key_the_old_page_writes` |
| 9 Sofortiger Rebind löst verzögerte Init nur im aktuellen Kontext aus | Chains `the_master_and_action_chains_reproduce_the_js_golden` (Hydrierung); Bindung einmal in `OverlayPanel` (Effekt), sonst entfällt (kein Rebind) |
| 10 Durch Rebind verlassener Live-Schreibvorgang sperrt den Nachfolger nicht | Golden `loadscreen/*` (Live-Transaktion) in `the_loading_screen_chains_reproduce_the_js_golden`; Spec `overlay.spec.js` „live page switches…" |
| 11 Augment-Ablehnung rollt eine spätere fremde Bestätigung nicht zurück | Chains `the_augment_switch_hands_over_after_the_flush_and_takes_a_refusal_back`; Model-Unit `the_augment_watch_notes_only_changes_made_while_it_runs`; Spec „augment switch hands the stored value…" |
| 12 Autoritatives Abo während abgelehntem Schreiben bleibt, Fehler bleibt | Golden `record/*` in `the_switch_state_machine_reproduces_the_js_golden`; Model-Unit `a_storage_change_of_a_card_key_is_a_confirmed_update_of_that_card_only` |
| 13 Späte `unlisten`-Handles nach pagehide | entfällt: es gibt keine `unlisten`-Handles, Ereignisse laufen über `AppState` |
| 14 Schalter bleiben bestätigt solange busy, kein Doppel-Change, Rollback mit Fehlertext | Golden `record/*`; SSR `a_card_in_the_middle_of_a_write_shows_the_confirmed_state_busy_and_locked`; Chains `a_storage_switch_confirms_after_the_flush_and_never_before`, `a_storage_switch_whose_flush_fails_stays_confirmed_and_shows_the_failure`; Spec „a switch locks while its write runs…" und „a switch whose write fails keeps…" |
| 15 Erweiterungs-Setter bestätigen echte Booleans, `void` wird abgelehnt, `null` = unbekannt | Golden `record/*` und `relic/*` (`write_result` liefert `Option<bool>`); Chains `the_heal_relic_switch_takes_the_snapshot_the_backend_answers_with` |
| 16 Loadscreen-Getter-Fehler bleibt unbekannt, Live-Einstellungen sind eine Zwei-Schalter-Transaktion | Golden `loadscreen/*`; Chains `the_loading_screen_chains_reproduce_the_js_golden`; Spec „live page switches run their commands…" |
| 17 Master überschreibt nie Modulwahl, veraltete Aktionen beleben die UI nicht | Golden `controls/*` (Core und Chains); Chains `a_master_reply_that_a_newer_event_overtook_changes_nothing…`; Spec „master off cancels preview and move, keeps the module choices…"; `overlay-control.spec.js` (3 Fälle) |
| 18 Acht Hold-Zeilen: Defaults, Überwachungs-Vereinigung, Hotkey-Konflikt | Golden `monitor/*`, `hold/*`, `hotkeys/*`; Core `the_keys_handed_to_the_backend_at_the_binding…`, `the_hotkey_selects_…`, `the_polled_keys_follow_the_storage…`, `a_failed_push_goes_out_again…`; Chains `a_hotkey_change_writes_the_pair…`; Spec „hold rows and hotkeys write their keys…" |
| 19 JungleTracker ist alleiniger Schreiber und Checkbox-Eigentümer, Karte zeigt pending/Fehler | Golden `jungle/controller-*`, `jungle/settings-*`; Chains `a_tracker_save_shows_the_pending_config…`, `a_tracker_patch_the_controller_refuses_sends_nothing`; SSR `the_heal_card_follows_the_relic_snapshot_and_the_jungler_card_the_tracker` |
| 20 Augment-Capture synchronisiert einmal beim Bind, schreibt erst nach Flush, meldet Fehler | Chains `the_augment_switch_hands_over_after_the_flush_and_takes_a_refusal_back`; Model-Unit `the_augment_hand_over_runs_once_and_a_failure_marks_the_card`; Spec „augment switch hands the stored value…" |
| 21 Disclosure-Fokus, Sprachwechsel, Such-Versteckt erhalten alle Knoten | SSR `the_search_hides_cards_by_their_position_and_keeps_the_markup`; Spec `settings-previews.spec.js` (Disclosures, Sprachen); Spec „search counts the thirteen overlay cards…" |
| 22 Detail-Steuerungen behalten Keys, Defaults, Remote-Hydrierung ohne Kalibrier-Übernahme | Golden `hold/*`, `hotkeys/*`; SSR `stored_details_decide_the_rows_the_slider_and_the_radios`; Chains `an_opacity_write_that_fails_marks_the_global_line…`, `a_corrupt_hold_document_is_removed…`; Spec „opacity slider writes overlayOpacity_v1…" |
| 23 Checkliste zählt die Registry inkl. Loadscreen/Jungle, nie Unbekanntes | Golden `preflight/*`; Model-Unit `the_checklist_counts_a_busy_or_failed_card_as_it_last_confirmed`, `an_unknown_card_is_not_counted` |
| 24 Routenkarte: Default aus, kaputte Werte aus, statische Vorschau, ein Tab-Hold-Paar | Core `every_storage_card_owns_the_key_the_old_page_writes`; Golden `record/*`, `illustration/*`; SSR `stored_switch_values_decide_each_switch_with_the_getters_of_the_old_page` |
| 25 Routen-Schalter bestätigt erst nach Flush, bleibt busy, Rollback, folgt Remote | Chains `a_storage_switch_confirms_after_the_flush_and_never_before`, `…_whose_flush_fails_…`; Model-Unit (Storage-Änderung) |
| 26 Inhibitor-Karte: eigener Schalter Default an, Mount schreibt nichts, nur `inhibitors_v1` | `every_storage_card_owns_the_key…`; Chains Storage-Schalter-Tests; SSR gespeicherte Schalter |
| 27 Inhibitor-Remote-Änderung aktualisiert nur diese Karte, Flush-Ablehnung rollt zurück | Model-Unit `a_storage_change_of_a_card_key_is_a_confirmed_update_of_that_card_only`; Chains `…flush_fails…` |
| 28 Inhibitor-/Timer-Illustrationen: nur Terminal-Token-Klassen, Timer ohne Inhibitor-Zeile | Golden `illustration/*`; Core `every_illustration_reproduces_the_js_golden` |
| 29 Alle zwölf Vorschauen nur Token-Klassen, innerhalb 276 × 116 | Core `illustrations_use_token_classes_and_stay_inside_the_safe_area`; SSR `every_illustration_node_has_one_preview_class_and_no_colour_attribute` |
| 30 Jungler-Vorschau zeigt nur einen Schätzbereich, nie eine diskrete Position | Golden `illustration/jungler` |
| 31 CSS-Vertrag: modul-skopiert, eckig, responsiv, kontrastsicher, fokussierbar | `overlay-cards.css` wird unverändert eingebettet (`app.rs`); der Node-Test läuft weiter im JS-Gate; Pixel-Prüfung durch die zwei Screenshot-Baselines |

**Zuordnung: 9 Fälle `settings-previews.test.mjs`**

| Alter Fall | Neu |
|---|---|
| 1 Sub-Tab hat genau einen Karten-Host, kein statisches Alt-Markup | SSR `the_unbound_panel_renders_the_tree_of_the_old_page` (`#overlay-cards-host`) |
| 2 Globale Sektion vor zehn Geschwistern plus Vollbildkarte, eindeutige ids | Golden `tree/bound`; SSR `the_bound_panel_renders_the_tree_of_the_old_page`; Core `the_registry_counts_are_pinned` |
| 3 Jeder Schalter hat Label, Beschreibung, Caption; Figure ohne Steuerung | Golden `tree/*`; SSR Baumvergleich |
| 4 Augment-Opt-in zeigt drei getrennte horizontale Karten-Badges | Golden `illustration/augments` |
| 5 Gemeinsame Vorschau-Grammatik-Keys in en/de/es/ko | Golden `texts/*` (5 Sprachen); SSR `every_card_says_what_the_old_page_says_in_every_language` |
| 6 Alle Karten-Keys in en/de/es/ko, keine rohen Keys nach `apply`/`refresh` | Golden `texts/{unbound,bound}/*`; Spec `settings-previews.spec.js` (Sprachen) |
| 7 `storage.js` mountet die Karten synchron zwischen zwei Skripten | entfällt: RSX mountet mit dem Panel; Spec `settings-previews.spec.js` (Karten sofort da) |
| 8 Loading-View-Kalibrierung bindet an die gemounteten Detail-Steuerungen | Golden `loadscreen/*`, `calibration/*`; Chains `the_loading_screen_chains_reproduce_the_js_golden`; Spec `settings-previews.spec.js` (Kalibrier-Eingaben) |
| 9 Kalibrier-Listener bleiben inert, wenn `loading-view.js` vor dem Mount läuft | entfällt: keine Skript-Reihenfolge im Dioxus-Build; Zustand vor der Bindung im SSR-Test „unbound" |

**Zuordnung: Playwright-Specs.** `settings-previews.spec.js` (10 Fälle) und `fullscreen-card.spec.js` (4) laufen vollständig gegen den Dioxus-Build, `overlay-control.spec.js` mit 3 Fällen. Nicht im Manifest, weil sie Fenster oder Seiten verlangen, die es im Dioxus-Build (noch) nicht gibt: „master synchronizes native surfaces, preserves choices and stays off after reload" (öffnet `overlay.html`/`loadscreen.html`), „delayed initial snapshot cannot reveal overlays after a newer off event" (liest das Overlay-Fenster) und „master off leaves the loading view in the Live tab usable" (Loading-View im Live-Tab, später). Neue Specs für Dioxus-Eigenes: `next/overlay.spec.js` (nativer Schalter, Schreibwarteschlange und Fehler, Sperre während des Schreibens, Hold/Hotkeys und gepollte Tasten, Deckkraft, Master aus, Augment, Live-Seiten-Schalter, Relikt, Kalibrierung, Suche).

**Gates (Worktree-Wurzel)**
- `scripts/gates.sh rust`: Exit 0 (1537 Tests grün, 0 fehlgeschlagen; fmt/clippy `-D warnings` für Workspace und `companion-app`).
- `scripts/gates.sh win`: Exit 0.
- `NEXT_PORT=5249 NEXT_BASE_URL=http://127.0.0.1:5249 scripts/gates.sh next`: Exit 0 (134 Playwright-Tests grün, `scripts/gates.sh next` baut zuerst `npm run next:build`). Die Baselines blieben im Lauf unverändert (kein `--update-snapshots`).
- `scripts/gates.sh js`: Exit 0 (`npm test` 720 pass / 0 fail, `golden/overlay_cards.json ok (255 cases)`).

**Abweichungen**
- Ticket sagt 44 Node-Fälle, real 31 + 9 = 40 (siehe oben).
- Die gepollten Tasten folgen den gespeicherten Hold-/Hotkey-Werten über Memo und Effekt statt über ein eigenes Ereignis; das Ergebnis (ein `set_monitored_keys` pro Änderung, bei Fehler erneut) ist durch Golden und Chains-Tests gepinnt.
- Zusätzliche Dateien über die Ticketliste hinaus: `overlay_cards/*` mit elf Untermodulen, `runtime`/`events`/`host`/`globals`/`fullscreen`/`web_hooks` in der App, `tools/oracle/cases/_overlay_cards_env.mjs`, `write_queue.rs`/`state.rs`/`log.rs`/`app.rs` (Hooks), `settings_model.rs` und `prefs.rs`, `contract.md`.
- `window.I18N` und `window.log` sind Test-Haken des Web-Builds (die Specs lesen die Globals der alten UI); der Desktop-Build setzt sie nicht.
- Die Zeile „Natives Overlay" ist im DOM-Baumvergleich mit dem Golden ausgenommen, weil die alte Seite sie nicht hat; ihre Texte sind in `texts()` enthalten und in drei Sprach-Keys gepinnt.
- Das Preview-Mock honoriert `setCommandDelay` jetzt auch für `storage_set`/`storage_remove` (reine Erweiterung).
- `overlay-control.spec.js`: 3 von 6 Fällen im Manifest; die Hauptfenster-Teile der drei übrigen laufen als `next/overlay.spec.js` (siehe Nachbesserung).
- Eine Flake im ersten `next`-Lauf: `builds.spec.js › Escape without an open pro row leaves the page alone` schlug mit `requestfailed … profile-icons/5062.jpg net::ERR_ABORTED` fehl (extern geladenes Bild beim Seitenwechsel, kein Bezug zu diesem Ticket); der Lauf ist nicht reproduzierbar.
- Lastempfindliche Alt-Spec: `settings-previews.spec.js › Settings preview captions and card texts follow every existing language, closed and opened` (rund 700 Playwright-Aktionen, 30-s-Grenze) dauert auf der geteilten, ausgelasteten Maschine 28 bis 35 s (Last 6 bis 22 auf 8 Kernen); in einem Lauf unter Last scheiterte sie mit Zeitüberschreitung, auf ruhigerer Maschine lief sie in 28 s durch. In der Seite kostet ein Disclosure-Klick 20 bis 38 ms und ein Sprachwechsel 55 bis 80 ms (nicht mehr als im Sub-Tab Appearance), die Zeit liegt in den Playwright-Aktionen. Die Spec ist unverändert; der abschließende `next`-Lauf ist grün.

**Offen bis Push**
- Das Desktop-Backend ist noch `StubBackend`: Master, Vorschau, Move-Mode, Loadscreen-, Relikt-, Jungle- und Augment-Commands laufen erst mit dem echten Desktop-Backend; verifiziert ist alles gegen Mock-Backend und Fakes.
- WebView2: `document::eval`-Brücke (Tasten, Fokus, Disclosure-Fokus) und die wasm-Test-Haken sind nur im Web-Build geprüft.
- `overlayRenderer_v1` wirkt erst nach einem Neustart von Companion (Hinweistext sagt das); die Auswertung im Overlay-Start gehört in die Overlay-Tickets.
- Der Commit `bdf6489` stammt vom Orchestrator; die Nachbesserung ist nicht committet und nicht gepusht.

### Nachbesserung (Review)

Fünf Befunde des Reviews, jeder zuerst rot, dann behoben.

**1. Verspäteter Start-Handover der Augmente überschreibt eine neuere Nutzeraktion**
- Ursache: `write_augments` wartete nicht auf den laufenden Start-Handover (`augmentSync` in `ui/overlay-cards.js:1063`); dessen spätes Scheitern markierte die Karte nach dem erfolgreichen Schreiben.
- Rot: `an_augment_click_waits_for_the_startup_hand_over_and_its_failure_cannot_mark_the_newer_write` (`tests/overlay_chains.rs:928`, der Klick schrieb `mayhemTier_v1` schon vor dem Ende des Handovers).
- Fix: `OverlayHandle::augment_sync_idle()` (Future mit Waker-Liste), `sync_augments` weckt die Wartenden nach `finish_augment_sync`, `write_augments` wartet zuerst darauf; `OverlayModel::augment_sync_running()`. Der Test läuft mit scheiterndem und mit erfolgreichem Start-Handover.
- Probe: Zeile `augment_sync_idle().await` entfernt → derselbe Test rot, zurückgesetzt.

**2. Live-Kontext und Master/Aktionen entwerten Kalibrier-Vorschläge nicht**
- Ursache: `events::live` und die `overlay-control`-/`move-mode`-Ereignisse aktualisierten nur Fakten; `JungleSettings::sync` lief nur beim Rendern der sichtbaren Einstellungen.
- Rot: `a_live_context_that_changed_expires_the_proposal_for_good_even_while_nothing_renders` (`state.rs:896`) und `the_master_switching_off_expires_the_proposal_through_the_event` (`state.rs:918`); beide treiben den echten Ereignispfad (`apply_event`), nichts rendert die Einstellungen.
- Fix: `refresh_settings` (`settings.render()` des alten `window.jungleUi.refresh()`) läuft bei jedem `live`-Ereignis, bei `overlay-control` und `move-mode` sowie in den Ketten von Master, Aktion und Kartenschalter (Start und Ende), unabhängig von der Sichtbarkeit. Geprüft: A → nicht verfügbar → A bleibt abgelaufen, A → B (andere Spiel-ID) läuft ab, Master aus → an belebt nichts.
- Probe: der Aufruf in `events::live` entfernt → nur der Live-Test rot; der Aufruf im `OverlayControl`-Zweig entfernt → nur der Master-Test rot; je zurückgesetzt.

**3. Inline-Vorschau und Hotkey-Diagramm kannten nur den Beispielzweig**
- Neu: `companion_core::overlay_cards::preview` (rein): `Page` (Item-Tabelle, getragene Items, Gold, Match- und Builds-Kontext, Wahl-Champion, Live-Champion), `PreviewState` mit `render_inline` (`renderOverlayInlinePreview`), `gold_target` (`updateGoldTarget` samt Diagramm), `cycle` (`cycleSettingsPreview`, nur Vorschau-Ziel, `dataset.previewTarget` bleibt über Neuzeichnen), Texte über `Frame::paint`/`Diagram::paint`. Genutzt werden `active_build`, `resolve_target`, `remaining_build_targets`, `cycle_build_target`, `net_cost`, `component_gold_rows` des Ticket-50-Modells und `builds_v2`/`currentChamp`/`skips_v1`/`flexTarget_v1`/`targetMode_v1`/`overlayHold_v1` über den `PrefStore`. `OverlayModel` führt `preview`, `set_preview_page`, `gold_target`, `render_preview`, `cycle_preview`; „kein Ziel" schaltet beide Tasten ab und setzt die Statuszeile wie das JS (nur bei fehlendem Ziel, nie zurückgenommen).
- App: `settings/overlay/preview.rs` (`use_preview_page`: Effekt über ein Memo genau der Eingaben des alten `updateGoldTarget`; `InlinePreview`; `HotkeyDiagram` mit Kette, Beispielzeile und Tasten), `use_item_db` aus dem Builds-Tab geteilt (`item_context_of`), `Facts` um `gold`, `match_context` und `live_champion` aus dem `live`-Ereignis (`updateMatchContext`: `normalize_context` samt Item-Version) erweitert.
- Orakel erweitert (`tools/oracle/cases/_overlay_cards_env.mjs`, `overlay_cards.mjs`): das echte `updateGoldTarget`, `updateOverlayDiagram`, `renderOverlayInlinePreview`, `cycleSettingsPreview` und `componentGoldRow` aus `ui/main.js` laufen über den echten Item-Katalog (`items-preview-16.18.1.json` durch `normalizeItemData`) mit `builds_v2`, Wahl-Champion, Skips, manuellem Ziel, Match-Kontext (Arena, ARAM), Gold (auch gebrochen und ungültig), getragenen Items und Hold-Taste; 27 neue Fälle `preview/*` (Golden jetzt 255 Fälle). Aufgezeichnet sind je Schritt die DOM-Zeilen von Vorschau, Diagramm und Statuszeile und eine semantische Projektion.
- Rot: zuerst der Playwright-Fall „the preview shows the real build target and the diagram buttons cycle…" (der zweite Klick warf `RuntimeError: unreachable`: doppelte `key` bei Rezepten mit zwei gleichen Komponenten, z. B. Rabadon), danach `a-recipe-with-one-component-twice` im Orakel und Schlüssel nach Index.
- Tests: Core `the_settings_preview_reproduces_the_js_golden` (alle `preview/*`-Fälle, inklusive Texten und `previewTarget`), SSR `the_populated_preview_renders_the_dom_of_the_old_page` (11 Fälle, Zeile für Zeile gegen das JS-DOM), `a_live_snapshot_gives_the_preview_its_gold_context_and_champion` (`state.rs`), `preview::tests` (App), Playwright „without an open build target…" und „the preview shows the real build target…".
- Proben (je zurückgesetzt): `can_cycle` invertiert → `catalog-without-a-build` rot; `dataset_target` nicht gesetzt → `cycle-forward-and-wrap` rot; Beispielzeile bei verlorenem Ziel zurückgesetzt → `a-lost-target-keeps-the-example-line` rot; `dataset_target` beim Zyklus ignoriert → `cycle-forward-and-wrap` rot.

**4. `speech: true` fest verdrahtet**
- Rot: `the_spoken_callouts_are_unavailable_until_the_webview_says_it_can_speak` (SSR; Hinweistext und gesperrter Regler fehlten bei fehlendem Speech).
- Fix: `Facts::default().speech` ist `false`; `settings/overlay/speech.rs` fragt beim Einhängen des Panels per `document::eval` (Web und Desktop gleich) `typeof window.speechSynthesis !== "undefined" && typeof window.SpeechSynthesisUtterance === "function"`; nur ein echtes `true` zählt, alles andere (kein Dokument, Skriptfehler, fremde Antwort) ist „kann nicht sprechen". Bis zur Antwort zeigt die Karte den Hinweis.
- Tests: `speech::tests` (nur `true` zählt; Skript prüft beide Fähigkeiten; Vorgabe ist `false`), SSR-Test oben, Playwright „the spoken callout slider follows what the webview can speak" (Chromium spricht; ein Fenster mit entferntem `speechSynthesis` zeigt den Hinweis und sperrt den Regler).
- Proben: Vorgabe auf `true` → SSR- und Vorgabe-Test rot; `Bool(_)` statt `Bool(true)` → `only_a_plain_yes_counts` rot; zurückgesetzt.

**5. Hauptfenster-Teile der ausgeschlossenen `overlay-control.spec.js`-Fälle**
- Neu in `tests/preview/next/overlay.spec.js` (im Manifest „all"): „the master off disables preview and move, keeps every stored choice and stays off after a reload" (Hauptfenster-Teil von „master synchronizes native surfaces…": Modulwahl und Hold-Dokument unverändert, Vorschau und Move gesperrt, veraltetes „an" mit Revision 0 wirkungslos, nach `reload` Master aus mit „Overlays off", wieder an), „a delayed initial snapshot cannot overwrite a newer off event" (Hauptfenster-Teil von „delayed initial snapshot…": mit `overlaySnapshotDelay=5000` ist der Master unbekannt/gesperrt, das `off`-Ereignis gilt, die verspätete Antwort mit älterer Revision ändert nichts) und „master off leaves the live-page switches of the loading screen usable" (Schalter-Teil von „master off leaves the loading view…").
- Weiter ausgeschlossen, weil sie Seiten verlangen, die es im Dioxus-Build nicht gibt: die Assertions auf `overlay.html` (`#panel`, `#augment-badges`, `body.moving`) und `loadscreen.html` (`#stage`) in „master synchronizes native surfaces…", der Zustand `overlayControl.get()` im Overlay-Fenster in „delayed initial snapshot…" und `#live-loading` in „master off leaves the loading view…" (Loading-View im Live-Tab).
- Probe im Browser: Revisionsprüfung in `OverlayControl::accept` abgeschaltet (`if false && …`), `npm run next:build`: beide neuen Master-Fälle rot (`Expected: not checked, Received: checked`), zurückgesetzt, danach neu gebaut.

**Abweichungen der Nachbesserung**
- Der Match-Kontext der Vorschau kommt aus dem `live`-Ereignis (`normalize_context`, Item-Version der Tabelle als `assetVersion`), nicht aus dem `updateMatchContext` der Live-Tab-Maschinerie (Region, Tier, Rolle fehlen; für die Item-Regeln ohne Belang). Der Builds-Kontext ist Modus und Wahl-Champion wie `buildsDataContext`.
- Das alte `lastRecChampObj` als Rückfall des Champion-Namens entfällt (die App hat nur den gespeicherten Pick); `updateGoldTarget` nutzt wie das JS den Live-Namen, Vorschau und Zyklus den Pick-Namen.
- Ein Sprachwechsel zeichnet die Vorschau sofort in der neuen Sprache; die alte Seite tut das erst beim nächsten Live-Render (deshalb steht kein Sprachwechsel-Schritt in den `preview/*`-Fällen, die Texte je Sprache sind über die Startsprache geprüft).
- Der erste `bind` zeichnet mit leerer Seite, der Effekt zieht die Seite und das Gold-Ziel sofort nach; die Statuszeile „kein Ziel" aus dem ersten Zeichnen bleibt wie im JS stehen.
- `settings-previews.spec.js › Settings preview captions and card texts follow every existing language` bleibt lastempfindlich (30-s-Grenze, rund 700 Aktionen): bei Maschinenlast 15 bis 20 scheitert sie, bei Last unter 7 läuft sie durch. Der letzte `next`-Lauf lief bei Last unter 7 (134 Tests grün, 7,3 min); die Spec selbst ist unverändert.

#### Runde 2

Das zweite Review nannte vier Befunde. Einer gehört zu Ticket 49 und ist behoben, drei gehören zum Live-Tab-Lebenszyklus (Tickets 54/55) und sind dorthin übergeben, nicht umgesetzt.

**In 49 behoben: ein unveränderter Live-Tick ersetzt ein Vorschau-Ziel nicht**
- Ursache: Der Effekt von `use_preview_page` hängt an einem Memo der Eingaben; zwei gleiche Snapshots ergaben gleiche Eingaben, `model.gold_target(...)` lief nicht, ein per Diagramm-Taste gewähltes Vorschau-Ziel blieb stehen. Das JS ruft `updateGoldTarget(p.gold)` bei jedem `live`-Ereignis eines laufenden Spiels (`ui/main.js:5869`), „the next real live render replaces it" (`ui/main.js:5779`).
- Rot: neuer Integrationstest `tests/overlay_preview.rs › a_live_snapshot_of_a_running_game_replaces_a_preview_only_target_even_when_nothing_changed` mountet das Panel mit echtem Effekt, treibt die Ereignisse über `events::live` und die Taste über `runtime::cycle_preview`: Live-Snapshot, Zyklus (Ziel Tiamat), derselbe Snapshot noch einmal → Ziel blieb Tiamat (`overlay_preview.rs:191`, erwartet Ravenous Hydra).
- Fix: `Facts::live_renders` zählt die Snapshots eines laufenden Spiels (nur `inGame`, nicht die „kein Spiel"-Marker, wie im JS); `Inputs::live_renders` ist Teil des Memos und weckt den Effekt. `Facts::ticks` bleibt für die Alterung des Relikt-Status. `dataset.previewTarget` (`PreviewState::dataset_target`) wird weder vom Tick noch vom Neuzeichnen gelöscht: der nächste Klick läuft von dem zuletzt gespeicherten Vorschau-Ziel weiter (Test: Tiamat gespeichert, Klick vorwärts → Ravenous Hydra, Speicher 3074).
- Probe: Zähler im Ereignis nicht erhöht → Test rot; Zähler im Memo auf 0 gesetzt → Test rot; je zurückgesetzt (Byte-Vergleich).
- Browser: Playwright „the next live snapshot of the game replaces a preview-only target, even an identical one" (`ingame-gold-short`: Zyklus, dasselbe Szenario-Snapshot erneut per `previewRuntime.emit`, echtes Ziel und markierter Kettenpunkt sind zurück).

**Übergeben an 54/55 (nicht in 49)**
- Match-Kontext aus der Championauswahl (`updateMatchContext`, `ui/main.js:338–366`), `LolData.setCurrentChamp` aus dem Live-Snapshot (`ui/main.js:5844`), Zurücksetzen der Skips beim Spieleintritt und des gekauften manuellen Ziels (`ui/main.js:5830–5866`).
- Die Naht, die 49 dafür bereitstellt und die ein Test festhält (`tests/overlay_preview.rs › the_preview_follows_the_shared_state_the_live_lifecycle_writes`, Ereignispfad und Memo echt):
  - Der gewählte Champion: `currentChamp` im `PrefStore` (Build-Auswahl und Champion-Name der Einstellungen lesen es dort, wie `LolData.getCurrentChamp()`); der Auswahl-Champion des Tabs (`data.champion.current`) bestimmt Builds-Kontext und Favoriten-Notiz (`recChampId`).
  - Skips und manuelles Ziel: `skips_v1`, `flexTarget_v1`, `targetMode_v1` im `PrefStore`; jede Änderung weckt den Effekt über das Memo (`stored`).
  - Match-Kontext: der Slot `Facts::match_context` (`state.overlay.set_facts`), zusammen mit `Facts::live_champion` und `Facts::gold`.
  - Heute füllt `events::live` den Match-Kontext ersatzweise allein aus dem Snapshot (`normalize_context`, Item-Version der Tabelle). Sobald der Live-Tab `updateMatchContext` portiert, schreibt er den Slot selbst (auch aus der Championauswahl, vor dem ersten Snapshot) und die Ableitung in `events.rs` entfällt; an der Vorschau ändert sich nichts. Gleiches gilt für Skips/Ziel-Reset und `setCurrentChamp`: 54/55 schreiben nur die Werte, die Vorschau liest sie.
- Der Test belegt jede dieser Quellen: Skip entfernt einen Schritt aus Kette und Ziel, manuelles Ziel gewinnt und fällt zurück, anderer Pick ohne Build zeigt das Beispiel, ein Arena-Kontext im Slot macht das Rift-Build zum Nicht-Ziel. Probe: `SKIPS_V1` aus der Eingabenliste des Memos entfernt → der Test ist rot (kein Wecken), zurückgesetzt.

**Abweichung:** Ein „kein Spiel"-Snapshot ändert Live-Champion und Match-Kontext in den Fakten; die Eingaben des Memos ändern sich und der Effekt zeichnet das echte Ziel neu. Die alte Seite tut in diesem Zweig nichts (`updateGoldTarget` läuft dort nicht). Ein Vorschau-Ziel wird beim Spielende also früher ersetzt als im JS; der Unterschied ist folgenlos, weil die Vorschau danach ohnehin vom nächsten Auslöser neu gezeichnet würde.

**Gates (Worktree-Wurzel, alle Exit 0):** `scripts/gates.sh rust` (Exit 0, Zusammenfassung aller `test result`-Zeilen ohne Fehlschlag), `scripts/gates.sh win` (Exit 0), `scripts/gates.sh js` (Exit 0, 720 pass / 0 fail, `golden/overlay_cards.json ok (255 cases)`), `NEXT_PORT=5249 NEXT_BASE_URL=http://127.0.0.1:5249 scripts/gates.sh next` (Exit 0, 135 Playwright-Tests grün). Ein früherer `next`-Lauf bei Maschinenlast 12 bis 16 scheiterte an den zwei lastempfindlichen Alt-Specs `settings-previews.spec.js` (30-s-Grenze, siehe oben); der Lauf bei Last unter 5 war grün.

**CHANGELOG-Zeile:** - **Einstellungen › Overlay (Ticket 49):** Der Sub-Tab „Overlay" der neuen Oberfläche zeigt die elf schaltbaren Karten und die Vollbild-Infokarte mit allen zwölf Vorschau-Grafiken, Master-Schalter mit Revisionsregel, Hold-Tasten, Deckkraft, Move-Mode, Loadscreen-, Relikt-, Jungle- und Augment-Schaltern samt Kalibrierung und dem neuen Schalter „Natives Overlay" (`overlayRenderer_v1`); die Inline-Vorschau zeigt das echte Build-Ziel mit Gold-Fortschritt und Komponenten, das Hotkey-Diagramm die offene Kette mit Vorschau-Zyklus, ein Kalibrier-Vorschlag verfällt mit dem Live-Kontext und dem Master, der Augment-Schalter wartet auf den Start-Handover und die Sprachansagen-Sperre folgt der echten Sprachausgabe des Webviews; jeder Schreibvorgang läuft über die geordnete Schreibwarteschlange und zeigt den bestätigten Zustand, bis das Backend antwortet.
