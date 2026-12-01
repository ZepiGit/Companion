# 58 — Dioxus: Profil, Match-Historie und Match-Details
Status: resolved
Blocked by: 57
Phase: P5
Type: task

## Ziel
Die Übersicht zeigt die 100-Spiele-Historie mit Queue-Filter und aufklappbaren Details (CS, Schaden, Items, Skill-Zeitleiste, Gold-Kurve, Backfill) wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/profile-view.js:420-1660` (Historie, Detail, Zeitleiste, Gold-Kurve)
- `ui/main.js:840-870` (`get_match_timeline`, `get_match_v5_timeline`), `:1260-1360` (`sync_match_history`, `riot_backfill`, `get_match_history`)
- Tests: Historien- und Detail-Fälle in `tests/preview/profile-v2-contract.spec.js`, `profile-repair.spec.js`, `ui/tests/profile-data.test.mjs`

## Ändere/Erzeuge
- `crates/companion-core/src/profile.rs` (erweitern: Zeilen-Model, Badges, Gold-Kurven-Punkte — pur), Golden-Fälle
- `crates/companion-ipc/src/payloads.rs` (Match-Liste, Details, Timelines)
- `crates/companion-app/src/profile/history/{mod,row,detail,timeline,gold_curve,backfill}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Liste: `get_match_history(limit, offset, queue_id)` in Seiten bis 100 Spiele, Queue-Filter, Scrollen per Rad und Tastatur wie in `profile-repair.spec.js`.
2. Sync: `sync_match_history` beim Öffnen und auf das Event `match-history`; Sequenzzähler `historySeq`.
3. Details: `get_match_details`, `get_match_detail`, `get_match_timeline`; Gold-Kurve als SVG aus `get_match_v5_timeline`; Backfill über `riot_backfill`, sichtbar nur mit gesetztem `riotApiKey_v1`.
4. Lange Zeilen bleiben in ihrer Karte (das prüft der Stresstest in `profile-repair.spec.js:46`; steht er in `baseline.md` als rot, notiere sein Verhalten in `next`).
5. Übergabe aus Ticket 57: Das Recap der Übersicht nimmt bisher das Client-Fenster aus `get_profile`. Stelle die Quellenregel der alten UI her (`ui/main.js:1365–1370`: nichtleere DB-Historie aus `get_match_history` hat Vorrang, das Client-Fenster ist nur Fallback; dieselbe Queue-Auswahl wie die Liste) und baue das Performance-Diagramm aus `matchesSection` (`ui/main.js:1186–1198`) für Eigen- und Fremdprofil. Die Fremdprofil-Match-Liste und die zwei Originalfälle `profile overview v2 classifies every touchpoint` und `profile client windows …` gehören ebenfalls hierher und kommen ins Paritäts-Manifest.

## Orakel
Historien-Fälle der Specs im Paritäts-Manifest; Golden-Fälle für Zeilen-Model und Kurvenpunkte. Mutationsprobe am Queue-Filter. Für die Recap-Quellenregel ein Test „DB-Historie leer → Client-Fenster" und „DB-Historie vorhanden → DB", jeweils mit Mutationsprobe; für das Performance-Diagramm Golden-Fälle der Punkte aus dem laufenden JS.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Eingetragene Spec-Fälle grün; Zuordnung im Answer.
- Commit `feat(app): add match history and match details`.

## Grenzen
Der Riot-API-Key verlässt das Gerät nur Richtung Riot-API.

## Answer

### Was gebaut wurde

