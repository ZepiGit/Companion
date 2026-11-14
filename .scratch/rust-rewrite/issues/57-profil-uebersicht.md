# 57 — Dioxus: Profil, Übersicht und Konten
Status: resolved
Blocked by: 47, 18
Phase: P5
Type: task

## Ziel
Der Profil-Tab zeigt Identität, aktuelle und frühere Saison-Ränge, LP-Verlauf, Recap, wiederkehrende Mitspieler und den Konten-Umschalter mit Suche wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/profile-view.js:1-420` (Konten, Cache, Listener `summoner`, `match-history`), `:2200-2260` (Sub-Tabs, LP-Verlauf), `ui/profile.css`
- `ui/main.js:860-1170` (`profileRecap`, `get_season_ranks`, `get_profile_stats`, `get_rank_history`)
- Tests: `ui/tests/lp-history.test.mjs`, `profile-data.test.mjs`, `tests/preview/profile-v2-contract.spec.js`, `profile-repair.spec.js`

## Ändere/Erzeuge
- `crates/companion-ipc/src/payloads.rs` (Profil, Ränge, Stats, Rank-History)
- `crates/companion-app/src/profile/{mod,identity,ranks,lp_chart,recap,teammates,accounts,search}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Sub-Tabs `overview | pool | collection` mit den ids `#profile-subtab-btn-*`.
2. Daten: `get_profile`, `get_profile_for`, `get_season_ranks`, `get_profile_stats`, `get_rank_history`; `null` bedeutet „Client getrennt" und zeigt die passende Zustandskarte (DECISIONS D-27).
3. Konten: eigenes Konto, Favoriten, zuletzt angesehen (`profile_own_account_v1`, `profile_favorites_v1`, `profile_recent_accounts_v1`), Cache je PUUID (`profile_cache_v1_<puuid>`), Suche über `search_summoner`.
4. LP-Sparkline als SVG aus `seed_rank_history_from_ranked`.
5. Reihenfolge Identität vor Rängen und die Karten-Einfassung so, wie `profile-repair.spec.js` sie prüft.

## Orakel
Übersichts-Fälle beider Specs im Paritäts-Manifest; Roundtrip-Tests; SSR-Tests. Mutationsprobe an der `null`-Behandlung.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für die Übersichts-Fälle aus `profile-data.test.mjs` und `lp-history.test.mjs`.
- Commit `feat(app): add the profile overview and account switcher`.

## Grenzen
Nur lokale und öffentliche Daten wie heute; keine neue Quelle.

## Answer

### Was gebaut wurde

**companion-core** (`companion_core::profile_overview`, rein, Uhr und Speicher als Argument):
- `accounts`: eigenes Konto, Favoriten, zuletzt angesehen (LRU 12, Eviction nimmt den Snapshot mit, außer bei Favorit und eigenem Konto), Profil-Snapshots (`{...data, puuid, cachedAt}`, 900 000-UTF-16-Grenze) über die Naht `StringRead`/`StringStore`. Die gespeicherten Strings sind byte-gleich zur alten UI (`profile_own_account_v1`, `profile_favorites_v1`, `profile_recent_accounts_v1`, `profile_cache_v1_<puuid>`).
- `ranks` (Rang-Karte, Saison-Streifen), `lp_chart` (Sparkline-Geometrie als typisierte SVG-Formen), `sidebar` (Meistgespielt, Mitspieler, Recap samt Summary), `clock` (Jahr in UTC und in Ortszeit aus Unix-ms und Zonen-Offset, Ersatz-Datumstext), `lenient` (tolerante serde-Leser).
- Kleine Eingriffe in Bestehendes: `LoadSequence::current()`; `Teammate` bekommt `profileIconId` und `Serialize`, `Teammate.wins` unterscheidet `null` und fehlend (`Option<Option<f64>>`); `LpPoint.tier` darf fehlen (`get_rank_history` lässt den Wert bei Platzierungsspielen weg); `profile_recap` behält die Reihenfolge des ersten Auftretens (JS-`Map`) statt nach Champion-Id zu sortieren.

