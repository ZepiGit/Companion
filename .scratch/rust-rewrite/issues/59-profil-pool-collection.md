# 59 — Dioxus: Profil, Champion-Pool und Collection
Status: resolved
Blocked by: 58
Phase: P5
Type: task

## Ziel
Die Sub-Tabs „Pool" und „Collection" zeigen Champion-Statistiken aus der Historie und die Sammlung aus Skins, Icons, Wards und Emotes mit Lightbox wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/profile-view.js:1660-2200` (Pool), `:2330-2983` (Collection, Lightbox, Seltenheiten)
- Tests: Pool- und Collection-Fälle in `tests/preview/profile-v2-contract.spec.js`

## Ändere/Erzeuge
- `crates/companion-ipc/src/payloads.rs` (Collection)
- `crates/companion-app/src/profile/{pool,collection,lightbox}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Pool: `champion_summary_from_matches` aus `companion_core::profile`; aufklappbare Zeilen.
2. Collection: `get_collection(puuid, catalog)`; Ward- und Emblem-Bilder über `get_collection_asset` (liefert eine data-URI); Seltenheitsfarben über die Tokens `--rarity-*`.
3. Lightbox mit Tastatursteuerung und Fokusfalle.

## Orakel
Pool- und Collection-Fälle im Paritäts-Manifest (inklusive axe). Mutationsprobe an der Seltenheits-Zuordnung.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- `profile-v2-contract.spec.js` ist vollständig im Manifest und grün.
- Commit `feat(app): add champion pool and collection`.

## Grenzen
Bilder nur von den erlaubten Hosts.

## Answer

### Was gebaut wurde

**companion-core** (rein; Uhr, Sprache und Katalog als Argument):
- `profile_pool`: Zeilen und Detail-Panel des Champion-Pools (`championPoolView`, `championPoolDetail`) — `ChampionPerformance` (tolerante `Field`-Zeilen, `wins` als explizites `null`), `pool_rows`, `pool_detail`, `row_key_toggles` (Enter/Leertaste, nie Wiederholungen). Baut auf `profile_aggregate_kda`, `stats_winrate`, `winrate_class`, `fmt_compact`, `profile_time_ago` (= `relative_time`) und `match_result`/`queue_label` der Historie auf; `pool_match_excluded` ist jetzt die eine Regel der Augment-Queues für `pool_matches` und das Panel.
- `profile_collection::{data, rarity, collator, view, lightbox}`: getypte Antwort von `get_collection` (`Collection`, `SkinEntry`, `InventoryEntry` mit nackter ID oder Objekt), `Rarity` + `rarity_bucket` (Name „Prestige…“ vor Token, `\b` nur ASCII), `Collator` (Rang-Tabelle des WebViews wie bei den Champs-Listen, sonst Wurzelordnung — nie gemischt), `page_view` (Top-Leiste, Rail, Kopf, Gruppen, Karten, Leerzustand als reine Funktion des `ViewState`), `ViewState` mit den Übergängen (`toggle_show_all` …), `allowed_image_url` (nur `https` auf den CSP-Hosts, ohne Zugangsdaten/Port), `lightbox_view`, `key_action`/`key_table`.
- Kleine Eingriffe: `Field`-Leser (`int`, `num`, `text`, `flag`, `records`) `pub(crate)`; `queue_label` und `builds_model::locale_compare` öffentlich.

**companion-ipc**: `payloads/collection.rs` (`GetCollectionArgs` mit explizitem `null` für Konto und Katalog, `GetCollectionAssetArgs`, Re-Exporte der Core-Typen); `ProfileStatsPayload.champion_performance` ist jetzt `Vec<ChampionPerformance>` statt roher Zeilen.

**companion-backend**: zwei Tests, die die Fixtures der IPC-Crate aus dem **echten Produzenten-Code** schreiben und vergleichen (`UPDATE_IPC_FIXTURES=1` schreibt neu): `collection_answers_are_the_fixtures_of_the_ipc_crate` (`parse_collection_skins`, `catalog_from_meta`, `enrich_inventory_ids`; mit Metadaten, offline, leer) und `champion_performance_rows_are_the_fixture_of_the_ipc_crate` (echte SQLite-Zeilen, `wins: null` bei unbekanntem Ergebnis). Die Roundtrip-Tests der IPC-Crate lesen dieselben Dateien.

