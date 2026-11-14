# 31 — Panel: Control-Ward-Zähler
Status: resolved
Blocked by: 28, 16
Phase: P3
Type: task

## Ziel
Das Panel `#wards` zählt je Verbündetem die beobachteten Rückgänge an Control Wards wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/ward-counter.js` (Render-Teil), `ui/overlay.html` (`#wards`)
- `ui/tests/ward-counter.test.mjs` (DOM-Fälle), `tests/preview/overlay-w2.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/wards.rs`, `src/store.rs` (trägt `WardState` über Ticks), `tests/panel_wards.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Der Store faltet jeden `live`-Tick mit `companion_core::overlay::wards::update`; bei neuer Spielsitzung beginnt der Zustand leer.
2. Panel nach dem Muster; Schalter-Key `wards_v1`.

## Orakel
kittest über eine Tick-Folge (Kauf, Platzierung, Verkauf, Support-Item). Mutationsprobe am Sitzungs-Reset.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die DOM-Fälle aus `ward-counter.test.mjs` und die Ward-Fälle aus `overlay-w2.spec.js`.
- Commit `feat(overlay): add the control ward counter panel`.

## Grenzen
Gezählt werden Inventarrückgänge, kein Platzierungsbeweis (DECISIONS D-66).

## Answer

CHANGELOG-Zeile: - **Control-Ward-Zähler (Ticket 31):** das egui-Overlay zeigt „Kontrollaugen verbraucht" je Verbündetem wie das Webview-Panel `#wards`: Portrait und Feld je Spieler, im Feld das Control-Ward-Icon mit Zähler, ein Strich bei Support-Item oder unbekanntem Inventar, leer bis zur ersten beobachteten Nutzung. Der Store faltet jeden `live`-Tick beim Eintreffen mit `companion_core::overlay::wards::update` (unter dem Store-Lock, vor jeder Sichtbarkeitsentscheidung: Schalter, Hold-Taste, Verschiebemodus und Master-Schalter halten keinen Tick auf), eine neue `sessionKey` beginnt mit leerem Zustand. Texte, Felder, Labels und Bildadressen (Control-Ward-Icon nach `itemIconUrl`, Portrait nur für einen exakten Slug der Champion-Tabelle) liegen im Model `companion_core::overlay::wards::WardsModel` und sind per Golden (65 Fälle aus dem laufenden `ward-counter.js`, `renderWards` aus `overlay.js`, `dom.js`, `shared.js`, `i18n.js`) an das JS gebunden; das egui-Panel zeichnet nur, nimmt die Sprache aus `uiLang_v1` und wird mit seiner gemessenen Größe (140 px breit) positioniert und geklemmt. Gezählt werden beobachtete Inventarrückgänge, kein Platzierungsbeweis (D-66). **Warum:** das Webview-Overlay wird mit dem Cutover abgelöst, das Panel braucht dafür einen Rust-Ersatz, der dieselben Zahlen zeigt. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün (inkl. `oracle:check`).

### Was gebaut wurde