**companion-ipc** (`payloads/profile.rs`, eigener Block, in `payloads.rs` nur `pub mod profile;`, in `lib.rs` ein Re-Export-Block): `ProfilePayload` (unbekannte Felder und die Match-Zeilen bleiben roh erhalten, damit der Snapshot für die alte UI lesbar bleibt), `RankedPair`, `MasteryEntry`, `ProfileStatsPayload`, `TeammateWindow`, `SearchHit`, `RankHistoryPayload` und die Argument-Structs der sechs Commands. Roundtrip-Tests gegen die Preview-Fixtures (`tests/profile_roundtrip.rs`, 13 Tests); die Fixtures kommen über das neue Orakel-Modul `profile_payloads` (5 Golden-Fälle).

**companion-app** (`profile/`): `state.rs` (reiner Zustand und alle Ladeketten hinter `ProfileHost`: `load_own`, `open_foreign`, `submit_search`, `load_details` mit Saison-Rängen und Aggregaten, `on_summoner`, `on_lcu_disconnected`, `go_back_to_own`, `on_rail_click`; jede Kette trägt `session` und `render_seq`, überholte Antworten werden verworfen, `Ok` wie `Err`), `identity.rs` (Hero, Suche-Auslöser, Favoriten-Schalter, Saison-Streifen), `ranks.rs`, `lp_chart.rs`, `recap.rs` (Meistgespielt, Recap), `teammates.rs`, `accounts.rs` (Favoriten, Zuletzt-angesehen, Zurück-Zeile, Offline-Hinweis, Willkommenskarte), `search.rs` (Suchleiste, Notiz, Diagnose-Aufklapper), `image.rs` (Bild mit Ersatzquelle), `store.rs`, `web_hooks.rs` (nur Web-Build: `displayedProfileData`, `displayedProfileCached`, `profileView`, `renderProfile`), `mod.rs` (Panel, Sub-Tabs mit den ids `#profile-subtab-btn-*`, Übersicht, Fremdprofil-Spalte). Verdrahtet in `router.rs` (Panel, Rail-Avatar `#profile-chip-icon`, Tooltip, Klick auf den Profil-Eintrag), `state.rs` (Feld `profile`, Ereignisse `summoner` und `status`, Zähler bei `switch_tab`), `app.rs` (`profile.css` im eingebetteten CSS vor `terminal.css`), `data/mod.rs` (`StoreAccess::set_item`).

**Orakel und Tests:**
- `tools/oracle/cases/profile_overview.mjs` (96 Golden-Fälle aus dem laufenden `ui/profile-view.js`: Konten-Speicher mit Roh-Strings, Rang-Karte, Saison-Streifen, Sparkline) und `profile_payloads.mjs`; `tests/profile_overview.rs` (16 Tests) liest sie.
- 25 Ketten-Tests mit skriptgesteuertem Backend (`profile/chain_tests.rs`), 16 SSR-Tests (`profile/ssr_tests.rs`), 13 Roundtrip-Tests, Unit-Tests für `image` und `clock`.
- `tests/preview/next/profile.spec.js` (15 Tests gegen den Dioxus-Web-Build, inklusive axe und Überlauf bei zwei Viewports) und die sechs Identitäts-Reihenfolge-Fälle aus `profile-repair.spec.js` im Manifest.

### Rot-Belege und Mutationsproben