**companion-app** (`profile/`):
- `collection_state.rs` (Dioxus-frei): offene Seite (`Page`: Steuerung, Daten, Katalog, Katalog-Schnappschuss, Render-Zähler), Session-Cache je (Konto, Katalog) wie `collectionCache` (auch Fehler), `begin_page`/`finish`/`toggle_show_all` und die Ketten `run_fetch`/`run_ward` über `ProfileHost`. **Identität:** jede Anfrage hat eine Nummer; je Cache-Schlüssel zählt nur die neueste (ein überholter Treffer **und** Fehler wird verworfen, ohne Cache und ohne Anzeige); die Antwort erreicht nur die Seite, die gefragt hat; jede Ward-Karte ist Gastgeber ihrer Anfrage (`WardImages`: eine Antwort für eine entfernte Karte wird verworfen, `Ok` wie `Err`).
- `collection.rs`: Seite, Top-Leiste, Rail, Suche (150 ms Debounce, Eingabe ohne `value`, weil der Renderer ein gebundenes `value` bei jedem Render zurückschreibt), Champion-Chips, Inhalt, Skin-/Plain-Karten, `WardEmblem`. Bildquellen entstehen an den Render-Grenzen der alten Seite: die Seite hält den Katalog ihres letzten Renders (Steuerung ändert sich, Daten kommen an), spätere Meta bewegt keine vorhandene Quelle. Alle Bilder über `FallbackImg` (neu: `loading="lazy"`).
- `lightbox.rs`: modaler Dialog im Shell-Root (`app.rs`, wie das `<body>`-Element der alten UI, außerhalb des `container-type` der Seite). Tastatur und Fokusfalle über **eine** `document::eval`-Brücke (Capture-Listener, Tabelle aus `key_table`, Tab wird im keydown selbst angewendet, Escape stoppt das Ereignis und geht an Rust, Freigabefunktion beim Unmount, ein zweiter Einbau ersetzt den ersten). Jeder Klick schließt, der Fokus geht an die Vorschau-Schaltfläche (`data-skin-id`) zurück, falls sie noch da ist.
- `pool.rs`: Zeilen (`role=button`, `aria-expanded`/`aria-controls`, Enter/Leertaste), Panel beim ersten Öffnen gebaut und danach nur gezeigt/versteckt, Builds-Schaltfläche (`select` + `switch_tab(Recs)`, Schreibzugriff über die Schreibqueue wie beim Recap).
- Verdrahtet: `mod.rs` (Sub-Tabs ersetzen die Hüllen, `ProfileHandle` +4 Signale, `LiveHost`), `state.rs` (`ProfileHost` +3 Methoden), `app.rs` (Lightbox), `image.rs` (`loading`, `sleep_ms` crate-öffentlich), `state_card.rs` (`extra_class` für `profile-state` am Leerzustand), `web_hooks.rs` (Test-Hooks `LolData.champs` und `profileBackgroundUrl`, Letzteres fragt die echte Rust-Funktion und liefert ein Promise).

**Orakel und Tests:**
- `tools/oracle/cases/_profile_window.mjs` (jsdom mit echtem `shared.js`, `dom.js`, `i18n.js`, `profile-view.js`; Timer von Hand, `Date.now` fest, `localeCompare` unter en-US), `profile_pool.mjs` (**59** Golden-Fälle: DOM der echten `championPoolView`/`championPoolDetail`, inkl. de/ko, Tastatur, Builds-Knopf, der Fall aus `profile-data.test.mjs`), `profile_collection.mjs` (**112** Golden-Fälle: Rarity, Splash-URL, Seiten-Sitzungen mit Klicks, Eingabe und Debounce, Katalog-/Fehler-/Spät-Antworten über gehaltene Antworten, Ward-Hydration, Lightbox mit Tastatur, Klicks, Fokus und Ereignisfluss). Alle Texte sind die echten Übersetzungen.
- `tests/profile_pool.rs` (4), `tests/profile_collection.rs` (9, darunter 88 Seiten-Sitzungen und alle Lightbox-Fälle gegen das Golden; Token-Test gegen `ui/tokens.css`/`ui/profile.css`), `companion-ipc/tests/collection_roundtrip.rs` (9), `profile/collection_tests.rs` (17 Ketten-Tests: Phasen und `get_collection`-Aufrufe aller 88 aufgezeichneten Sitzungen gegen das Golden, dazu die Identitätsregeln), `profile/collection_ssr_tests.rs` (16: Pool, Seite, Zustände, i18n aller `data-i18n` in en/de/es/ko, Lightbox, späte Meta für Pool und Seite), vier Tests in `lightbox.rs` (Skript, Tabelle, Freigabe).
- `tests/preview/next/collection.spec.js` (**29** Tests gegen den Dioxus-Build: Pool-Tastatur/Laden/Leer/Fehler/Überlauf/axe, Session-Cache, Defaults je Öffnung, Debounce, Reset, Chips, Katalog einmal, Katalog-Karte, Katalog-Fehler, späte Antworten, Fehler-/Leerzustand, Inventare, Ward-Emblem je Karte, verworfene und fehlgeschlagene Emblems, erlaubte Hosts, Lightbox-Klicks/Fokusfalle/Escape/Mehrfachöffnen/über allen Tabs/axe, Überlauf und axe je Kategorie und Viewport, Sprache). `profile-v2-contract.spec.js` steht jetzt mit **`"all"`** im Manifest (11 Fälle, unverändert, inkl. axe): der Originalfall `profile skin background …` liest `LolData.champs`/`profileBackgroundUrl` und läuft über die neuen Test-Hooks.