- `crates/companion-core/src/overlay/wards.rs`: neben `update` (Ticket 16) jetzt die Anzeigeseite, `WardsModel::build(state, live, lang, items)` mit `PlayerRow` und `Cell` (`Untrackable`, `Unknown`, `Empty`, `Used`): `None`, solange das Panel versteckt ist (letzter `live`-Payload nicht `inGame === true`, wie `renderWards`, oder keine Zeile im Roster); Titel, Hinweis, Limitations-Text, Label je Feld (`aria-label` und `title` des JS) und die Bildadressen. Untrackable schlägt Unknown, ein Feld mit `used == 0` bleibt leer (kein Icon, keine sichtbare 0).
- `crates/companion-core/src/items/db.rs`: `ItemDb::item_icon_url` (`LolData.itemIconUrl`, ui/shared.js:429: Patch des Items, sonst installierter Item-Patch, sonst neuester) und `ItemDb::champion_icon_url` (nur ein exakter Slug der Champion-Tabelle, nie aus dem Namen geraten).
- `crates/companion-overlay/src/store.rs`: `OverlayState` trägt `WardState` und faltet in `apply` jeden `live`-Tick sofort (`observe_wards`), also unter dem Lock, unter dem die Pipe die Events anwendet, nicht im Frame. Ein Payload, den niemand lesen kann, ist kein Tick und lässt den Zustand, wie er war; die neue Spielsitzung erkennt `update` an der `sessionKey` (ward-counter.js:114).
- `crates/companion-overlay/src/panels/wards.rs`: `paint`, `plate_size` und die Maße des `.ward-counter` aus `ui/overlay.html:181-198` (140 px, Rand 1, Padding 8, Titel 14/18 px fett, Hinweis 10/14 px, Liste 12/4 px, Zeile 32 px plus 12 px Abstand, Badge 11/14 px); die Farben sind die Tokens, die das CSS nennt, und `tests/panel_wards.rs` liest CSS und `themes.css` und vergleicht jedes Maß und jede Farbe.
- `crates/companion-overlay/src/app.rs`: das Model wird pro Frame aus Store und Katalog gebaut, die Platte vor dem Platzieren gemessen (`self.sizes`), das Panel in seinen Slot gezeichnet; ein verstecktes Panel zeichnet nichts, auch keinen Platzhalter. `panels/mod.rs`: eine Zeile.
- Orakel: `tools/oracle/cases/overlay_wards_panel.mjs` schneidet `renderWards` aus `ui/overlay.js` und lässt es zusammen mit dem echten `ward-counter.js` (`update` und `render`), `dom.js`, `shared.js` und `i18n.js` gegen ein kleines Fake-DOM laufen; ein Fall spielt `live`-Ticks wie der Listener (erst `update`, dann `renderWards`) und hält fest, was `#wards` nach dem letzten zeigt. Das Golden `overlay_wards_panel.json` hat 65 Fälle (versteckt, Feld je Zustand, Team und Reihenfolge, neue Sitzung, Portraits, Katalog und Patch, Namen, Sprachen). `crates/companion-core/tests/overlay_wards_panel.rs` reproduziert sie und prüft Icon-Patchreihenfolge und Portrait-Slug einzeln.
- Kittest `crates/companion-overlay/tests/panel_wards.rs` (43 Tests): Tick-Folge Kauf, Platzierung, Verkauf, Support-Item (`a_purchase_a_placement_a_sale_and_a_support_item_play_out_in_order`), Folge zwischen zwei Frames, Sitzungswechsel, Zähler über jedes Gate, Texte und Felder per AccessKit, Maße, Bilder, Shell (Schalter, Hold, Master, Sprache, Katalog später, Position, Klemme) und fünf Snapshots `wards_running-game`, `wards_first-sight`, `wards_unknown-and-excluded`, `wards_german`, `wards_images-pending`.

### Prüfung des übernommenen Standes

Der frühere Worker hatte Model, Store-Faltung, Panel, Tests, Golden und Orakel fertig; ich habe sie gegen JS und Regeln geprüft und übernommen. Befund: das Golden ist aktuell (`node tools/oracle/run.mjs --check` Exit 0), alle Tests grün, Snapshots über drei getrennte Läufe unverändert (kein `UPDATE_SNAPSHOTS`). Zwei Lücken geschlossen:

1. Ein Test pinnte das heutige Verhalten im Verschiebemodus (`move_mode_shows_the_name_of_the_panel_and_hides_the_counter`), dessen Inhalt Ticket 69 ändert; er ist entfernt, damit Ticket 69 kein Panel-Orakel umkehren muss. Ersatz: `the_counter_counts_across_every_gate`, der nur Ticks während des Verschiebemodus einspeist und die Anzeige dort nicht prüft.
2. Es fehlten die Fälle `overlay-w2-integration.test.mjs:117` (Beobachtung läuft hinter jedem Gate weiter, Standard-Hold auf Tab) sowie Sprachwechsel mit erhaltenem Zustand und Katalog, der nach dem ersten Frame eintrifft, aus `ward-counter.test.mjs`. Neu: `the_counter_counts_across_every_gate`, `a_language_change_redraws_the_texts_and_keeps_the_counters`, `a_catalog_that_arrives_later_is_used_by_the_next_frame`.

