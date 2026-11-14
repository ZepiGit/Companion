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

CHANGELOG-Zeile: - **Control-Ward-Zähler (Ticket 31):** das egui-Overlay zeigt „Kontrollaugen verbraucht" je Verbündetem wie das Webview-Panel `#wards`: Portrait und Feld je Spieler, im Feld das Control-Ward-Icon mit Zähler, ein Strich bei Support-Item oder unbekanntem Inventar, leer bis zur ersten beobachteten Nutzung. Der Store faltet jeden `live`-Tick beim Eintreffen mit `companion_core::overlay::wards::update` (unter dem Store-Lock, vor jeder Sichtbarkeitsentscheidung: Schalter, Hold-Taste, Verschiebemodus und Master-Schalter halten keinen Tick auf), eine neue `sessionKey` beginnt mit leerem Zustand. Texte, Felder, Labels und Bildadressen (Control-Ward-Icon nach `itemIconUrl`, Portrait nur für einen exakten Slug der Champion-Tabelle) liegen im Model `companion_core::overlay::wards::WardsModel` und sind per Golden (74 Fälle aus dem laufenden `ward-counter.js`, `renderWards` aus `overlay.js`, `dom.js`, `shared.js`, `i18n.js`) an das JS gebunden; das egui-Panel zeichnet nur, nimmt Sprache aus `uiLang_v1` und Farben aus dem Theme der Shell (Terminal-Tokens `--bg2`, `--line`, `--text`, `--muted`, `--card`, `--bg`, opake Platte) und wird mit seiner gemessenen Größe (140 px breit) positioniert und geklemmt. Die Portraits tragen den Patch `metaVersion || version` und kommen mit der Champion-Tabelle, das Control-Ward-Icon nach `itemIconUrl`, sobald ein Patch bekannt ist: ein fehlgeschlagenes Laden der Item-Tabelle nimmt weder Portraits noch (bei bekanntem Patch) das Icon. Gezählt werden beobachtete Inventarrückgänge, kein Platzierungsbeweis (D-66). **Warum:** das Webview-Overlay wird mit dem Cutover abgelöst, das Panel braucht dafür einen Rust-Ersatz, der dieselben Zahlen zeigt. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün (inkl. `oracle:check`).

### Was gebaut wurde

- `crates/companion-core/src/overlay/wards.rs`: neben `update` (Ticket 16) jetzt die Anzeigeseite, `WardsModel::build(state, live, lang, items, champions, versions)` mit `PlayerRow` und `Cell` (`Untrackable`, `Unknown`, `Empty`, `Used`): `None`, solange das Panel versteckt ist (letzter `live`-Payload nicht `inGame === true`, wie `renderWards`, oder keine Zeile im Roster); Titel, Hinweis, Limitations-Text, Label je Feld (`aria-label` und `title` des JS) und die Bildadressen. Untrackable schlägt Unknown, ein Feld mit `used == 0` bleibt leer (kein Icon, keine sichtbare 0).
- `crates/companion-core/src/items/db.rs`: ursprünglich `ItemDb::item_icon_url` und `ItemDb::champion_icon_url`; mit der Nachbesserung (Review) entfernt, die Adressen kommen jetzt aus den Funktionen des Item-Diff-Panels (`item_diff::view::item_icon_url` und `portrait_url`, `AssetVersions`).
- `crates/companion-overlay/src/store.rs`: `OverlayState` trägt `WardState` und faltet in `apply` jeden `live`-Tick sofort (`observe_wards`), also unter dem Lock, unter dem die Pipe die Events anwendet, nicht im Frame. Ein Payload, den niemand lesen kann, ist kein Tick und lässt den Zustand, wie er war; die neue Spielsitzung erkennt `update` an der `sessionKey` (ward-counter.js:114).
- `crates/companion-overlay/src/panels/wards.rs`: `paint`, `plate_size` und die Maße des `.ward-counter` aus `ui/overlay.html:181-198` (140 px, Rand 1, Padding 8, Titel 14/18 px fett, Hinweis 10/14 px, Liste 12/4 px, Zeile 32 px plus 12 px Abstand, Badge 11/14 px); die Farben sind die Tokens, die das CSS nennt, aus `Theme` (`Colors::from_theme(ctx.theme)`), und `tests/panel_wards.rs` liest CSS und `themes.css` und vergleicht jedes Maß und jede Farbe.
- `crates/companion-overlay/src/app.rs`: das Model wird pro Frame aus Store und Katalog gebaut, die Platte vor dem Platzieren gemessen (`self.sizes`), das Panel in seinen Slot gezeichnet; ein verstecktes Panel zeichnet nichts, auch keinen Platzhalter. `panels/mod.rs`: eine Zeile.
- Orakel: `tools/oracle/cases/overlay_wards_panel.mjs` schneidet `renderWards` aus `ui/overlay.js` und lässt es zusammen mit dem echten `ward-counter.js` (`update` und `render`), `dom.js`, `shared.js` und `i18n.js` gegen ein kleines Fake-DOM laufen; ein Fall spielt `live`-Ticks wie der Listener (erst `update`, dann `renderWards`) und hält fest, was `#wards` nach dem letzten zeigt. Das Golden `overlay_wards_panel.json` hat 74 Fälle (versteckt, Feld je Zustand, Team und Reihenfolge, neue Sitzung, Portraits, Katalog und Patch, drei verschiedene Patches, fehlgeschlagene Item-Tabelle, Namen, Sprachen). `crates/companion-core/tests/overlay_wards_panel.rs` reproduziert sie und prüft Icon-Patchreihenfolge, Portrait-Slug und Portrait-Patch einzeln.
- Kittest `crates/companion-overlay/tests/panel_wards.rs` (47 Tests): Tick-Folge Kauf, Platzierung, Verkauf, Support-Item (`a_purchase_a_placement_a_sale_and_a_support_item_play_out_in_order`), Folge zwischen zwei Frames, Sitzungswechsel, Zähler über jedes Gate, Texte und Felder per AccessKit, Maße, Bilder, Shell (Schalter, Hold, Master, Sprache, Katalog später, Position, Klemme) und fünf Snapshots `wards_running-game`, `wards_first-sight`, `wards_unknown-and-excluded`, `wards_german`, `wards_images-pending`.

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