### Rot-Belege und Mutationsproben

Rot zuerst: `profile_pool.rs` ohne Modul (`E0432 unresolved import companion_core::profile_pool`); für die Sammlung wurde das Modell vor dem Test geschrieben, die Rot-Belege sind deshalb (a) Modul vorübergehend aus dem Baum (`E0433/E0432 cannot find profile_collection in companion_core`, ebenso `payloads::collection` in der IPC-Crate), (b) die ersten Läufe des Golden-Tests deckten echte Modellfehler auf (ein Ward mit Bildpfad bekam zusätzlich ein Monogramm; JS zeichnet es nur ohne Bild) und eine Abweichung des Alt-Verhaltens (die „Angezeigt“-Zahl der Rail, siehe Abweichung 3), (c) die Ketten-Tests liefen erst rot (zwei Fehlschläge), (d) der erste Lauf von `next/collection.spec.js` fand einen **echten Fehler**: die Suche wurde beim Tippen zurückgesetzt (Dioxus schreibt `value` bei jedem Render neu) — behoben, siehe `SearchBox`.

Mutationsproben (je Mutation rot, danach zurückgesetzt; das Skript prüft vorher, dass die Stelle genau einmal vorkommt, und danach den Dateiinhalt):

| Mutation | roter Test |
|---|---|
| Prestige-Wortgrenze entfernt | `the_rarity_of_a_skin_reproduces_the_js_golden` |
| unbekanntes Token → Epic statt Rare | `the_rarity_of_a_skin_reproduces_the_js_golden` |
| Reihenfolge Ultimate/Prestige vertauscht | `the_page_reproduces_the_js_golden_for_every_state_of_its_controls` |
| Klasse `epic` → `purple` (Token `--rarity-epic`) | `every_rarity_class_has_its_gem_rule_and_its_colour_token_in_the_stylesheets` |
| Anfragen-Guard (nur die neueste Anfrage je Schlüssel) entfernt | `an_older_answer_never_replaces_a_newer_one_ok_or_err`, `a_late_success_never_replaces_a_newer_failure` |
| Seiten- **und** Anfragen-Identität entfernt | `an_answer_for_a_replaced_page_reaches_the_new_one_only_through_its_own_request` |
| Ward-Karten-Identität (`live.contains`) entfernt | `an_emblem_answer_for_a_card_that_is_gone_is_dropped_ok_and_err`, `each_card_asks_for_itself…`, `a_ward_answer_that_arrives_after_its_card_left_is_dropped` |
| Tab nicht mehr auf die Fokus-Aktion gelegt (Tabelle) | `the_keys_of_the_lightbox_are_one_table_the_script_reads`, `the_lightbox_reproduces_the_js_golden` |
| Skript fokussiert nicht mehr | `lightbox::tests::tab_is_applied_inside_the_keydown_and_escape_is_the_only_round_trip` |
| Skript hört in der Bubble-Phase | `lightbox::tests::the_listener_runs_before_the_page_and_goes_away_with_the_dialog` |
| Escape stoppt das Ereignis nicht mehr | `lightbox::tests::tab_is_applied_inside_…` |
| ganzer Tab-Zweig aus dem Skript, **im Browser** (Dioxus-Build neu gebaut) | `profile-v2-contract.spec.js › collection lightbox traps focus…` (`Expected: focused, Received: inactive`) |
| unbekanntes Ergebnis als 0 Siege (`stats_winrate`) | `the_pool_reproduces_the_js_golden` |
| `null` wie fehlender Schlüssel gelesen (`Field::read`) | `the_pool_rows_of_the_producer_roundtrip_with_their_explicit_null`, `an_explicit_null_stays_a_null_and_a_missing_key_stays_missing` |
| Host-Allowlist: jeder https-Host | `only_the_hosts_of_the_content_security_policy_pass_as_image_sources`, `an_image_from_a_foreign_host_never_becomes_a_source` |

Überlebende Mutante: nur eine der beiden Antwort-Prüfungen der Seite zu entfernen (Seiten-Nummer **oder** Anfragen-Nummer). Beide schützen dasselbe, weil eine Anfragennummer genau eine Seite bezeichnet (äquivalente Mutante); beide zusammen entfernt wird sofort rot (Zeile 2 dieser Gruppe).