### Mutationsproben

Jede einzeln über ein Skript, das die Datei sichert, genau eine Stelle ersetzt, testet und das Original per `cmp` zurückprüft:

- Sitzungs-Reset in `update` (`state.session_key.as_deref() != Some(session_key)` zu `state.session_key.is_none()`): rot, `a_new_game_starts_with_an_empty_counter` und `a_new_game_on_screen_starts_empty` (2 failed, 41 passed).
- Store faltet den Tick nicht (`observe_wards`-Aufruf entfernt): rot, 36 failed, 7 passed, darunter `every_tick_is_folded_when_it_arrives` (ohne Faltung sieht kein Test einen Zähler).
- Store faltet nur bei eingeschaltetem `wards_v1`: rot, `a_tick_while_the_switch_is_off_is_counted_for_later`, `the_counter_counts_across_every_gate`, `the_counter_runs_while_nothing_is_painted`.
- Store faltet nur bei erlaubtem Master-Schalter: rot, `the_counter_counts_across_every_gate` (37 failed: die übrigen Tests laufen im Store ohne Master-Snapshot und verlieren ihre Ticks ebenfalls; die Probe am Schalter `wards_v1` darüber trennt den Fall: 3 failed).
- `cell_of` prüft Unknown vor Untrackable: rot, Golden-Fall `support-beats-unknown`.
- Sichtbarkeitsprüfung `in_game` aus `WardsModel::build` entfernt: rot, Golden-Fall `hidden-outside-a-game`.
- Icon-Patchreihenfolge (`item_version` und `version` vertauscht): rot, `the_control_ward_icon_takes_the_first_patch_the_table_knows`.
- Portrait ohne exakten Slug (jeder Slug zählt, solange die Tabelle nicht leer ist): rot, `a_champion_portrait_needs_the_slug_and_the_latest_patch` und mehrere Golden-Fälle `portrait-*`.
- Sprache der Wards-Texte in `app.rs` fest auf Englisch: rot, `a_language_change_redraws_the_texts_and_keeps_the_counters` und `the_shell_reads_the_ui_language_from_the_store_only`.
- Wards-Model ohne Katalog gebaut: rot, `a_catalog_that_arrives_later_is_used_by_the_next_frame` und `the_shell_asks_for_the_images_the_roster_names`.
- Platte mit der Platzhaltergröße platziert: rot, die drei Positionstests (`..._right_edge_...`, `..._measured_width_...`, `..._bottom_edge_...`).

### Zuordnungstabelle `#wards`

`ui/tests/ward-counter.test.mjs`