- Das Model liegt in `companion-core` (Spec, Muster Schritt 2), das egui-Panel zeichnet nur. `paint` hat wie `next_buy::paint` einen vierten Parameter `&IconCache`, gibt die Platte als `Rect` zurück und nutzt `PanelCtx` für das Theme: das `.ward-counter` hat eine eigene opake Platte und nimmt die Tokens des Terminal-Blocks (`--bg2`, `--line`, `--card`, `--bg`, `--text`, `--muted`), nicht die transluzente Plate des Themes; der CSS-Vergleich im Test wie bei Next Buy (ursprünglich mit lokalen Hexwerten in `Colors::css()`, seit der Nachbesserung aus `Theme`).
- Das Portrait folgt `metaVersion || version` und die Bildadressen kommen aus Champion-Tabelle und Asset-Versionen des Katalogs, nicht aus der `ItemDb` (ursprünglich mit dem neuesten Patch als Ersatz und beiden Bildern abhängig von der Item-Tabelle; behoben in der Nachbesserung, siehe dort).
- Dateien über die Ticketliste hinaus: `crates/companion-core/src/overlay/wards.rs` und `src/items/db.rs` (Model, zwei Adressfunktionen), `crates/companion-overlay/src/app.rs` und `src/panels/mod.rs` (Verdrahtung, je ein eigener Block), `crates/companion-core/tests/overlay_wards_panel.rs`, `tests/golden/overlay_wards_panel.json` und `tools/oracle/cases/overlay_wards_panel.mjs` (Golden aus dem laufenden JS). `CHANGELOG.md` und `STATE.md` bleiben unberührt, keine neue Dependency.
- Der Verschiebemodus ist nicht angefasst (Ticket 69): die Shell zeichnet dort wie bisher den Rahmen mit dem Namen; kein Test pinnt, was dort steht.

### Offen bis Push