### Zuordnung der Fälle

**`tests/preview/profile-v2-contract.spec.js`** (11 Fälle, alle im Manifest, `"all"`, grün gegen `next`):

| Spec-Fall | neue Stelle |
|---|---|
| overview v2 classifies every touchpoint, client windows, match detail v2 | unverändert im Manifest (Ticket 57/58) |
| profile skin background uses the Data-Dragon slug | unverändert im Manifest; `LolData.champs`/`profileBackgroundUrl` sind Test-Hooks, die die Rust-Funktion `Assets::profile_background_url` fragen; der Produktivpfad steht in `next/profile.spec.js` (Slug-Test) und im Golden `assets_url` |
| collection v2 classifies filters, groups by rarity, and shows the catalog | unverändert im Manifest; Golden `fixture-group-rarity`, `fixture-show-all`, `fixture-show-all-search`; SSR `the_page_has_the_controls_of_the_old_contract_with_exact_counts` |
| collection lightbox traps focus, closes with Escape, and restores focus | unverändert im Manifest; Golden `lightbox-*` (19 Fälle); `next/collection.spec.js` (Klicks, Escape-Fluss, Mehrfachöffnen) |
| champion pool rows expand to detail panels … | unverändert im Manifest; Golden `fixture-stats-open-all`, `fixture-stats-toggle`, `builds-shortcut` |
| collection grid holds 5–8 skin card tracks per row | unverändert im Manifest (gleiches CSS) |
| profile v2 has no horizontal overflow (2) | unverändert im Manifest (Sammlungs-Teil jetzt dabei); `next/collection.spec.js` zusätzlich je Kategorie |
| profile v2 overview and collection have no axe violations | unverändert im Manifest; `next/collection.spec.js` zusätzlich Pool (offene Panels), Lightbox, jede Kategorie bei zwei Viewports |

**`ui/tests/profile-data.test.mjs`:** `champion pool shows one aggregate and recent eligible games across queues` → Golden `node-pool-aggregate` (dieselben Zeilen und Spiele; Namen, fünf Spiele, kein `.cp-wr` bei `wins: null`, `0%`, ein Stat bei `csPerMin: null`, `–/–/–`) plus `pool_match_excluded` in `profile.rs`. Die übrigen Fälle der Datei gehören zu 57/58.

**`ui/tests/released-interactions.test.mjs`** (`late CDN preserves own profile pool/collection interaction`): `a_catalog_that_arrives_late_moves_no_pool_row_and_changes_no_open_panel`, `a_catalog_that_arrives_late_moves_no_image_until_the_page_renders_again`; Unterregister und Fokus bleiben, weil das Rendern an Ort und Stelle patcht.

### Abweichungen

1. **Dateien außerhalb der Ticketliste:** `companion-core` (`lib.rs`, `profile.rs`, `profile_history/{data,row}.rs`, `builds_model{,/champions}.rs`, Tests, Golden), `companion-backend` (`game_watcher.rs`, `match_history.rs`: nur Tests), `companion-ipc` (`lib.rs`, `payloads.rs`, `payloads/profile.rs`, Tests, Fixtures), `companion-app` (`app.rs`, `image.rs`, `state.rs`, `state_card.rs`, `profile/{mod,web_hooks,test_support,ssr_tests}.rs`, `collection_state.rs` und die Test-Dateien), `tools/oracle/cases/` (drei neue Module). Keine neue Dependency, `Cargo.lock` unverändert.
2. **Pool-Quelle:** die Pool-Zeilen sind `stats.championPerformance` aus `get_profile_stats` (so baut `championPoolView(statsData)` sie), nicht `champion_summary_from_matches`. Das ist die Meistgespielt-Karte der Übersicht (Ticket 57) und liest das Client-Fenster; der Pool hat Werte (CS/min, Schaden/min, Stichproben), die sie nicht kennt. Der Pool braucht keine eigene Ladekette: er liest die Aggregate, die die Übersicht mit Session- und Render-Nummer lädt (überholte Antworten erreichen ihn nie).
3. **Rail-Zähler „Angezeigt“ live:** die alte Seite baut die Rail nur bei Kategorie- und Gruppenwechsel; die „Angezeigt“-Zahl bleibt bei Icons/Wards/Emotes beim Suchen veraltet stehen (6 bei einer Karte). Der Port zeigt die tatsächliche Kartenzahl. Der Golden-Vergleich ersetzt genau diesen Wert und sagt es im Test.
4. **Fehlgeschlagener Katalog:** wie im JS ist die Liste dann leer (`showAll && Array.isArray(catalogRows)` mit `[]`), obwohl der Kommentar der alten Seite „owned items stay visible“ sagt. Aufgenommen und übernommen, als Beobachtung (D-46), nicht korrigiert.
5. **Fehler bleiben im Session-Cache** (auch ein fehlgeschlagenes `get_collection` wird in dieser Sitzung nicht neu gefragt), wie `collectionCache`.
6. **Bild-Hosts:** `img` aus der Nutzlast wird nur als Quelle genommen, wenn es `https` auf Data Dragon, `raw.communitydragon.org` oder Blitz ist (alte UI: ungeprüft); Ward-Emblem-Antworten müssen `data:image/` sein (alt: jedes `data:`). Ein verworfenes `img` fällt auf Monogramm bzw. das Data-Dragon-Icon zurück.
7. **Zahlen als Strings** (`"103"`) lesen als unbekannt (JS `Number("103")`); kein Produzent schreibt so.
8. **Fokus** bleibt bei Kategorie-/Gruppenwechsel auf der Schaltfläche (die alte Seite baut sie neu und verliert den Fokus); die Suche wird nicht neu gebaut, außer beim Reset.
9. **`log("Sammlung: …")`** der alten Seite (Fehlertext in `#log`) fehlt; die Seite zeigt nur die „nicht verfügbar“-Karte.
10. **Ketten-Verhalten bei überlappenden Anfragen:** beantworten sich zwei Anfragen desselben Schlüssels außer der Reihe, gewinnt die neuere (JS: die zuletzt eingetroffene). Das ist die verlangte Regel „überholte Antwort verwerfen“.
11. **Port:** `NEXT_BASE_URL=http://127.0.0.1:5259 NEXT_PORT=5259`.