| Alter Fall | Neuer Test |
|---|---|
| `:71` exportiert exakt `update` und `render`, eingefroren; `:79` keine Uhr, Timer, Netz, Storage, Listener | entfällt in dieser Form: die Form des JS-Moduls gibt es in Rust nicht; `companion-core` hat laut Spec weder I/O noch Uhr, `update` und `WardsModel::build` sind reine Funktionen |
| `:95-443` `update` (Nullprototyp-Start, ungültige Ticks, Baseline, Nettorückgänge, Stacks, Nullinventar, Vertragsverletzung, Support-IDs, Sticky, Sitzungswechsel, Teamwechsel, Reihenfolge, fehlende/doppelte Keys, `__proto__`, Metadaten, Unveränderlichkeit) | Ticket 16: `companion-core/tests/overlay_a.rs` `wards_reproduce_the_js_golden` (72 Fälle `overlay_wards.json`). Neu auf Store-Ebene: `every_tick_is_folded_when_it_arrives`, `an_unknown_inventory_is_no_sale`, `a_support_item_bought_later_takes_the_player_out_from_then_on`, `a_new_game_starts_with_an_empty_counter`, `the_same_game_after_a_tick_outside_it_keeps_its_counters`, `a_payload_nobody_can_read_changes_nothing` |
| `:490` Null-State oder leere `order` leert und versteckt den Host | Golden `hidden-without-a-tick`, `hidden-null-tick`, `hidden-empty-roster`, `hidden-outside-a-game`; `a_hidden_model_paints_nothing`, `a_tick_outside_a_game_before_any_roster_leaves_the_state_empty` |
| `:511` Titel, Hinweis, Limitations-Title, eine Zeile je `order`-Key in Reihenfolge | Golden `team-in-roster-order`, `reordered-roster-keeps-the-counters`; `the_panel_paints_the_texts_and_one_field_per_player`, `the_limitations_describe_the_hint_for_assistive_tools`, `the_rows_sit_centered_with_a_portrait_beside_a_square_field`, `snapshot_running_game` |
| `:536` `used` 0: leeres Feld ohne Icon und ohne sichtbare 0 | Golden `baseline-is-an-empty-field`; `a_used_field_paints_its_count_and_an_empty_one_no_zero`, `snapshot_first_sight` |
| `:553` `used > 0`: Control-Ward-Icon (2055) und Badge, nie der Bestand | Golden `one-used`, `three-used-of-seven`, `large-count`; `a_used_field_paints_its_count_and_an_empty_one_no_zero`, `the_images_are_asked_for_once_by_their_address`, `snapshot_running_game` |
| `:580` fehlende Item-URL: Badge bleibt, kein `src` | Golden `nothing-loaded`, `no-patch-no-images`; `a_failed_image_leaves_the_field_and_its_count`, `snapshot_images_not_there_yet` |
| `:590` Support-Spieler zeigt Strich mit Untrackable-Label, auch wenn gezählt | Golden `support-item-is-a-dash`, `support-dash-hides-the-count`; `an_excluded_and_an_unknown_field_paint_a_dash`, `snapshot_unknown_and_excluded` |
| `:607` unbekanntes Inventar: Strich mit eigenem Label, keine historische Zahl | Golden `unknown-inventory-keeps-nothing-visible`, `unknown-on-first-sight`, `unknown-then-known-again`, `broken-inventory-is-unknown`; `an_excluded_and_an_unknown_field_paint_a_dash` |
| `:624` Untrackable hat Vorrang vor Unknown | Golden `support-beats-unknown` |
| `:634` Portrait über exakten Slug, nie über den Namen | Golden `portrait-exact-slug`, `portrait-slug-in-another-case`, `portrait-without-a-slug`, `portrait-empty-slug`, `portrait-slug-not-in-the-table`, `portrait-name-is-not-a-slug`, `portrait-number-slug`, `portrait-follows-the-roster-slug`; `a_champion_portrait_needs_the_slug_and_the_latest_patch` |
| `:659` fehlender Katalog, Resolver oder URL: Portrait leer, Name bleibt am Feld | Golden `portrait-without-a-champion-table`, `nothing-loaded`; `a_failed_image_leaves_the_field_and_its_count` |
| `:687` HTML-ähnliche Namen und Keys bleiben Text | Golden `markup-in-names-stays-text`; egui zeichnet Labels als Text, ein Markup-Pfad existiert nicht |
| `:708`, `:716` ohne I18N oder mit rohem Key: englischer Fallback, Keys erscheinen nie roh | die sechs Wards-Keys liefert `i18n::t` in allen fünf Sprachen, der Golden-Vergleich gegen das JS belegt es; Golden `language-en/de/es/ko/fr-field`, `language-regional-code-is-english`, `language-unknown-code-is-english`, `language-empty-code-is-english`, `language-follows-the-store-not-the-client`; `the_shell_reads_the_ui_language_from_the_store_only` |
| `:727` Sprachwechsel wirkt nach erneutem Render mit erhaltenem State | `a_language_change_redraws_the_texts_and_keeps_the_counters`, `snapshot_german` |
| `:749` Katalogrefresh wird beim nächsten Render übernommen (kein Cache) | `a_catalog_that_arrives_later_is_used_by_the_next_frame`; Golden `control-ward-in-the-table-keeps-its-patch`, `control-ward-without-a-patch-takes-the-table-patch` |
| `:760` `render` ändert den State nicht, keine Handler oder Positionsattribute | `WardsModel::build` nimmt `&WardState`; das Panel hat keine Eingabe (`Sense::hover`), die Position gehört der Shell |
| `:781` Pipeline `update` zu `render` zeigt Untrackable dauerhaft, auch nach Verkauf | Golden `support-item-sold-stays-a-dash`; `a_purchase_a_placement_a_sale_and_a_support_item_play_out_in_order` |