- Die fünf Snapshots sind Lavapipe-Bilder von Linux; auf Windows kann das Glyphenraster abweichen. Windows-Laufzeitverhalten gibt es für dieses Panel nicht zu prüfen: der Store läuft in der Pipe-Schleife von `main.rs` über `apply_event`, nur per Cross-Clippy gebaut.
- Beim Merge (erledigt, siehe „Integration"): Ticket 29 (Champion-Slot im Katalog) und Ticket 30 (`meta_version`, Asset-Versionen im Katalog) ändern `catalog.rs` und `items/db.rs` ebenfalls. Ticket 68 hält Wards schon auf `Freshness::None` und ohne Evidenzstrom; `the_counter_lives_on_without_a_fresh_event` bleibt gültig.
- Beobachtung außerhalb des Tickets (erledigt, siehe „Nachbesserung"): `Theme::terminal().muted` war `#a0a0b0` (Basiswert aus `tokens.css`), der Terminal-Block in `themes.css` setzt `--muted: #8c8c8c`.

### Gates (Stand vor der Nachbesserung; die aktuellen stehen unter „Integration")

- `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, Tests der vier neutralen Crates und der Dioxus-Crate; 51 Testbinaries ok; `companion-core` `overlay_wards_panel` 4 passed über 65 Golden-Fälle, `overlay_a` 7 passed; `companion-overlay` `panel_wards` 43 passed).
- `scripts/gates.sh win` Exit 0 (clippy `-D warnings`, `x86_64-pc-windows-gnu`, Workspace `--all-targets --all-features` und `companion-app`).
- `scripts/gates.sh js` Exit 0 (`npm test` und `oracle:check`) und `node tools/oracle/run.mjs --check` Exit 0: `overlay_wards_panel.json ok (65 cases)`, `overlay_wards.json ok (72 cases)`; `ui/*.js` unverändert.
- `live` nicht gelaufen: keine Fixture, keine Playwright-Datei und kein `ui/`-Code geändert.

### Nachbesserung (Review)

- [major] Theme: `panels/wards.rs` nimmt die Farben über `Colors::from_theme(ctx.theme)` aus den Terminal-Tokens von `theme.rs` (neu `Theme::bg2`; `--line`, `--text`, `--muted`, `--card`, `--bg` waren da) statt aus lokalen Hexwerten, die Platte bleibt opak; `Theme::terminal().muted` war `#a0a0b0` gegen `--muted: #8c8c8c` im Terminal-Block von `themes.css` und ist `#8c8c8c` (kein Panel las `theme.muted`, alle Snapshots unverändert grün, keiner neu erzeugt); `tests/theme.rs` prüft `bg2`, `muted` und `line` jetzt gegen den Terminal-Block, `the_panel_takes_its_colours_from_the_theme_it_is_given` belegt mit einem Theme aus lauter eigenen Werten, dass Platte, Rand, Felder, Badge, Titel, Hinweis, Zähler und Strich aus dem übergebenen Theme kommen. Mutationsproben: festes `#8c8c8c` für `muted` im Panel, Platte und Rand vertauscht, Panel ignoriert `ctx.theme`, `Theme::muted` zurück auf `#a0a0b0`: je rot.
- [major] Porträts mit `metaVersion || version`: `WardsModel::build(state, live, lang, items, champions, versions)` baut Portrait und Icon mit `portrait_url` und `item_icon_url` des Item-Diff-Panels (jetzt `pub(crate)` in `item_diff/view.rs`) über `catalog.champions()` und `catalog.asset_versions()` (`app.rs` liest beide einmal je Frame für alle Panels); `ItemDb::item_icon_url`, `ItemDb::champion_icon_url` und `DDRAGON_CDN` in `items/db.rs` sind entfernt (nur Ticket 31 benutzte sie). Golden: `tools/oracle/cases/overlay_wards_panel.mjs` kennt `versions` und `catalog: "meta-only"`, neun neue Fälle `patches-differ-*` und `items-failed-*` (Golden 65 auf 74 Fälle); Shell-Test `the_shell_names_the_images_after_the_three_patches_of_the_catalog` (16.18.1, 16.17.1, 16.16.1 ergeben drei verschiedene Adressen). Mutationsprobe: `metaVersion` im Wards-Model gestrichen: rot (Golden `patches-differ-portrait-takes-the-meta-patch` und fünf weitere, `a_champion_portrait_needs_the_slug_and_the_champion_patch`), ebenso im Shell-Aufruf (`the_shell_names_the_images_after_the_three_patches_of_the_catalog`).
- [major] Porträts und Icon unabhängig von der Item-Tabelle: die Porträts brauchen nur Champion-Tabelle und Patch, das Icon `items?.[id]?.assetVersion || itemVersion || version` nur einen Patch. Tests: Golden `items-failed-*` (Items scheitern, Meta gelingt), `the_portraits_do_not_wait_for_the_item_table` (core) und die Shell-Tests `a_failed_item_load_takes_neither_the_portraits_nor_the_icon_with_it` (Porträts da, Icon da, soweit eine Version bekannt ist) und `without_any_patch_for_items_only_the_portraits_are_there` (nur Meta-Patch bekannt: Porträts da, Icon wartet). Abhängigkeit: der neueste Manifest-Patch ohne Item-Tabelle ist an Ticket 67 übergeben; bis dahin kennt der Katalog nach einem fehlgeschlagenen `get_item_db` nur den Meta-Patch (`get_static_meta` trägt `version`), das Icon fehlt dann, die Zahl bleibt (Doc-Kommentar an `WardsModel::build`). Mutationsproben: Porträts nur mit Item-Tabelle, Icon nur mit Item-Tabelle (Model und Shell-Aufruf): je rot.

### Integration (Orchestrator-Auftrag)

Merge von `rewrite/p0-fundament` (Tickets 29, 30, 68) in `rewrite/t31`; keine Funktion ist verloren gegangen, jeder Block steht in einer Fassung, die beide Seiten behält.

- `crates/companion-overlay/src/app.rs`: Imports, Modell-Bau, Größenmessung, Zeichnen und `paint_*_at` von Skills, Item-Diff (29/30) und Wards (31) stehen nebeneinander; das Wards-Model liest dieselbe Item-Tabelle, Champion-Tabelle und `asset_versions()` wie das Item-Diff-Panel, die Uhr (`evidence_now`) und die Frische (`Panel::freshness`) aus 68 sind unberührt.
- `crates/companion-overlay/src/panels/mod.rs`: `pub mod skills;` und `pub mod wards;` nebeneinander.
- `crates/companion-overlay/src/store.rs`: `observe_wards` (31) und `apply_relic_timers` (Phasen-Branch) bleiben beide als eigene Methoden stehen, der Aufruf von `observe_wards` im `Live`-Zweig von `apply_with` hat keinen Konflikt und stempelt auf der Uhr aus 68.

Gates im Worktree, alle Exit 0: `cargo check --locked -p companion-overlay --all-targets`, `scripts/gates.sh rust` (1339 Tests passed, 0 failed), `scripts/gates.sh win`, `scripts/gates.sh js` (720 Node-Tests passed) und `node tools/oracle/run.mjs --check` (`overlay_wards_panel.json ok (74 cases)`).