### Offen bis Push
- Das Desktop-Backend ist noch `StubBackend`: der Windows-Build zeigt Pool und Sammlung bis dahin als Lade-/Leerzustand. Die Ketten laufen nativ im Test und im Web-Build gegen den Preview-Mock; der Windows-Build wurde nur per `cargo clippy --target x86_64-pc-windows-gnu` geprüft.
- Die `document::eval`-Brücke der Lightbox (Capture-Listener, Freigabefunktion) und der Fokus-Rücksprung sind im Browser mit Playwright belegt; ihr Verhalten in WebView2 prüft erst die Windows-CI mit einem Desktop-Backend.
- Die Rang-Tabelle des WebViews (`localeCompare` der Champion- und Skin-Namen) ist unter Chromium belegt, WebView2 nutzt dieselbe ICU, aber eine andere Systemsprache.


### Nachbesserung (Review)

Rot zuerst: für alle drei Befunde lief der neue Test gegen den alten Stand rot (Befund 1: `a_language_switch_retranslates_an_open_panel_and_the_panel_that_is_opened_again` — das geöffnete Panel zeigte `Averages` nach dem Wechsel auf Deutsch; Befund 2: `a_splash_that_gave_up_loads_again_after_a_content_rebuild_and_not_after_an_incidental_render` — der Splash blieb nach dem Gruppierungswechsel versteckt; Befund 3: `the_catalog_toggle_and_its_answer_refresh_the_content_and_not_the_champion_picker`, `a_catalog_that_is_already_cached_arrives_as_a_content_refresh_only`, `late_meta_and_then_a_catalog_toggle_change_the_content_and_not_the_champion_rail` — Rail-Chips und Porträts änderten sich beim Umschalten). Der erste Entwurf des Befund-2-Tests war grün, weil er das Porträt der Chip-Leiste statt des Splashs erschöpfte (der Splash ist der erste `error`-Listener); der Test prüft jetzt beide Bilder getrennt.

**1. Pool-Panel und Sprache.** Das Panel baute seinen Text einmal beim ersten Öffnen und behielt ihn. Jetzt ist `PoolPanel` eine eigene Komponente, die ihren Text beim Einhängen aus Daten und Katalog dieses Moments baut; `PoolEntry` hängt sie unter dem Schlüssel des Sprachcodes ein. Ein Wechsel von `uiLang_v1` (Speicher-Ereignis) hängt das Panel neu ein — offen oder geschlossen, der Öffnungszustand bleibt in `PoolEntry` —, so wie `onI18nApply` das Profil neu aufbaut und das Panel mit dem aktuellen `I18N.t` entsteht. Das Panel enthält keine Bilder, späte Meta bewegt daher keine Bildquelle; der bestehende Test `a_catalog_that_arrives_late_moves_no_pool_row_and_changes_no_open_panel` bleibt grün. Tests: SSR-Test mit dem Sprachwechsel über `apply_remote_change` (geöffnetes Panel: Überschrift, Ergebnis-Label, relative Zeiten, Builds-Knopf, Spiele-Titel deutsch; geschlossen und wieder geöffnet; geschlossen und auf Spanisch gewechselt), Playwright `an open pool panel and the panel opened again follow a language switch`.