`tests/preview/overlay-w2.spec.js` (Ward-Fall: „wards: default off, counts net decreases while off, own position and registry hold")

| Schritt des Falls | Neuer Test |
|---|---|
| `.ward-counter` sichtbar | `the_shell_paints_the_counter_of_a_running_game`, `snapshot_running_game` |
| Schalter aus: versteckt, Beobachtung läuft (1, 0), Schalter an, Tick 0: Badge „2" | `a_tick_while_the_switch_is_off_is_counted_for_later` |
| Support-Seat `is-untrackable`, Ally mit 3868 nicht | `a_purchase_a_placement_a_sale_and_a_support_item_play_out_in_order`, Golden `neighbour-of-a-support-id-is-counted` |
| Position x = 220 bei 1920 × 1080 | `the_default_position_is_next_to_the_chat`, dazu `a_panel_saved_near_the_right_edge_is_clamped_with_its_real_width`, `..._not_pushed_in`, `..._bottom_edge_...` |
| Hold auf Taste X: versteckt, X gedrückt sichtbar | `the_hold_key_decides_and_the_counter_keeps_counting` |
| Sitzung B: 2 dann 1 zeigt „1" | `a_new_game_on_screen_starts_empty` |
| Letzter Fall der Datei (Einstellungen: `#wards-toggle`, `[data-overlay-card="wards"]` in jeder Sprache) | gehört dem Hauptfenster (Einstellungen, Dioxus-Tickets 48-61), nicht dem Overlay-Panel; ebenso `settings-previews.spec.js` (Karten, Hold-Zeile) |

Weitere JS-Tests, die das Panel berühren: `ui/tests/overlay-w2-integration.test.mjs:117` (Beobachtung hinter jedem Gate) zu `the_counter_counts_across_every_gate`, `the_counter_runs_while_nothing_is_painted`, `the_master_switch_takes_the_counter_off_the_screen`, `the_counter_leaves_the_screen_with_the_game_and_comes_back_with_it`; der Platzhalter im Verschiebemodus aus demselben Fall gehört zu Ticket 69. `overlay-w2-contracts.test.mjs:136` (`wards_v1` aus, kaputte Werte bleiben aus; Hold-Standard Tab) zu `the_switch_is_off_until_the_stored_value_is_a_one` und `the_counter_counts_across_every_gate`; die DOM- und Registry-Prüfungen daraus betreffen das Webview und haben kein Gegenstück.

### Abweichungen

- Das Model liegt in `companion-core` (Spec, Muster Schritt 2), das egui-Panel zeichnet nur. `paint` hat wie `next_buy::paint` einen vierten Parameter `&IconCache`, gibt die Platte als `Rect` zurück und liest `PanelCtx` nicht: das `.ward-counter` hat eine eigene opake Platte und nutzt die Tokens des Terminal-Blocks (`--bg2`, `--line`, `--card`, `--bg`, `--text`, `--muted`), nicht die transluzente Plate des Themes; `Colors::css()` und der CSS-Vergleich im Test wie bei Next Buy.
- Das Portrait folgt `metaVersion || version`; die Item-Tabelle trägt hier keine Meta-Version, der neueste Patch steht dafür. Gleich bei Ticket 30, sobald `ItemDb` eine Meta-Version hat.
- Beide Bildadressen kommen aus der `ItemDb` des Katalogs (dort liegen auch die Champion-Slugs). Das Control-Ward-Icon braucht wie `itemIconUrl` nur einen Patch, nicht die Zeile des Items; das Portrait nur Slug und Patch, nicht die Items. Fehlt aber die ganze Tabelle (ein fehlgeschlagenes `get_item_db`), fehlen beide Bilder, während das JS Portraits mit einer geladenen Champion-Tabelle trotzdem zeigt; die Trennung folgt mit der Champion-Tabelle aus Ticket 29.
- Dateien über die Ticketliste hinaus: `crates/companion-core/src/overlay/wards.rs` und `src/items/db.rs` (Model, zwei Adressfunktionen), `crates/companion-overlay/src/app.rs` und `src/panels/mod.rs` (Verdrahtung, je ein eigener Block), `crates/companion-core/tests/overlay_wards_panel.rs`, `tests/golden/overlay_wards_panel.json` und `tools/oracle/cases/overlay_wards_panel.mjs` (Golden aus dem laufenden JS). `CHANGELOG.md` und `STATE.md` bleiben unberührt, keine neue Dependency.
- Der Verschiebemodus ist nicht angefasst (Ticket 69): die Shell zeichnet dort wie bisher den Rahmen mit dem Namen; kein Test pinnt, was dort steht.

### Offen bis Push

- Die fünf Snapshots sind Lavapipe-Bilder von Linux; auf Windows kann das Glyphenraster abweichen. Windows-Laufzeitverhalten gibt es für dieses Panel nicht zu prüfen: der Store läuft in der Pipe-Schleife von `main.rs` über `apply_event`, nur per Cross-Clippy gebaut.
- Beim Merge: Ticket 29 (Champion-Slot im Katalog) und Ticket 30 (`meta_version`, Asset-Versionen im Katalog) ändern `catalog.rs` und `items/db.rs` ebenfalls; `WardsModel::build` liest Portrait und Icon über `ItemDb::champion_icon_url` und `ItemDb::item_icon_url` und sollte danach auf die Champion-Tabelle und `metaVersion` zeigen, ohne dass sich das Golden ändert. Ticket 68 hält Wards schon auf `Freshness::None` und ohne Evidenzstrom; `the_counter_lives_on_without_a_fresh_event` bleibt gültig.
- Beobachtung außerhalb des Tickets: `Theme::terminal().muted` ist `#a0a0b0` (Basiswert aus `tokens.css`), der Terminal-Block in `themes.css` setzt `--muted: #8c8c8c`; das Panel nimmt den Wert aus `themes.css`. Ob das Theme dort nachzuziehen ist, entscheidet das Ticket der Theme-Datei.

### Gates

- `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, Tests der vier neutralen Crates und der Dioxus-Crate; 51 Testbinaries ok; `companion-core` `overlay_wards_panel` 4 passed über 65 Golden-Fälle, `overlay_a` 7 passed; `companion-overlay` `panel_wards` 43 passed).
- `scripts/gates.sh win` Exit 0 (clippy `-D warnings`, `x86_64-pc-windows-gnu`, Workspace `--all-targets --all-features` und `companion-app`).
- `scripts/gates.sh js` Exit 0 (`npm test` und `oracle:check`) und `node tools/oracle/run.mjs --check` Exit 0: `overlay_wards_panel.json ok (65 cases)`, `overlay_wards.json ok (72 cases)`; `ui/*.js` unverändert.
- `live` nicht gelaufen: keine Fixture, keine Playwright-Datei und kein `ui/`-Code geändert.