Rot zuerst: `profile_overview.rs` (E0433 „could not find `profile_overview`"), `sequence.rs` (E0599 `current`), `profile_roundtrip.rs` (E0432 fehlende Re-Exports), `chain_tests.rs` (E0432, 15 fehlende Elemente); Recap-Reihenfolge rot mit `left: [Some(15), Some(222), Some(40)] right: [Some(222), Some(15), Some(40)]`. Die SSR-Tests entstanden nach den Komponenten (erster Lauf 10/15 grün; die fünf Fehlschläge waren falsche Such-Nadeln im Test, keine Fehler im Code). Die ersten Läufe des Web-Suites fanden zwei echte Fehler: Ketten wurden mit dem Scope des Klick-Handlers abgebrochen (`spawn` statt `spawn_forever`), und `.profile-recent-accounts` trug `aria-label` ohne Rolle (axe).

Mutationsproben (je Mutation rot, danach zurückgesetzt):

| Mutation | roter Test |
|---|---|
| `null`-Antwort zeigt Skeleton statt Willkommenskarte (`load_own`) | `chain_tests::a_null_answer_means_the_client_is_disconnected`, `a_failed_load_falls_back_to_the_snapshot_then_the_welcome_card` |
| `Body::Welcome` rendert eine Fehlerkarte | `ssr_tests::a_null_answer_shows_the_welcome_card_with_the_search_and_the_accounts` |
| Recents-Grenze 12 → 13 | Golden `recent-read-dedupe-and-cap` |
| Sparkline-Fenster 24 → 25 | Golden `spark-window-of-24` |
| Saison-Streifen `year >= current` → `>` | Golden `stripe-future-year-skipped` |
| Delta ohne Tier-Gleichheit | Golden `rank-spark-mixed-tier` |
| `GOLD` aus den Emblem-Tiers | Golden `rank-gold` |
| `wr-up` ab 51 statt 50 | `most_played_follows_the_queue_tab`, `teammate_cards_keep_threshold_order_and_unknown_results` |
| Saison-Antwort ohne Render-Guard | `chain_tests::stale_details_never_apply` |
| `load_own` ohne Session-Guard | `chain_tests::a_superseded_answer_never_renders` |
| Suche ignoriert `search_busy` | `chain_tests::the_search_needs_a_query_and_ignores_a_second_submit` |
| Snapshot-Render erneuert den Snapshot | `chain_tests::a_cached_render_does_not_rewrite_its_snapshot` |
| `flex` schreibt `null` statt wegzufallen | `profile_roundtrip::the_mock_lobby_profile_has_no_identity_and_still_parses` |
| Favoriten vor den Sub-Tabs | `ssr_tests::the_overview_renders_the_header_before_the_ranks_and_the_tabs` |

### Zuordnung der Übersichts-Fälle

**`ui/tests/lp-history.test.mjs`** (13 Fälle; die Logik `seed_rank_history_from_ranked` stammt aus Ticket 18, ihre Golden-Fälle stehen in `tests/golden/profile.json` und laufen in `tests/profile.rs::profile_reproduces_the_js_golden`; dieses Ticket ergänzt die Verwendung):

| JS-Fall | Rust |
|---|---|
| leere Historie + `ranked.solo` → ein Punkt | Golden `seed-empty-plus-solo` |
| `null`/fehlende Historie | `seed-null-history` |
| letzter Snapshot identisch → kein Duplikat | `seed-identical-last` |
| LP-Änderung → neuer Punkt | `seed-lp-change` |
| Tier-/Divisions-Wechsel | `seed-tier-change` |
| flex bleibt unberührt | `seed-flex-untouched` |
| beide Queues | `seed-both-queues` |
| `ranked` fehlt | `seed-ranked-null` |
| Eintrag ohne `tier` | `seed-ranked-no-tier` |
| Eintrag `null`/kein Objekt | `seed-broken-entries` |
| LP 1:1, nie geschätzt | `seed-zero-lp` |
| fehlende LP | `seed-missing-lp` |
| Eingangs-Historie nicht mutiert | `profile_overview.rs::seeding_leaves_the_input_series_untouched` |

Neu im Ticket: `profile_overview.rs::a_seeded_series_draws_one_card_sparkline`, `chain_tests::the_aggregates_of_the_own_profile_seed_the_rank_history`, `a_failed_aggregate_load_keeps_the_profile_usable`, Sparkline-Golden `spark-*` und `rank-with-spark-*`.

**`ui/tests/profile-data.test.mjs`** (Übersicht; Rest gehört zu Historie, Detail und Pool):

| JS-Fall | Rust |
|---|---|
| `profile errors isolate raw diagnostics: search` (en, es, ko) | `ssr_tests::a_failed_search_isolates_the_raw_diagnostic_in_every_language`; Rohtext bleibt in `chain_tests::a_search_miss_or_failure_stays_an_inline_note`; Web: `next/profile.spec.js` „a failed search keeps the raw backend text in a closed disclosure" |
| `teammate threshold precedes limit; unknown results and identity ties are honest` | `profile_overview.rs::teammate_cards_keep_threshold_order_and_unknown_results` (Daten: Golden/Test `teammates_filter_sort_and_dedupe` in `tests/profile.rs`; `statsWinrate`: Golden `winrate-wins-null`, `winrate-wins-over-games`) |
| `teammates retain 51 through 100 shared games and reject 101` | `profile_overview.rs::teammate_cards_retain_the_full_window_and_reject_101` |
| `aggregate KDA uses only complete triples; awards …` | Übersichtsteil: `profile_overview.rs::most_played_counts_complete_triples_only` (Golden `summary-test-rows`, `aggkda-*`); `matchBadges` → Golden `badges-*` (Historien-Zeile, nicht Übersicht) |
| `unknown stats render as missing …` | nur die Skalare: Golden `number-*`, `minutes-*`, `kda-*`; Zeilen-DOM → Historie |
| Performance-Diagramm (2), Arena-Teams, Runen (2), Pool, Spieler-Detail, Self-Identity | nicht Übersicht (Historie, Detail, Pool) |

**`tests/preview/profile-v2-contract.spec.js`** (Übersichts-Teile):

| Spec-Fall | neue Stelle |
|---|---|
| `profile overview v2 classifies every touchpoint with exact counts` | `next/profile.spec.js` „the overview classifies its touchpoints with exact counts" (Sub-Tabs, Segmente, Recap-Kacheln, Namens-Suche, Rang-Karten, Sparkline, Delta, Meistgespielt, Mitspieler, Avatare, Flex-Tab) plus Tastatur-Roving. Offen für die Historie: `#history-queue, .history-sync` (2) und `.match-row.expandable` (8) — der Originalfall ist deshalb noch nicht im Manifest |
| `profile client windows include up to 100 games …` | „the recap and the sample windows name their real population" (101 und 37 Spiele); `#profile-body .match-row` bleibt für die Historie |
| `profile skin background uses the Data-Dragon slug` | „the profile skin background uses the Data-Dragon slug …" (Wukong als `{ slug: "MonkeyKing", name: "Wukong" }`, die Zeile kommt über die Antwort von `get_static_meta` in den Katalog, erwartet `MonkeyKing_1.jpg`) und Golden `assets_url` (`splash-slug-differs-from-name*`) |
| `champion pool rows …` (nur `.season-stripe`, Jahre `["2025","2024"]`) | „the past ranks sit quietly in the hero, one per year"; der Pool-Teil bleibt offen |
| Überlauf-Gate (nur Übersicht, 2 Viewports) | „the overview has no horizontal overflow at …" (2 Tests); Detail und Collection bleiben offen |
| axe (nur Übersicht) | „the overview has no axe violations, with the search open and on the welcome card" |
| Match-Detail, Collection, Lightbox, Skin-Spuren | nicht Übersicht |

**`tests/preview/profile-repair.spec.js`:**

| Spec-Fall | neue Stelle |
|---|---|
| `identity actions precede historical ranks and tabs: {own,foreign,cached}, ranks={false,true}` (6) | im Manifest (`profile-repair.spec.js`, sechs exakte Titel), grün gegen `next`; SSR: `ssr_tests::the_overview_renders_the_header_before_the_ranks_and_the_tabs`, `a_foreign_profile_is_one_column_with_a_back_row`, `a_stored_snapshot_announces_itself_above_everything` |
| `profile values and focus stay inside cards at …` (8, Spielzeilen-Stresstest) | nicht Übersicht, Historie |
| `profile history contains wheel and keyboard scrolling …` (2) | nicht Übersicht, Historie |

### Abweichungen

1. **Dateien außerhalb der Ticketliste:** `crates/companion-core` (neues Modul, kleine Eingriffe siehe oben, `tests/`, `tests/golden/`), `crates/companion-app/src/{state,router,app,lib,data/mod}.rs` und `Cargo.toml`/`Cargo.lock` (nötig für die Verdrahtung), `tools/oracle/cases/` (zwei neue Module, in der Nachbesserung zusätzlich `assets_url.mjs` samt Golden), `crates/companion-core/tests/profile.rs` (drei `.flatten()` nach der Typänderung von `Teammate.wins`), `tests/preview/next/profile.spec.js`. Zusätzliche App-Dateien `profile/{state,image,store,web_hooks,local_time}.rs` und `profile/dom_tests.rs` (nur Tests: headless Seite mit Bild-Ereignissen).
2. **Neue Dependency:** `web-time = "1"` in `crates/companion-app` (Uhr für Web und Desktop; `SystemTime::now()` panikt auf wasm32). Das Paket stand schon im Lock (über dioxus), im Lock ändert sich nur die Abhängigkeitszeile von `companion-app`.
3. **Originalfall nicht komplett im Manifest:** `profile overview v2 classifies every touchpoint` und `profile client windows …` verlangen Match-Zeilen und die Historien-Leiste (Historie). Statt der Originale laufen die Übersichts-Teile als `next/profile.spec.js`; die Originale gehören ins Manifest, sobald die Historie steht.
4. **Recap-Quelle:** das Recap fasst das Client-Fenster aus `get_profile` (bis 100 Spiele) zusammen. Die alte UI nimmt die Spiele der Historien-Abfrage (`get_match_history`, mit Queue-Filter) und fällt erst bei leerer DB auf das Client-Fenster zurück; diese Kette gehört zur Historie. `#profile-history > .history-body` ist der Einhängepunkt, `Recap` nimmt die Zeilen als Property. Performance-Diagramm, Filterleiste und Zeilenliste fehlen bewusst; die Quellenregel des Recaps und das Performance-Diagramm sind übergeben an Ticket 58, Schritt 5. Das Mastery-Feld und das Recap des Fremdprofils stehen; die Match-Liste des Fremdprofils fehlt aus demselben Grund.
5. **Pool und Collection:** nur leere Hüllen `#profile-pool-slot` und `#profile-collection-slot` unter `.profile-subview`.
6. **Recap-Tile:** Klick wählt den Champion und wechselt in den Champs-Tab; der Sprung in die Trends-Ansicht klickt `#champion-view-trends`, soweit es existiert (die Champion-Detailansicht liefert ein anderes Ticket).
7. **Kleine Verbesserungen gegenüber dem JS:** (a) der Offline-Hinweis erscheint einmal; die alte UI zeigt ihn beim Fremdprofil-Fallback doppelt (`renderProfile` und danach noch einmal). (b) Die Zurück-Zeile behält die Marke „Snapshot" für ein offline wiederhergestelltes Eigenprofil; die alte UI rendert es als frisch und erneuert damit bei der nächsten Saison-Antwort den Zeitstempel des Snapshots. (c) `.profile-recent-accounts` trägt `role="group"`, sonst meldet axe `aria-prohibited-attr`. (d) Escape in der Willkommenskarte schließt die Suche nicht (die alte UI versteckt sie dort ohne Weg zurück). (e) Bilder: der Wiederholungsversuch mit Cache-Buster ist wie in `setImgSrc` übernommen (siehe Nachbesserung); die Zeitmessung läuft über `setTimeout` des Dokuments, damit keine Timer-Crate nötig ist.
8. **Ortszeit:** das Kalenderjahr des Saison-Streifens kommt wie in der alten UI aus der lokalen Zeitzone (siehe Nachbesserung). Das Datum im Offline-Hinweis formatiert die Plattform per `Intl` (Eval im Dokument, ebenfalls lokal); nur bis die Antwort da ist, und in SSR, steht `YYYY-MM-DD HH:MM` (UTC).
9. **Port:** auf dieser VM belegt ein anderer Worker Port 5174; der `next`-Lauf nutzte `NEXT_BASE_URL=http://127.0.0.1:5290 NEXT_PORT=5290` (sonst unverändert `scripts/gates.sh next`).
10. **`match-history`-Ereignis** (`profile-view.js:391`) wird nicht abonniert: es füllt nur die Historie neu.

### Nachbesserung (Review)

1. **Bild-Retry:** `profile/image.rs` hat jetzt das Zustandsmodell `Attempt` (Quelle, Index, Stufe). Eine fehlgeschlagene https-Quelle verliert den `src`, wartet 700 ms (`setTimeout` des Dokuments) und lädt dann dieselbe URL mit `_lolc_retry=1` (`retry_url` entspricht `URL.searchParams.set`, gegen Node geprüft); scheitert auch das, kommt die Ersatzquelle mit derselben Regel, danach `img-missing`. Quellen ohne `https://` überspringen den Retry. Der Timer trägt Quellenliste und Index: ein Retry für eine inzwischen ersetzte Quelle ändert nichts. Tests: acht Modelltests in `image.rs` (erster Versuch scheitert und Retry gelingt, Retry scheitert und Ersatzquelle/versteckt, Quelle wechselt während der 700 ms, verspäteter Timer, nicht-https, ohne Quelle) und drei Browser-Tests in `next/profile.spec.js` (Retry gelingt, Retry scheitert und Ersatzquelle lädt, alles scheitert und das Bild versteckt sich; je mit den echten Anfragen). Mutationsproben (rot, zurückgesetzt): Retry abgeschaltet, Quellenvergleich im Timer entfernt, Retry-URL ohne Cache-Buster.
2. **Lokales Kalenderjahr:** `clock::local_year_of_ms(ms, offset_minuten)` im Model; der Offset kommt an der Plattformgrenze aus dem Dokument (`-new Date().getTimezoneOffset()`, `profile/local_time.rs`). Beide Shells laufen im Web-View (Browser, WebView2), dessen `Date` die Systemzone samt Sommerzeit trägt; so ist keine Zeitzonen-Crate nötig und die Dependency-Liste bleibt unverändert. Der App-Lock bietet auf dem Desktop keine fertige Möglichkeit: `time` (nur transitiv, über wry) läuft ohne `local-offset`, `chrono`/`jiff` fehlen; eine direkte Abhängigkeit auf `time` mit `local-offset` oder auf `windows` wäre neu. Bis die Antwort da ist, wird kein Jahr berechnet (Runde 2); antwortet das Dokument nicht mit einer Zahl, gilt UTC (Offset 0). Tests: je zwei Zonen vor und hinter UTC am Jahreswechsel (Auckland +13:00, Kolkata +05:30, Los Angeles -08:00, Pago Pago -11:00; die Werte stammen aus `new Date().getFullYear()` unter diesen Zonen) in `clock.rs` und am Saison-Streifen (`profile_overview.rs`), SSR mit festgelegtem Jahr (`PinnedYear`, macht den Streifentest auch vom Tag unabhängig). Mutationsproben: Vorzeichen des Offsets, Minuten/Stunden-Faktor, festes Jahr ignoriert, Offset-Bereichsprüfung. Die anderen UTC-Stellen: der Offline-Hinweis nutzt `Intl` und zeigt schon Ortszeit (nur der Ersatztext vor der Antwort ist UTC); sonst rechnet die Übersicht mit Unix-Sekunden ohne Zonenbezug.
3. **`"wins": null`:** `Teammate.wins` ist `Option<Option<f64>>` (`present_or_null`, ein eigenes Muster in `profile.rs`; `serde_with` gibt es im Repo nicht). Fehlend bleibt fehlend, `null` bleibt `null`; die Leser nehmen `.flatten()`. Gegen die Produzenten geprüft (`recently_played_with`, `rank_history_impl`, `parse_summoner_search`, `fetch_profile`, `parse_mastery_top5`, `ranked_queue`, `profile_stats_impl`): nur `recentlyPlayedWith[].wins` schreibt ein explizites `null`; alle anderen typisierten Felder lässt der Produzent weg, `queueRecords` (mit `"wins": null`) und `championPerformance` reisen als rohe Zeilen. Roundtrip-Test `a_teammate_with_unknown_results_keeps_its_explicit_null` (`resultGames < games`, `"wins": null`, ein Teammate ohne `wins`-Schlüssel). Mutationsprobe: ohne den Leser rot (`object key set differs`).
4. **Slug-Test:** `next/profile.spec.js` setzt Wukong als `{ slug: "MonkeyKing", name: "Wukong" }` in die Antwort von `get_static_meta` (Init-Skript vor dem Start der App) und erwartet `MonkeyKing_1.jpg` am `.profile-hero-bg`, über den Produktivpfad Katalog, `Assets`, Hintergrund-URL. Golden `splash-slug-differs-from-name` und `-base-skin` in `assets_url.mjs`/`assets_url.json` (aus dem laufenden JS aufgenommen). Mutationsprobe Slug → Anzeigename: Golden und Browser-Test rot.
5. **Recap-Quelle und Performance-Diagramm:** übergeben an Ticket 58, Schritt 5; keine Code-Änderung.
6. **Banner:** alle `// ----`-Zeilen der neuen Dateien entfernt oder durch einen inhaltlichen Kommentar ersetzt (`accounts.rs`, `ranks.rs`, `sidebar.rs`, `chain_tests.rs`, `tests/profile_overview.rs`, `cases/profile_overview.mjs`); keine Ticket- oder Build-Nummern im Code.
7. **Moduldoku** in `payloads/profile.rs`: nur `get_profile`, `get_profile_for` und `search_summoner` sind `Option`-Commands (D-27), `search_summoner` liefert einen `SearchHit`, `get_season_ranks` ein Array, Stats und Rank-History `Result<Value, String>`.

#### Runde 2

1. **Hero-Hintergrund mit Retry:** `Hero` rendert den Splash über `FallbackImg` (700 ms, `_lolc_retry=1`, danach `img-missing`) statt über ein einfaches `img`; `FallbackImg` meldet `on_load`/`on_error` jedes Ladeversuchs, `has-bg` hängt am gemeldeten Laden genau dieser URL (ein neuer Hintergrund erbt das Laden des alten nicht). Tests in `identity.rs`: Splash scheitert, Retry gelingt → `has-bg`; Fehler nach dem Laden nimmt `has-bg` weg; neuer Hintergrund wartet auf sein eigenes Laden. Mutationsproben: Fehler löscht nicht, beliebige geladene URL zählt, Retry abgeschaltet, `on_load` nicht gemeldet.
2. **Quellenwechsel setzt den Versuch zurück:** `Attempt` zählt eine Generation (`restarted`), `FallbackImg` erneuert den gespeicherten Zustand bei jedem Wechsel der Quellenliste, und der Retry-Timer trägt Generation und Index statt der Quellenliste (ein Timer einer früheren Runde derselben Quelle wirkt nicht). Tests: Komponententest A scheitert ganz → B lädt → A lädt neu (rot vor dem Fix), Modelltest für den Timer der früheren Runde; Mutationsproben: Reset abgeschaltet, Generationsprüfung entfernt, Generation nicht gezählt.
3. **Jahr erst nach der Offset-Antwort:** `ProfilePanel` fragt den Offset einmal beim Start des Panels (App-Start) ab und teilt ihn per `LocalZone`; `use_local_year()` liefert `Option<i32>`, der Saison-Streifen (und sein `hidden`) hängt am bekannten Jahr, bis dahin keine jahrabhängige Ausgabe, und ein Dokument ohne Zahl entscheidet einmalig auf UTC. Tests: Los Angeles am 01.01. 00:30 UTC (kein 2025-Eintrag, weder vorher noch nachher), bekannte Zone, Provider vor/nach der Antwort; Mutationsproben: UTC-Ersatzjahr, festgelegte Uhr ignoriert, Antwort nicht veröffentlicht, Fehlantwort ohne UTC, Streifen ohne Jahr.

### Offen bis Push
- Das Desktop-Backend ist noch `StubBackend` (Ticket 44/62): der Windows-Build zeigt den Profil-Tab bis dahin als Willkommenskarte ohne Daten. Die Ketten selbst laufen nativ im Test und im Web-Build gegen den Preview-Mock.
- Der Offline-Hinweis und die Lokalzeit hängen am WebView2-`Intl` über `document::eval`; die Windows-CI prüft das erst mit einem Desktop-Backend.
- Wasm-Build und `dx build` laufen hier; der Windows-Desktop-Build wurde nur per `cargo clippy --target x86_64-pc-windows-gnu` geprüft.

CHANGELOG-Zeile: - **Profil-Übersicht (Ticket 57):** der Profil-Tab der Dioxus-App zeigt Identität, aktuelle und frühere Saison-Ränge, LP-Verlauf als Sparkline, Recap, wiederkehrende Mitspieler und den Konten-Umschalter mit Suche (Favoriten, zuletzt angesehen, Offline-Snapshot je PUUID unter den alten Storage-Keys); `null` von `get_profile` zeigt die Willkommenskarte („Client getrennt"). Die reine Logik liegt in `companion_core::profile_overview` (96 Golden-Fälle aus `ui/profile-view.js`), die Profil-Payloads in `companion_ipc` (Roundtrip gegen die Preview-Fixtures); jede Ladekette trägt eine Sequenznummer und verwirft überholte Antworten, auch Fehler. **Warum:** die Übersicht läuft ohne JS gegen dieselben Daten wie die alte UI; Match-Historie, Pool und Collection folgen in den Tickets 58 und 59. **Gates:** `rust`, `win`, `next` (35 Tests, davon 18 neue und 6 aus `profile-repair.spec.js`) und `js` (720/720, `oracle:check` mit 24 Golden-Dateien) je Exit 0; Mutationsproben an der `null`-Behandlung und an den neuen Kerntests rot und zurückgesetzt; Bild-Retry mit Cache-Buster, Ortszeit-Jahr und explizites `null` bei `wins` wie in der alten UI. Offen bis Push: Desktop-Backend (Stub), WebView2-`Intl` im Offline-Hinweis.