**2. Frische Bildversuche an Neuaufbau-Grenzen.** Die Schlüssel der Karten waren `{group}-{card}`, ein Inhalts-Neuaufbau behielt also die Komponente und ihr erschöpftes `FallbackImg` (dessen Versuch nur bei Quellenwechsel neu startet). Skin- und Plain-Karten tragen jetzt `{epoch}-{group}-{card}` mit der Inhaltsnummer (`Page.build`, zählt jedes `renderContent()`), die Chips der Champion-Leiste `{picker_epoch}-{index}` mit eigener Nummer (`Page.picker_build`, zählt jedes `renderChampGrid()`). Zufällige Renderläufe von Dioxus (Rang-Tabelle der Namen kommt an, Lightbox) bumpen keine der beiden Nummern, die Versuche bleiben. (Berichtigt in Runde 2: ein Sprachwechsel gehört nicht dazu — er ersetzt das ganze Profil, siehe unten.) Tests: SSR-Test erschöpft Splash und Porträt (zwei Fehler je Bild: Anfrage und Wiederholung), rendert zufällig neu (Rang-Tabelle) — beide bleiben `img-missing` —, schaltet dann die Gruppierung — beide Bilder werden neu angefragt; Playwright `a splash that gave up loads again when a control builds the content anew` (die CDN-Anfrage wird abgebrochen, dann freigegeben).

**3. Getrennte Schnappschüsse für Inhalt und Champion-Leiste.** `Page` hält `assets` (Inhalt: Splash-URLs, Champion-Namen der Karten und Gruppen) und `picker_assets` (Chips: Namen, Porträts); `core::profile_collection::view::Env` bekam `picker_assets`, die Chips lesen nur dieses. Die Grenzen folgen dem JS: `render()` (Kategorie, Gruppierung, Reset, Datenankunft), Suche und Chip-Klick bauen beide (`renderChampGrid()` + `renderContent()`), der Katalog-Schalter und seine Antwort (auch die aus dem Sitzungs-Cache) nur den Inhalt (`render_content`, `renderContent()` allein). `collation_names` bekam beide Schnappschüsse, damit jeder Sortiervorgang seine Namen in der WebView-Rang-Tabelle findet (sonst fiele er auf die Wurzelordnung zurück). Tests: Zustandstests (Zeiger-Gleichheit der Schnappschüsse nach Umschalten, Antwort, Ausschalten, Cache; beide werden von Kategorie, Gruppierung, Suche, Chip und Reset erneuert), SSR-Test (späte Meta, dann Katalog-Schalter und Antwort: Rail-Markup unverändert, Inhalt hat die Splashes; danach Gruppierungswechsel: Porträts erscheinen), Core-Test `the_content_and_the_champion_picker_read_their_own_catalog` und `the_sorted_names_cover_the_names_of_both_catalog_snapshots`.

Mutationsproben (je Mutation rot, zurückgesetzt, Datei danach byte-gleich geprüft):

| Mutation | roter Test |
|---|---|
| Panel ohne Sprach-Schlüssel eingehängt | `a_language_switch_retranslates_an_open_panel_and_the_panel_that_is_opened_again` |
| Skin-Karten-Schlüssel ohne Inhaltsnummer | `a_splash_that_gave_up_loads_again_after_a_content_rebuild_and_not_after_an_incidental_render` |
| Chip-Schlüssel ohne Leisten-Nummer | derselbe Test (Porträt-Teil) |
| Katalog-Antwort baut beide Teilbäume | `the_catalog_toggle_and_its_answer_refresh_the_content_and_not_the_champion_picker`, `a_catalog_that_is_already_cached_arrives_as_a_content_refresh_only`, `late_meta_and_then_a_catalog_toggle_change_the_content_and_not_the_champion_rail` |
| Katalog-Schalter baut beide Teilbäume | die ersten beiden dieser Gruppe |
| Suche baut nur den Inhalt | `a_full_render_refreshes_both_subtrees_and_so_do_the_search_and_the_champion_pick` |
| Chips lesen den Inhalts-Schnappschuss | `the_content_and_the_champion_picker_read_their_own_catalog` |

Gates: `rust` (1920 Tests), `win`, `js` (720/720, `oracle:check`) und `next` je Exit 0. Neue Playwright-Tests: 2 (`next/collection.spec.js` jetzt 31; `next` 208 Tests). Die Splash-Probe läuft im Browser mit einer Ein-Skin-Antwort (sonst ändert der Gruppierungswechsel Position und URL und der Fehler träte nicht auf); mit dem alten Schlüssel wird der Test `a splash that gave up …` rot (`Received: img-missing`).