**companion-core** (`companion_core::profile_history`, rein; Uhr, Sprache und Icon-Katalog als Argument):
- `data`: die getypte, tolerante Form der Zeilen (`HistoryRow`), Teilnehmer (`Participant`), Details (`MatchDetail`) und beider Timelines (`Timeline`, `V5Timeline`). Ein Feld des falschen JSON-Typs liest als unbekannt (wie `profileNumber`/`Array.isArray` im JS), jedes Feld ist ein `Field<T>` (`field.rs`) mit drei Zuständen — Schlüssel fehlt, explizites `null`, Wert —, damit ein gelesenes und wieder geschriebenes Payload seine Schlüsselmenge behält (Roundtrip ohne `null`-Entfernung).
- `row` (Zeilen-Model: Queue-Label, Ergebnis mit Arena-Platz, Lane, Badges, Rune-Vorschau, Zauber, Items, CS/Gold/Dauer/DPM/GPM, KDA), `time` (`profileTimeAgo`), `runes` (`normalizeRunes`, Vorschau, Brett, Spieler-Leiste), `perf` (Performance-Diagramm als SVG-Formen), `skills` (`fullSkillOrder`, Skill-Panel), `gold` (Gold-Kurve, `goldAt`), `detail` (Teams, Spielerzeilen, Loadout, `findSelfParticipant`), `source` (Quellenregel der Liste, Hinweiszeile, Sync-/Backfill-Ausgänge, Backfill-Sichtbarkeit), `cache` (50 Einträge in Einfügereihenfolge).
- Kleine Eingriffe in Bestehendes: `SideGroup.chip` (ob die Team-Ergebniskarte existiert; „unbekanntes Ergebnis" ist ein Chip, `win`/`placement` allein sagen das nicht), `sidebar::recap_model_of_rows` (derselbe Recap über getypte Zeilen; `recap_model` für Roh-JSON bleibt).

**companion-ipc** (`payloads/history.rs`, eigener Block, in `payloads.rs` nur `pub mod history;`, in `lib.rs` ein Re-Export-Block): `GetMatchHistoryArgs` (`queueId` wird bei „alle Queues" als explizites `null` geschrieben, wie das JS), `GameIdArgs`, `RiotBackfillArgs` (Region und Zahl, nie der Key), Re-Exporte der Core-Typen und `SyncAnswer` (Antwort von `sync_match_history` und `riot_backfill`). Roundtrip-Tests gegen sieben Fixtures im Schreibstil der Produzenten (`tests/fixtures/history/*.json`) und gegen die Preview-Fixtures.

**companion-app** (`profile/history/`): `state.rs` (reiner Zustand und alle Ketten hinter `ProfileHost`: `fill_history` mit `historySeq`, `load_detail`, `ensure_timeline`, `ensure_timeline_v5`, `on_match_history`; Liste, Hinweis, offene Detail-Panels und die drei Session-Caches liegen in einem eigenen `HistoryState`/Signal neben dem Tab-Zustand), `backfill.rs` (`run_sync`, `run_backfill`, `HistoryBar`: Queue-Auswahl `#history-queue`, `.history-sync`, `#history-riot-backfill` nur mit gesetztem `riotApiKey_v1` und Riot-Region, `#history-note` mit `aria-live`), `mod.rs` (`HistorySection`, `HistoryView`, `MatchesSection` für Eigen- und Fremdprofil), `row.rs` (`MatchEntry`, Enter/Leertaste/Klick, `aria-expanded`, lazy gebautes Panel), `detail.rs` (Rune-Brett, Teams, Spieler-Leiste, nur eine offen), `timeline.rs` (Skill-Zeitleiste), `gold_curve.rs` (Gold-Kurve als SVG), `perf.rs` (Performance-Diagramm). Verdrahtet in `profile/mod.rs` (Overview, Fremdprofil-Spalte, `ProfileHandle.history`, `LiveHost::with_history`) und `state.rs` (`match-history`-Ereignis). Alle Bilder laufen über `image.rs` (`FallbackImg`) (Retry mit Cache-Buster; neu: optionaler `alt`, damit das dekorative Zweitrunen-Icon seinen Tooltip behält).

**Schritt 5 (Übergabe aus Ticket 57):**
- Recap-Quellenregel: `select_history` — nichtleere DB-Historie hat Vorrang, das Client-Fenster ist nur Fallback (leerer, fehlender, fehlerhafter Store), dieselbe Queue-Auswahl wie die Liste. Recap, Performance-Diagramm und Liste beschreiben genau eine Auswahl (`MatchesSection`); der Zwischenstand aus Ticket 57 (Recap aus dem Client-Fenster) ist entfernt.
- Performance-Diagramm für Eigen- und Fremdprofil (Fremdprofil: Client-Fenster dieses Spielers, bis 100 Spiele, ohne Filterleiste).
- Fremdprofil-Match-Liste mit aufklappbaren Details.
- Die zwei Originalfälle `profile overview v2 classifies every touchpoint with exact counts` und `profile client windows include up to 100 games and report smaller samples honestly` stehen im Paritäts-Manifest, dazu `match detail v2 renders board, skill panel, and both teams`; alle drei laufen unverändert gegen den Dioxus-Build und sind grün.

**Orakel und Tests:**
- `tools/oracle/cases/profile_history.mjs`: 269 Golden-Fälle aus dem LAUFENDEN `ui/profile-view.js`, `ui/dom.js` und zwei ausgeschnittenen Blöcken von `ui/main.js` (Historie, Timeline-Caches). `tests/profile_history.rs` (21 Tests) liest sie: Zeilen (Queue-, Ergebnis-, Zeit-, Lane-, Badge-, Rune-, Zahlen-Randfälle), Diagramm, Runen, Brett, Leiste, Skill-Reihenfolge und -Panel, Gold-Kurve, Teams, Quellenregel samt Queue-Filter, Sync-/Backfill-Hinweise, Filterleiste, Caches.
- 29 Ketten-Tests (`history/chain_tests.rs`, die Sync-, Detail- und Timeline-Fälle liest das Golden-JSON, der gemeinsame skriptgesteuerte Backend steht jetzt in `profile/test_support.rs`), 17 SSR-Tests (`history/ssr_tests.rs`), 13 Tests für späte Katalogdaten (`profile/late_assets_tests.rs`), 10 Roundtrip-Tests (`companion-ipc/tests/history_roundtrip.rs`).
- `tests/preview/next/history.spec.js`: 27 Tests gegen den Dioxus-Build (Filter, Sync, Backfill, Quellenregel, Ereignis, Tastatur, Detail, Fehler, Diagramm, Bild-Retry, die zehn Stress-/Scroll-Fälle, Überlauf, axe).
- Das Mock `tools/preview/mock-bootstrap.js` liefert in `get_static_meta` jetzt die `abilities` je Champion, wie das echte Backend (`static_data.rs`); ohne sie hat die Dioxus-App keine Fähigkeiten-Icons.

### Rot-Belege und Mutationsproben

Rot zuerst: `tests/profile_history.rs` ohne das Modul → `E0432 unresolved import companion_core::profile_history` und zehnmal `E0433` (Modul vorübergehend aus dem Baum genommen, danach zurück). Der erste grüne Lauf fand zwei Fehler im Test, keinen im Code: das deutsche Zeit-Golden (siehe Abweichung 5) und eine falsche Mindestzahl. Der erste Lauf der Playwright-Specs fand zwei Fehler der Tests (das Mock verzögert `sync_match_history` nicht; jetzt über den `invoke`-Wrapper) und einen echten Fehler des Mocks (fehlende `abilities`).

Mutationsproben (je Mutation rot, danach zurückgesetzt; das Skript prüft vorher, dass jede Mutationsstelle genau einmal vorkommt):

| Mutation | roter Test |
|---|---|
| Queue-Filter ignoriert (`.filter(\|_\| true)`) | `the_history_source_rule_reproduces_the_js_golden`, `the_queue_filter_keeps_only_the_chosen_queue_of_the_live_window`; App: `chain_tests::the_queue_filter_reaches_the_store_and_the_client_window` |
| Recap-Quellenregel: DB nie bevorzugt | `the_history_source_rule_reproduces_the_js_golden`, `the_sync_and_backfill_notes…`; App: `chain_tests::the_store_wins_over_the_client_window`, `a_superseded_fill_never_renders`, `every_recorded_sync_run_ends_the_same_way` |
| Queue wird nicht an den Store geschickt | `chain_tests::the_queue_filter_reaches_the_store_and_the_client_window` |
| Recap bekommt eine andere Auswahl als die Liste | `ssr_tests::the_recap_describes_the_selection_the_list_shows` |
| DPM mit `*` statt `/` | `match_rows_reproduce_the_js_golden` |
| Zeitgrenze von `Date` verdoppelt; `timestamp >= 0` | `match_rows…`, `the_row_time_needs_a_real_timestamp` |
| unbekanntes Ergebnis als Niederlage | `match_rows…`, `the_teams_of_a_detail…` |
| Diagramm-x mit `W-15` | `the_performance_chart_reproduces_the_js_golden` |
| Shard-Bereich `5000..6001` | `runes_normalize_like_the_js` |
| Vorschau mit vier statt drei Primärrunen | `the_rune_preview_of_a_row_reproduces_the_js_golden` (erst mit dem Fall `runes-preview-extra-primaries` rot, vorher grün: Lücke gefunden und geschlossen) |
| Legacy-Zweitrunen `take(1)` | `runes_normalize…`, `match_rows…`, `the_rune_board…` |
| Skill-Gleichstand umgekehrt; Cap 6 statt 5 | `the_skill_panel…`, `the_skill_order_pads_like_dom_js` |
| Gold-Basislinie `H-5`; Interpolation `*` statt `/` | `the_gold_curve…`, `gold_is_interpolated_between_frames` |
| Loadout-Trenner ohne `parts`-Prüfung | `the_teams_of_a_detail…` |
| Sync-Hinweis ab `n >= 0`; Hinweis nach leerer Liste | `the_sync_and_backfill_notes…`, `the_history_source_rule…` |
| Backfill auch in `GLOBAL` | `the_filter_bar_reproduces_the_js_golden` |
| Cache-Obergrenze 51 | `the_session_caches_keep_fifty_entries_in_insertion_order` |
| Items ohne ganzzahlige Prüfung | `match_rows…`, `the_teams_of_a_detail…`, `the_typed_rows_read_leniently…` |
| `queueId` bei „alle" nicht geschrieben (ipc) | `the_arguments_match_the_calls_the_old_ui_makes` |
| `historySeq`-Guard entfernt | `chain_tests::a_superseded_fill_never_renders` (Ok und Err) |
| Host muss nicht eingehängt sein | `chain_tests::a_fill_for_a_host_that_left_the_page_renders_nothing` |
| Timeline ohne Dedupe | `concurrent_panels_of_one_game_ask_for_its_timeline_once` |
| Riot-Fehler nicht als „nicht verfügbar" gecacht | `a_failed_riot_timeline_is_cached_as_not_available` |
| `match-history` auch beim Fremdprofil | `the_match_history_event_rebuilds_the_list_of_the_own_overview_only` |
| Sync-Flag ohne Wirkung | `a_second_run_is_ignored_while_one_holds_the_flag` |
| Detail-Cache nur bei offenem Panel | `every_recorded_detail_outcome_ends_the_same_way` |
| gewählte Queue nicht markiert; Backfill immer angeboten | `ssr_tests::the_chosen_queue_is_selected…`, `the_bar_keeps_the_old_ids…` |

Äquivalente Mutante: `strip.insert(0, Missing)` → `push` ändert nichts, weil die Notiz „Runen fehlen" nur bei ganz leerer Leiste entsteht.

### Zuordnung der Historien- und Detail-Fälle

**`tests/preview/profile-v2-contract.spec.js`:**

| Spec-Fall | neue Stelle |
|---|---|
| `profile overview v2 classifies every touchpoint with exact counts` | Manifest (Original), grün gegen `next`; jetzt mit `#history-queue, .history-sync` (2) und `.match-row.expandable` (8) |
| `profile client windows include up to 100 games …` | Manifest (Original); die Fremdprofil-Liste zeigt 100 bzw. 37 Zeilen; SSR: `a_foreign_profile_lists_the_clients_window_up_to_100_games` |
| `match detail v2 renders board, skill panel, and both teams` | Manifest (Original), grün: Brett (9 gewählte Runen, 3 Shard-Zeilen, 9 Shards), zwei Teams, ein Ergebnis-Chip, 18 Level, 3 Prioritäts-Kacheln, 7 Fähigkeiten-Bilder (alle geladen), 10/9 Spieler-Knöpfe, genau ein offener Streifen, Gold-Kurve mit einer Linie und einem Kill-Marker; SSR: `an_opened_detail_matches_the_counts_of_the_old_contract_spec` |
| `profile v2 has no horizontal overflow at WxH` (2) | `next/history.spec.js` „the history with an open detail has no horizontal overflow" (2); der Sammlungs-Teil bleibt offen |
| `profile v2 overview and collection have no axe violations` | `next/history.spec.js` „the history has no axe violations with an open detail" (Eigen- und Fremdliste); der Sammlungs-Teil bleibt offen |
| Sammlung, Lightbox, Champion-Pool, Skin-Spuren | nicht Historie |

**`tests/preview/profile-repair.spec.js`:**

| Spec-Fall | neue Stelle |
|---|---|
| `profile values and focus stay inside cards at …` (8) | `next/history.spec.js` „long values and focus stay inside the row and its detail at …" (8). Das Original setzt `matchRow`, `matchDetailCache` und `mdSideTeams` (JS-Interna, die der Dioxus-Build nicht hat); die Kopie rendert dieselben Werte (99/99/99, lange Riot-ID über den Detail-Antwort-Wrapper) durch die echten Komponenten und prüft dieselben Grenzen. Die Baseline führt den Fall nicht als rot. |
| `profile history contains wheel and keyboard scrolling at …` (2) | `next/history.spec.js` „the history contains wheel and keyboard scrolling at …" (2): 100 Zeilen über `renderProfile`, dieselben Rad-, Home- und PageDown-Prüfungen |

**`ui/tests/profile-data.test.mjs`:**

| JS-Fall | Rust |
|---|---|
| `unknown stats render as missing, actual zero and zero-death KDA remain measured` | Golden `row-missing-stats`, `row-dirty-stats`, `row-measured-zeros`, `row-time-missing`, `row-59-seconds`, `row-10801-seconds`, `row-exactly-one-minute`, `row-three-hours`; die Skalare `profileNumber`/`profileKda`/`profileDurationMinutes` aus Ticket 18 |
| `performance chart breaks both lines at null, retains raw high KDA and real zero` | Golden `perf-spec-null-break` (dieselben fünf Zeilen), `perf-null-breaks-line`, `perf-zero-measured`, `perf-big-kda`, `perf-win-states` |
| `performance window contains the latest fifty matches` | Golden `perf-51-rows`, `perf-over-fifty` |
| `Arena groups observed duos, not transport teams or a fixed player count` | Golden `teams-arena-spec` (die sechs Spieler des JS-Tests), `teams-arena-subteams`, `teams-arena-mixed-placements`, `teams-unknown-team` |
| `runes apply to Rift and ARAM only, missing history is not not-applicable` | Golden `row-rift-full`, `row-aram`, `row-queue-420-with-arena-mode`, `row-queue-99999-classic`, `row-queue-1740-cherry`, `row-queue-2400-kiwi-with-runes`, `row-runes-in-arena-skipped`, `row-lane-in-aram-dropped`; `strip-full`, `strip-not-applicable`, `strip-missing-runes`; `teams-aram-runes`, `teams-mayhem-no-runes` |
| `missing rune history shows a data state only where runes are applicable` | `ssr_tests::a_missing_board_in_a_rune_mode_says_so`, `a_detail_without_runes_applies_the_no_runes_class` |
| `champion pool shows one aggregate …` | nicht Historie (Pool) |
| `expanding a match player retains inline items and spells without repeating them` | Golden `teams-loadout-variants`, `strip-full` (die Leiste kennt nur Runen); Browser: `next/history.spec.js` „a player name opens that player's profile …" (Loadout vorher und nachher gleich, `.pd-item` 0) |
| `self identity follows displayed PUUID across accounts and rejects ambiguous champions` | Golden `teams-me-by-account-puuid`, `teams-me-by-name`, `teams-me-by-champion`, `teams-me-not-found` (und die `findSelfParticipant`-Fälle aus Ticket 18) |
| `aggregate KDA uses only complete triples; awards require mode and credible duration` | Golden `row-badges-two`, `row-badges-aram-only-kda`, `row-badges-remake`, `row-badges-arena-none` (Zeilen-Teil; Aggregat-Teil in Ticket 57) |
| `profile errors isolate raw diagnostics`, Teammates | Ticket 57; das Detail-Gegenstück: `chain_tests::every_recorded_detail_outcome_ends_the_same_way` (Fehlerkarte mit Diagnose-Aufklapper), Browser „a detail the client cannot give says so, and a failing one keeps its raw text apart" |

### Abweichungen

1. **Dateien außerhalb der Ticketliste:** `companion-core` (`lib.rs`, `profile.rs`: ein Feld, `profile_overview/sidebar.rs`: `recap_model_of_rows`, Tests, Golden), `companion-ipc` (`lib.rs`, `payloads.rs`: eine Zeile, `tests/`), `companion-app` (`profile/mod.rs`, `recap.rs`, `image.rs`, `state.rs`; `chain_tests.rs` und `ssr_tests.rs` von Ticket 57 angepasst: der gemeinsame Backend-Skript liegt jetzt in `test_support.rs`, der Recap-Zwischenstand ist aus dem Übersichts-SSR-Test entfernt), `tools/oracle/cases/profile_history.mjs`, `tools/preview/mock-bootstrap.js` (`abilities`), `tests/preview/next/history.spec.js`. Keine neue Dependency, `Cargo.lock` unverändert.
2. **Sync beim Öffnen:** das Ticket (Schritt 2) nennt `sync_match_history` beim Öffnen und auf das Ereignis. Die alte UI ruft den Sync nur über den Knopf auf (`runSync`); Öffnen und `match-history` laden die Liste per `get_match_history` neu, der Backend synchronisiert selbst. Umgesetzt wie die alte UI.
3. **Seiten:** die alte UI liest die 100 Spiele mit einer Anfrage (`limit: 100`, das Backend kappt bei 200); der Port ebenso, keine Seitenschleife.
4. **Eine Ladung statt zwei:** die alte UI baut die Übersicht nach den Aggregaten neu und lädt die Historie dabei ein zweites Mal (und klappt offene Zeilen zu). Der Port baut sie nicht neu: ein Abruf beim Öffnen, offene Zeilen bleiben offen.
5. **Relative Zeit (erledigt in der Nachbesserung):** `time_label` ruft jetzt `companion_core::relative_time::time_ago_in` mit der Sprache der Oberfläche; das Golden `row-rift-de` stimmt vollständig mit dem JS überein (zusätzlich `row-rift-es`, `row-rift-ko`, `row-rift-de-days`, `row-rift-de-now`, `row-rift-ko-minutes`). Ein unbekannter Sprachcode liest wie im Sprachwähler als Englisch; die Sprachsonderfälle (Französisch) trägt `relative_time`.
6. **Rune-Brett nur kompakt:** die alte UI zeichnet den ganzen runesReforged-Baum (alle Optionen jedes Slots, die gewählten hell), wenn `LolData.runeTrees` da ist, sonst den kompakten Rückfall (nur gewählte Runen plus die drei Shard-Zeilen). `runeTrees` füllt `loadMeta` in `ui/shared.js:507` aus einem eigenen CDN-Abruf von `runesReforged.json`. Das Backend lädt dieselbe Datei für `get_static_meta` (`static_data.rs:372-386`), `parse_meta` (`:455-545`) macht daraus aber nur den flachen Index (id → Name, Icon, Baum); Slots und Reihenfolge gehen verloren, und keine vorhandene Antwort trägt die Bäume. Der Port zeichnet deshalb den kompakten Rückfall. Das Brett aus Bäumen ist als Golden aufgenommen (`board-tree-*`, Operation `runeBoardTrees` in `tools/oracle/cases/profile_history.mjs`), und der Test `the_full_rune_board_needs_trees_the_catalog_does_not_carry` hält die Lücke fest. Kein neuer Datenweg erfunden.
7. **Gold-Punkt ohne `t`/`g`:** das JS druckt dafür `NaN` in die Polylinie (ungültig, der Browser verwirft sie); der Port zeichnet bei 0. Die Produzenten schreiben immer beide Felder; `null` verhält sich wie im JS (Golden `gold-null-values`).
8. **Tolerante Typen:** `level` und die Statistikfelder lesen als Zahl, ein String an dieser Stelle ist „unbekannt" (das JS druckt `String(level)` für alles Nichtleere). Ids sind ganzzahlig; ein Bruch wie `1.5` trägt nirgends ein Icon und fällt weg (Items) bzw. liest als unbekannt. Kein Produzent schreibt so etwas.
9. **`ProfilePayload.matches` bleibt Roh-JSON:** der Snapshot unter `profile_cache_v1_<puuid>` muss für die alte UI lesbar bleiben; die getypte Form entsteht beim Anzeigen (`HistoryRow::from_values`).
10. **Hinweis nach Sync:** wie im JS überschreibt der Hinweis der Neu-Ladung („N Spiele lokal gespeichert") den Sync-Hinweis sofort, sobald Spiele da sind; sichtbar bleibt der Sync-Hinweis bei Fehler, Trennung und nach dem Backfill-Fehler. Das ist die Reihenfolge des JS (`setHistoryNote`, dann `fillHistory`), nicht ein Fehler des Ports.
11. **Nicht im Manifest, mit Ersatz in `next/history.spec.js`:** die acht Stress- und zwei Scroll-Fälle von `profile-repair.spec.js` (JS-Interna, siehe Tabelle). Offen bleiben die Sammlungs-Teile der Überlauf- und axe-Fälle von `profile-v2-contract.spec.js` (Ticket 59).
12. **Keine Tastatur-Brücke nötig:** die Zeilen haben Element-Handler (Enter, Leertaste, mit `is_auto_repeating` wie `ev.repeat`), die in beiden Renderern gelten; die Historie hat keinen Escape-Pfad.
13. **Port:** `NEXT_BASE_URL=http://127.0.0.1:5258 NEXT_PORT=5258`.
14. **Fixtures der Roundtrip-Tests:** die sieben Dateien in `companion-ipc/tests/fixtures/history/` sind aus dem Code der Produzenten abgeleitet (Schlüsselmengen von `match_json`, `participant_json`, `parse_profile_matches`, `parse_match_detail`, `parse_match_timeline`, `parse_v5_timeline`, `sync`, `riot_backfill`), nicht durch Ausführen der Produzenten erzeugt (das Backend-Crate bleibt unberührt). Das Mock schreibt an einer Stelle ein explizites `null` (`position: null`) und an einer Stelle ein zusätzliches `gameId` in die Timeline; der Preview-Roundtrip nennt beides ausdrücklich.

### Offen bis Push
- Das Desktop-Backend ist noch `StubBackend` (Ticket 44/62): der Windows-Build zeigt die Historie bis dahin nur aus dem Client-Fenster des Profils (Befehle schlagen fehl, die Liste fällt auf das Fenster zurück). Die Ketten laufen nativ im Test und im Web-Build gegen den Preview-Mock; der Windows-Build wurde nur per `cargo clippy --target x86_64-pc-windows-gnu` geprüft.
- Der vollständige Runen-Baum (Abweichung 6) braucht die Slots im Katalog (`StaticMeta`) oder einen eigenen Abruf von `runesReforged.json`.
- `riotApiKey_v1` wird nur auf Vorhandensein gelesen; ob der Desktop-Snapshot des Speichers den Key enthält, entscheidet die Windows-CI mit dem Desktop-Backend (der Export schließt ihn aus, der Snapshot nicht).

### Nachbesserung (Review)

Rot zuerst: F1 gegen den Baum von da7ddcb (Roundtrip ohne `null`-Entfernung rot), F5 mit neun vor dem Mechanismus geschriebenen Tests (rot, dann grün), F3 im Browser gegen den noch vorhandenen alten `dist-next` (beide neuen Playwright-Tests rot: `Expected: 3, Received: 8`, Log `/tmp/t58-pw-f3-red-old-build.log`), F2, F3 und F4 über Ketten-Tests und Mutationsproben (jede Probe vorher auf genau eine Fundstelle geprüft, danach zurückgesetzt, `git status` unverändert).

**1. Null-Form.** Neu `profile_history/field.rs`: `Field<T>` mit `Missing`, `Null`, `Value`; die toleranten Lesemodule (`num`, `int`, `text`, `flag`, `ids`, `slots`, `records`, `object`) behalten ein `null` als `null`, einen falschen Typ liest das Feld wie einen fehlenden Schlüssel (wie das JS). Geschrieben wird `null` genau dann, wenn es gelesen wurde; nur ein fehlender Schlüssel bleibt weg. Jedes Feld der Historien-Payloads (Zeile, Teilnehmer, Detail, beide Timelines, `SyncAnswer`) nutzt `Field`. Die Roundtrip-Tests vergleichen jetzt ohne `null`-Entfernung (`every_state_of_a_field_roundtrips`, `the_typed_rows_read_leniently_and_write_back_their_keys`, ipc: `an_explicit_null_stays_apart_from_a_missing_key_in_every_payload`, `the_preview_fixtures_read_and_write_back_unchanged`); das Preview-Mock (`position: null`, zusätzliches `gameId`) ist damit ohne Ausnahme abgedeckt. Mutationen (`null` als fehlend gelesen, `null` beim Schreiben weggelassen) rot in beiden Crates.

**2. Detail pro Panel.** Jedes Panel hat eine eigene Anfragenummer (`PanelSlot { request, load }`, `open_panel` gibt sie zurück, `finish_detail(game_id, request, outcome)`). Eine späte Antwort ändert nur das Panel, das sie angefordert hat; der Cache übernimmt einen Erfolg weiterhin, auch wenn sein Panel verschwunden ist. Tests: `a_stale_detail_success_or_error_never_reaches_a_panel_opened_later` (Erfolg und Fehler nach Neuaufbau und erneutem Öffnen desselben Spiels) und `a_stale_success_still_fills_the_cache_but_not_a_panel_that_is_still_loading`. Mutationen: Nummernvergleich entfernt, Nummer wiederverwendet, stale Erfolg nicht gecacht, Cache nur bei offenem Panel, alle rot.

**3. Ereignis, dann Queue/Sync/Backfill (Blocker).** Ursache war ein einziges Token, das `match-history` neu vergab: die Leiste hielt danach das alte und jede Kette verwarf ihr Ergebnis, und das Abräumen der alten Komponente beendete die neue. Jetzt gibt es zwei Marken: `host` (die Komponente; `end_host` wirkt nur für die aktuelle) und `build` (Leiste und Körper; `rebuild` vergibt eine neue, `current_build`/`change_queue` lesen sie aus dem Zustand, die Leiste hält keine eigene Kopie). Tests: `after_the_event_a_queue_change_still_updates_the_list`, `after_the_event_sync_and_backfill_still_reload_list_note_and_source` (Sync und Backfill: Liste, Hinweis, Quelle), `the_unmount_after_an_event_still_leaves_the_page`, `the_late_unmount_of_an_older_component_leaves_a_newer_one_standing`; im Browser `after the match-history event a queue change still updates the list and the note` und `… the sync button still reloads the list and the note` (rot gegen den alten Build, grün gegen den neuen). Mutationen (Ereignis behält das alte Build, Ereignis bewegt den Host, `end_host` ohne Vergleich, Queue-Wechsel vergibt ein neues Build, Build- und Mount-Prüfung entfernt) rot.

**4. Panel-eigene Skill- und Gold-Ergebnisse.** Der begrenzte Wiederverwendungs-Cache (50, Einfügereihenfolge) und das, was die Panels zeigen (`shown_timelines`, `shown_timelines_v5`), sind getrennt. Ein Panel liest nur sein eigenes Ergebnis; eine Anfrage, deren Cache-Platz verdrängt wurde, liefert trotzdem an ihr Panel, und das Verdrängen eines Spiels leert kein fertiges Panel. Tests: `evicting_a_game_from_the_cache_never_empties_a_finished_panel`, `evicting_a_pending_game_still_delivers_to_its_panel` (Lore- und Riot-Timeline), dazu die bestehenden Dedupe- und Fehlerfälle. Mutationen (Panel liest den Cache, Abschluss nur bei vorhandenem Cache-Eintrag, kein Dedupe) rot.

**5. Bildquellen am Render-Rand.** `use_snapshot_assets()` (`profile/mod.rs`) nimmt den Katalog einmal beim Aufbau der Komponente (`peek`, kein Abo) und alle Bildquellen und Modell-Eingaben der Historie und der Übersicht lesen daraus: Zeile, Detail, Skill-Zeitleiste, Hero-Bild, Konten, Mitspieler, Recap-Champions, Fremd-Spalte; der Rail-Chip friert die Version je Icon-Id ein (`router.rs`). Späte Metadaten bewegen damit keine Quelle und fügen keinen Runen- oder Zauberblock in eine Zeile ein, die ohne gebaut wurde; ein neues Icon oder Konto baut neu. Die Kommentarverweise auf `ui/profile-view.js` sind gegen die Datei geprüft (397-400 und 308-310 stimmen). Regressionstests in `profile/late_assets_tests.rs` (11): Hero-Bild geladen, im Retry und auf dem Rückfall, späte Ankunft, neue Identität, Mitspieler, Zeile, Detail (2), Rail-Chip. Mutationen: lebender statt eingefrorener Katalog (4 Tests rot), Chip-Version nicht eingefroren (rot).

**6. Runen-Baum.** Die alte UI holt `runeTrees` selbst aus der CDN-Datei `runesReforged.json` (`ui/shared.js:507`). Das Backend lädt die Datei auch (`static_data.rs:372-386`), `parse_meta` (`:455-545`) flacht sie aber ab; `StaticMeta` und `get_static_meta` tragen weder Bäume noch Slots. Deshalb ist das vollständige Brett mit vorhandenen Antworten nicht möglich und nicht gebaut (Abweichung 6, Moduldoku in `runes.rs`); die Lücke ist als Golden `board-tree-full` aufgenommen und von einem Test festgehalten. Offen: Slots im Katalog oder ein eigener CDN-Abruf, beides eine Entscheidung außerhalb dieses Tickets.

**7. Relative Zeit.** `time_label` ruft `relative_time::time_ago_in` mit der Sprache der Oberfläche; das Golden `row-rift-de` stimmt komplett (kein Teilvergleich mehr), dazu fünf neue Fälle (Spanisch, Koreanisch, Deutsch Tage und „jetzt", Koreanisch Minuten). Die Mutation „immer Englisch" macht `match_rows_reproduce_the_js_golden` rot.

Gates der Runde 2: `rust` (1514 Tests, 0 fehlgeschlagen), `win`, `next` (130 Tests, davon 27 in `history.spec.js`), `js` (720/720, `oracle:check`, 269 Historien-Golden-Fälle) je Exit 0.

#### Runde 3

Rot zuerst: beide Regressionstests der Runde standen vor dem Mechanismus rot (Zeitleiste: `a_late_first_timeline_never_replaces_the_panel_of_the_second_request` schlug mit der Antwort der ersten Anfrage im Panel der zweiten fehl; Streifen: `a_rune_strip_is_built_from_the_catalog_of_its_first_expansion` fand keinen Keystone, weil der Streifen aus dem Katalog des Detail-Aufbaus kam). Der Auswahl-Test war zuerst aus einem Testfehler rot (falsche Klasse des Recap-Bildes); danach mit entferntem Schlüssel rot, mit Schlüssel grün.

**1. Zeitleisten-Antworten gehören der Anfrage.** Jede Zeitleisten-Anfrage hat eine Nummer (`TimelineBegin::Fetch(n)`, ein Zähler für beide Arten). Der Wiederverwendungs-Cache speichert je Spiel `Cached { request, slot }`, das Panel eines Spiels `Shown { request, view }`; Cache und Panel einer Art liegen in einem `TimelineBook<T>`, Skill- und Gold-Pfad teilen sich den Code. Beim Abschluss (`finish`) gilt: das Panel ändert sich nur, wenn es auf genau diese Anfrage wartet, und der Cache wird nur ersetzt oder (bei Fehler) geleert, wenn der Eintrag noch dieser Anfrage gehört. Eine Anfrage A, deren Cache-Platz verdrängt wurde und deren Panel nach Neuaufbau und erneutem Öffnen durch eine Anfrage B ersetzt wurde, kann also weder B's Skill-Panel oder Gold-Kurve leeren (später Fehler oder `None`) noch ersetzen (später Erfolg), noch B's Cache-Eintrag löschen. Ein Panel, dessen Cache-Platz verdrängt wurde, bekommt seine eigene Antwort weiterhin (Regel aus Runde 2 bleibt). Abweichung vom JS: dort löscht `promise.catch(() => timelineCache.delete(gameId))` unbedingt, auch den Eintrag einer neueren Anfrage; der Port löscht nur den eigenen. Test: `a_late_first_timeline_never_replaces_the_panel_of_the_second_request` (Verdrängung durch 50 andere Spiele, Neuaufbau, B antwortet, A antwortet spät mit Erfolg, `null` und Fehler; beide Zeitleisten-Arten; Panel unverändert und Cache liefert B ohne neue Anfrage). Mutationen rot: Lieferung ohne Anfragenummer, Cache-Ersetzen ohne Besitzer, Cache-Löschen ohne Besitzer, Nummer wiederverwendet, Gold-Pfad mit Nummer 0, Panel liest den Cache statt der eigenen Antwort, kein Dedupe.

**2. Schnappschüsse an den Render-Grenzen des JS.** (a) Die Auswahl: `HistoryView` schlüsselt `MatchesSection` nach der Listen-Generation. Jede neue Liste (Queue-Wechsel, Sync, Ereignis) baut Diagramm, Recap und Zeilen neu und nimmt einen neuen Katalog-Schnappschuss (`matchesSection` in `ui/main.js` baut alles neu, `profileRecap` liest den aktuellen Katalog); vorher behielt `MatchesSection` und mit ihr das Recap den ersten Schnappschuss. Das Fremdprofil ist über den Schlüssel von `ProfileContent` je Render frisch. (b) Die Spielerstreifen: `DetailBody` berechnet keine Streifen mehr; `Strip` (nur ab der ersten Aufklappung eingehängt, danach versteckt) bekommt Runen und Anwendbarkeit und nimmt seinen Schnappschuss beim Einhängen, also wie `mdPlayerDetailStrip` beim ersten Aufklappen (`profile-view.js:1363-1391`). Für den Test lässt die Test-Seite (`dom_tests.rs`) jetzt auch Klicks zu (`Page::click`). Tests: `a_rebuilt_selection_reads_the_catalog_again_in_the_chart_the_recap_and_the_rows` (späte Meta ändert nichts; die neue Auswahl liest den Katalog neu: Recap- und Zeilenbilder) und `a_rune_strip_is_built_from_the_catalog_of_its_first_expansion` (Katalog kommt vor der Aufklappung: Streifen mit Keystone; danach ändert der Katalog den Streifen nicht mehr). Mutationen rot: Auswahl ohne Schlüssel, Streifen liest den lebenden Katalog.

Gates: `rust` (1797 Tests, 0 fehlgeschlagen), `win`, `next` (169 Tests) und `js` (720/720, `oracle:check`) je Exit 0.

CHANGELOG-Zeile: - **Match-Historie (Ticket 58):** der Profil-Tab der Dioxus-App zeigt die Match-Historie wie die alte UI: bis zu 100 Spiele mit Queue-Filter, Sync- und (mit Riot-Key und Region) Backfill-Knopf, aufklappbare Zeilen mit Runen, Items, CS, Schaden, Skill-Zeitleiste, Gold-Kurve und beiden Teams, Performance-Diagramm und Recap; das Fremdprofil zeigt dieselbe Liste aus dem Client-Fenster. Die DB-Historie hat Vorrang vor dem Client-Fenster und speist Recap, Diagramm und Liste gemeinsam. Die reine Logik liegt in `companion_core::profile_history` (269 Golden-Fälle aus `ui/profile-view.js` und `ui/main.js`), die getypten Payloads in `companion_ipc` (Roundtrip gegen Produzenten-Fixtures); jede Ladekette trägt eine Sequenznummer und verwirft überholte Antworten, auch Fehler; Detail-, Skill- und Gold-Antworten gehören der Anfrage und dem Panel, das sie angefordert hat (eine späte Antwort ändert weder ein neueres Panel noch dessen Cache-Eintrag) und überleben das Verdrängen aus dem Cache; Bildquellen entstehen einmal je Aufbau (Auswahl und Spielerstreifen an den Render-Grenzen des JS), späte Katalogdaten bewegen sie nicht; `null`, fehlender Schlüssel und Wert bleiben in den Payloads getrennt; die relative Zeit folgt der Oberfläche (`relative_time`). **Warum:** die Historie läuft ohne JS gegen dieselben Daten wie die alte UI und schließt die Übergabe aus Ticket 57 (Recap-Quellenregel, Performance-Diagramm, Fremdprofil-Liste). **Gates:** `rust`, `win`, `next` (130 Tests; die drei Originalfälle `profile overview v2 …`, `profile client windows …` und `match detail v2 …` unverändert grün, dazu 27 neue) und `js` (720/720, `oracle:check`) je Exit 0; Mutationsproben an Queue-Filter, Quellenregel und den neuen Kerntests rot und zurückgesetzt. Offen bis Push: Desktop-Backend (Stub), vollständiger Runen-Baum (Daten fehlen im Katalog).