#### Runde 2

Zwei äußere Grenzen des Profils fehlten; sie gelten jetzt für das ganze Profil (Übersicht, Pool, Sammlung), nicht nur für die Sammlung.

**Berichtigung:** die Aussage der Runde 1, ein Sprachwechsel sei ein „zufälliger Renderlauf von Dioxus“, war falsch. `onI18nApply` (`ui/main.js:6126–6127`) ruft `renderProfile(displayedProfileData, displayedProfileForeign)`; das leert den Körper (`body.innerHTML = ""`, :970), setzt `activeSubtab = "overview"` (:1085) und `switchTo("overview")` (:1152). Das ist ein neuer Render des ganzen Profils. Der Sub-Tab wird nirgends gespeichert (`activeSubtab` ist eine lokale Variable von `renderProfile`).

**1. Sprachwechsel.** `ProfilePanel` merkt sich die Sprache, mit der das Fenster startet, und ruft bei jeder Änderung der validierten Sprache (`lang_of`, wie `I18N.getLang()`: ein unbekannter Code liest als Englisch, ändert also nichts) `on_language_change` (`profile/state.rs`) auf: `show_profile` mit den angezeigten Daten (neue Render-Nummer, Sub-Tab Übersicht, Aggregate wieder `Loading`, Chip erneuert) und die Detailketten (Saison-Ränge, Aggregate) starten neu, genau wie `renderProfile` sie neu startet. Ohne angezeigtes Profil (`displayedProfileData && (own || foreign)`) passiert nichts. `ProfileContent` hängt unter der Render-Nummer ein, deshalb entstehen Hero, Übersicht (Historie, Recap, Mitspieler), Pool und Sammlung neu: frische Karten, Porträts, Katalog-Schnappschüsse und Bildversuche. Das Zurücksetzen der Sub-Tabs ist die Regel der alten UI, nicht eine Eigenheit der Sammlung. Abweichung: `renderProfile` bekommt dort kein Cache-Flag (`isCached = false`), ein gespeicherter Offline-Stand verlöre beim Sprachwechsel seinen Hinweis; der Port behält die Marke, wie die Zurück-Zeile (Abweichung 7b von Ticket 57).

**2. Ankunft der Aggregate.** `main.js:1175–1178` setzt `statsLoaded = true` und ruft `renderSubview()` (auch im Fehlerfall); das leert `viewHost` (:1130) und baut den aktiven Sub-Tab neu (Übersicht: `renderOverview()`, Pool: `championPoolView`, Sammlung: `collectionView(d.puuid)` mit den Voreinstellungen). `renderSubview()` läuft außerdem bei jedem Klick auf einen Sub-Tab (`switchTo`), auch auf den aktiven. Der Port hat dafür `ProfileState::render_subview` (Zähler `subview_epoch`), aufgerufen von `set_aggregates` (die eine Stelle, an der `load_aggregates` zuweist, `Ok` wie `Err`; eine überholte Antwort kommt vorher am `is_current`-Guard nicht vorbei) und von `select_subtab` (Klick). `ProfileContent` hängt den aktiven Sub-Tab unter dem Zähler ein. Folge für Ticket 58, bewusst: die Übersicht wird bei der Ankunft der Aggregate neu gebaut, die Historie lädt dabei erneut und offene Zeilen klappen zu — die in Abweichung 4 von Ticket 58 gewählte „Eine Ladung statt zwei“ ist damit zurückgenommen, weil das JS es so tut.

**Technik:** ein Schlüssel trennt in Dioxus nur die Knoten einer Liste; ein einzelner Knoten mit Schlüssel (der Stand seit Ticket 57 für `ProfileContent`) wird bei gleicher Vorlage wiederverwendet. Beide Neuaufbauten hängen deshalb als Liste mit einem Eintrag ein (`for render in [seq] { ProfileContent { key } }`), wie schon Suchfeld und Pool-Panel. Der Sprachwechsel läuft in einem `use_effect`; die Test-Seite (`dom_tests::Page::run_effects`) führt Effekte und Aufgaben wie die Ereignisschleife eines Renderers aus.

Rot zuerst: alle neuen Tests liefen vor der Umsetzung rot (die Zustandsmethoden waren zuerst Platzhalter mit dem alten Verhalten: `select_subtab` und `set_aggregates` setzten nur ihr Feld, `on_language_change` war nicht verdrahtet). Dabei fiel auf, dass die Schlüssel auch nach dem Einbau wirkungslos waren, solange sie an einem einzelnen Knoten hingen (Pool-Zeile blieb offen) — daher die Listenform. Tests (`profile/lifecycle_tests.rs`, 11): Sprachwechsel mit offener Sammlung, erschöpften Bildern und später Meta (Sub-Tab Übersicht, neue Render-Nummer, beim Wiederöffnen frische Karten, Porträts, Versuche und die Quelle des neuen Katalogs), Pool und Übersicht nach dem Sprachwechsel, kein Neurender bei unbekanntem Code oder gleicher Sprache, nichts bei fehlendem Profil, Hero und Übersicht bauen sich neu, Ankunft der Aggregate bei offener Sammlung (Gruppierung zurück auf Champion, frische Bilder mit dem Katalog von jetzt, neue Seite), bei Pool (Zeile wieder zu) und Übersicht (Recap/Historie frisch), Klick auf den aktiven Sub-Tab, Ketten-Test (`Ok`, `Err`, überholt), `on_language_change` startet die Detailketten. Playwright: `the aggregates arriving late build the open sub-view anew …` (verzögerte `get_profile_stats`) und `a language change replaces the whole profile and returns to the overview`.

Mutationsproben (je Mutation rot, zurückgesetzt, Datei byte-gleich geprüft):

| Mutation | roter Test |
|---|---|
| Effekt ruft `on_language_change` nie | die drei Sprachwechsel-Tests der Sammlung/des Pools und `…names_no_other_language…` |
| Sub-Tab-Klick rendert den Sub-Tab nicht | `a_click_on_the_active_sub_tab_builds_the_sub_view_anew` |
| `set_aggregates` rendert den Sub-Tab nicht | drei Tests der Ankunft (Sammlung, Pool, Kette) |
| Sammlung / Pool / Übersicht nicht unter dem Zähler eingehängt | `the_arrival_of_the_aggregates_replaces_the_open_collection…`, `…also_replaces_the_pool…` bzw. `…builds_the_overview_anew` |
| `ProfileContent` nicht unter der Render-Nummer eingehängt (überlebte zuerst; Test `a_language_change_on_the_overview_builds_the_hero_and_the_overview_anew` ergänzt) | dieser Test |
| überholte Aggregat-Antwort rendert den Sub-Tab | `the_aggregates_render_the_sub_view_when_they_arrive_ok_or_failed_and_not_when_overtaken` |
| Sprachwechsel startet keinen neuen Render (`Shown` ohne `show_profile`) | vier Tests |

Der Playwright-Test der Runde 1 `an open pool panel … follow a language switch` ist an die Regel angepasst (`a language switch closes the pool with the whole profile, and the pool opened again is German`). Gates: `rust` (1931 Tests), `win`, `js` (720/720, `oracle:check`) und `next` (210 Tests) je Exit 0.

CHANGELOG-Zeile: - **Champion-Pool und Sammlung (Ticket 59):** der Profil-Tab der Dioxus-App zeigt den Champion-Pool (aufklappbare Zeilen mit Mastery, Durchschnitten, letzten Spielen und Builds-Sprung) und die Sammlung aus Skins, Icons, Ward-Skins und Emotes mit Suche, Champion-Auswahl, Gruppierung nach Champion oder Seltenheit (`--rarity-*`), „Alle Skins“-Katalog und Splash-Lightbox mit Tastatursteuerung und Fokusfalle. Die reine Logik liegt in `companion_core::profile_pool` und `::profile_collection` (59 und 112 Golden-Fälle aus dem laufenden `ui/profile-view.js` in jsdom), die Payloads in `companion_ipc` (Roundtrip gegen Fixtures, die die Produzenten-Tests des Backends schreiben; `wins: null` bleibt `null`); jede Ladekette trägt eine Anfragennummer: eine überholte Antwort wird verworfen (`Ok` wie `Err`), eine Antwort erreicht nur die Seite und die Ward-Karte, die gefragt hat, und der Sitzungs-Cache nimmt nur die neueste Anfrage je Schlüssel auf. Bildquellen entstehen einmal je Render (späte Meta bewegt keine Karte), Bilder kommen nur von den erlaubten Hosts. **Warum:** Pool und Sammlung laufen ohne JS gegen dieselben Daten wie die alte UI; die Lightbox hält Tab und Escape über eine `document::eval`-Brücke, die in beiden Renderern gilt und beim Schließen ihren Listener entfernt. **Gates:** `rust` (1912 Tests), `win`, `next` (206 Tests; `profile-v2-contract.spec.js` jetzt vollständig im Manifest, inklusive axe, dazu 29 neue) und `js` (720/720, `oracle:check`) je Exit 0; Mutationsproben an Seltenheits-Zuordnung, Anfragen-Guards und Lightbox-Fokusfalle (auch im Browser) rot und zurückgesetzt. Offen bis Push: Desktop-Backend (Stub), WebView2-Verhalten der Eval-Brücken.
