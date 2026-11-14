# 72 — Runen-Bäume über die Host-Naht, volles Runen-Board in der Match-Detailansicht
Status: resolved
Blocked by: 58
Phase: P5
Type: task

## Ziel
Der Meta-Katalog der Dioxus-App kennt die Runen-Bäume aus `runesReforged.json` (Baum → Slots → Runen) wie `LolData.runeTrees`, und die Match-Detailansicht des Profils zeigt das volle Runen-Board wie `ui/profile-view.js:909–944`; die kompakte Ansicht bleibt der Rückfall, wenn die Bäume fehlen. Ticket 52 nutzt dieselben Bäume für das Runen-Board der Champion-Seite (`ui/main.js:2426–2560`).

## Herkunft
Review von Ticket 58, Befund 6 (vom Orchestrator übergeben, weil es die Host-Naht ändert): Die alte UI holt `runesReforged.json` selbst (`ui/shared.js:507`, `:559`, `:596`) und hält die Rohantwort in `LolData.runeTrees`. Das Backend lädt dieselbe Datei (`crates/companion-backend/src/static_data.rs:372–386`), `parse_meta` (`:455–545`) flacht sie aber ab; `StaticMeta` trägt weder Bäume noch Slots. Ticket 58 zeichnet deshalb nur den kompakten Rückfall; das Golden `board-tree-full` und der Test `the_full_rune_board_needs_trees_the_catalog_does_not_carry` halten die Lücke fest.

## Lies zuerst
- `ui/shared.js:430–600` (`loadMeta`, `runeTrees`, `runes`), `ui/profile-view.js:860–970`, `ui/main.js:2426–2560`
- `crates/companion-backend/src/static_data.rs` (`parse_meta`), `src-tauri/src/static_data_cmd.rs`, `crates/companion-ipc` (Meta-Antwort), `crates/companion-core/src/assets_url.rs` (`StaticMeta`), `crates/companion-app/src/data/static_data.rs`
- `crates/companion-core/src/profile_history/runes.rs`, Answer von Ticket 58 (Abweichung 6)

## Ändere/Erzeuge
- Backend: `parse_meta` behält die Bäume additiv (Feld neben den bestehenden, die alte JS-UI liest es nicht und bricht nicht)
- `crates/companion-ipc` (Meta-Antwort mit Bäumen, `null`-treu), Roundtrip-Fixture aus dem Parser
- `companion-core` (`StaticMeta`), App-Katalog
- `crates/companion-core/src/profile_history/runes.rs` (volles Board), `tools/oracle/cases/profile_history.mjs` (Bäume nicht mehr auf `null` zwingen; beide Zweige als Golden)
- `CHANGELOG.md`

## Orakel
Golden aus dem laufenden JS für volles Board und Rückfall (`LolData.runeTrees` gesetzt bzw. `null`); Backend-Test: `parse_meta` liefert die Bäume einer echten `runesReforged.json`-Antwort unverändert; Roundtrip-Test der Meta-Antwort. Mutationsprobe: Bäume weglassen → Golden des vollen Boards rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Commit `feat(app): carry the rune trees and draw the full rune board`.

## Grenzen
Keine neue Quelle: dieselbe Datei, die das Backend schon lädt. Die alte JS-UI bleibt bis zum Cutover funktionsfähig.

## Answer

### Was gebaut wurde

**Backend** (`crates/companion-backend/src/static_data.rs`): `StaticMeta` bekommt additiv `rune_trees: Value` (JSON `runeTrees`, `#[serde(default)]`), `parse_meta` legt dort die runesReforged-Antwort unverändert ab (Bäume, Slots, Runen, Reihenfolge, jedes Feld). Der flache Index `runes` bleibt wie er war. Die alte JS-UI lädt die Datei selbst und liest das neue Feld nicht. `src-tauri` ist unberührt (siehe Abweichung 1): `commands::get_static_meta` und `InProcBackend` serialisieren `StaticMeta` per serde, das Feld läuft ohne Änderung durch.

**companion-core**: neues Modul `rune_trees` mit `RuneTree` → `RuneSlot` → `RuneOption` (jedes Feld ein `Field<T>`: Schlüssel fehlt / explizites `null` / Wert; tolerante Leser wie in `profile_history::data`, ein Wert vom falschen Typ liest als fehlender Schlüssel, weil das JS Ids mit `===` vergleicht und ihn auch nie träfe) und `parse_rune_trees` (nur eine Liste ist ein Baum-Dokument, wie `Array.isArray(LolData.runeTrees)`). `StaticMeta.rune_trees` und `Assets.rune_trees` tragen sie; `Assets::from_catalogs` reicht sie durch. Der Typ ist so geschnitten, dass Ticket 52 ihn direkt nutzt: `tree.slots()` / `slot.runes()` (= `|| []`), `tree.is(id)` und `option.is(id)` / `option.is_in(&ids)` sind die `===`- und `includes`-Vergleiche des JS, die Champion-Seite (`ui/main.js:2426–2560`) liest dieselben Felder (`id`, `name`, Slots, Runen-Ids; Icons über den flachen Index).

**Volles Brett** (`profile_history/runes.rs`): `rune_board` zeichnet mit Bäumen das Brett von `mdRuneBoardV2` (Baum-Zeile `BoardLine::Trees`, alle Optionen jedes Slots, die gewählten hell, Sekundärbaum ohne Schlüsselstein-Zeile, Sekundär-Auswahl ohne Primärbaum in der rechten Baum-Zeile, die drei Shard-Zeilen darunter) und den kompakten Rückfall, wenn `trees.is_empty()` oder weder Primär- noch Sekundärbaum im Katalog stehen. Ein Baum oder eine Rune ohne Zahl-Id hat kein Icon und leuchtet nie; ein `null`-Id gleicht `null` (wie `null === null` im JS) – beides als Golden aufgenommen.

**companion-ipc**: neuer Antworttyp `payloads::meta::StaticMetaPayload` (`version`, die drei Tabellen als `Value`, `runeTrees: Field<Vec<RuneTree>>` mit dem `payloads::Field` – fehlt / `null` / Liste –, ein Schlüssel von einem Backend vor den Bäumen bleibt beim Zurückschreiben draußen). Die Baum-Typen werden aus `companion-core` re-exportiert.

**App** (`companion-app`): `StaticMeta` trägt die Bäume schon durch den Katalog (`StaticDataState::assets()`); `BoardView` zeichnet `BoardLine::Trees` als Zeile `md-rune-rowline trees` mit bloßen `md-tree`-Bildern (`TreeImage`). Der Web-Test-Hook `window.__companionData` meldet zusätzlich `runeTreeCount`. Der Mock `tools/preview/mock-bootstrap.js` liefert in `get_static_meta` `runeTrees` (seine zwei Rune-Bäume als Kopie), wie das Backend.

**Orakel** (`tools/oracle/cases/profile_history.mjs`): `install()` zwingt `LolData.runeTrees` nicht mehr auf `null`; der Katalog trägt die Bäume (`CATALOG.runeTrees`), die Operationen wählen den Zweig ausdrücklich: `runeBoard` = Rückfall (Bäume `null`), `runeBoardTrees` = Bäume des Katalogs, neu `runeBoardWith` = Bäume aus dem zweiten Argument. 13 neue Golden-Fälle (282 statt 269 in `profile_history.json`): Legacy-Runen, ohne Shards, Stile aus dem Katalog, unbekannter Sekundär-/Primärstil, nur Sekundär, nur Shards (= null), `null`-Runen, leere Liste, Nicht-Liste, dünne Bäume (fehlende `slots`/`runes`, Slot ohne Runen), `null`-Ids, Ids vom falschen Typ. Die vorhandenen `board-*`-Fälle blieben Byte für Byte gleich; neu aufgenommen wurde nur der `catalog`-Fall (`runeTrees`).

### Tests

- Rot zuerst, Backend: `cargo test --locked -p companion-backend --test static_data parse_meta_keeps` → Exit 101, `static_data.rs:838:5: trees, slots, runes, their order and every field stay as the CDN sent them … left: Null`.
- Rot zuerst, Golden (nach Gerüst und Golden, vor der Brett-Logik): `cargo test --locked -p companion-core --test profile_history rune_board` → Exit 101, `case board-tree-full diverges: array length differs … left: 2 right: 5` und `the full board draws the unchosen options and the selectors: 15 vs 15`. Danach grün (22 Tests).
- Backend: `parse_meta_keeps_the_trees_of_a_real_response_unchanged` (echte `runesReforged.json`, Patch 16.18.1 en_US, 5 Bäume, Byte für Byte als `tests/fixtures/runes_reforged_16.18.1_en_US.json`), `the_ipc_fixture_is_what_the_parser_writes` (die Roundtrip-Fixture ist die Ausgabe des echten Parsers, kein Handtext; mit `COMPANION_WRITE_FIXTURES=1` wird sie neu geschrieben).
- ipc: `tests/static_meta.rs` (4): Roundtrip der Parser-Antwort, Antwort vor den Bäumen (Schlüssel bleibt draußen), explizites `null` auf jeder Ebene (`runeTrees`, `name`, `slots`, `id`, `runes`, `longDesc`), Preview-Form ohne Beschreibungen.
- core: `tests/assets_url.rs` (2 neu), `tests/profile_history.rs`: `the_rune_board_reproduces_the_js_golden` prüft jetzt alle drei Operationen; `the_full_rune_board_needs_trees_the_catalog_does_not_carry` entfällt (die Lücke ist geschlossen), ersetzt durch `the_full_rune_board_lights_what_the_compact_one_shows_and_draws_the_rest` und `a_catalog_without_trees_draws_the_compact_board`.
- App: `data/static_data.rs::the_catalog_carries_the_rune_trees_of_the_backend_answer` (echte Parser-Fixture durch die Kette, und ein Backend ohne Schlüssel → keine Bäume); `history/ssr_tests.rs` (`a_catalog_with_the_trees_draws_the_full_rune_board`: 2 Baum-Zeilen, 3 `md-tree`, 2 leuchtend, 2 Schlüsselsteine, 14 Brunnen, 9 gewählte, 9 Shards; `a_catalog_without_the_trees_draws_the_compact_board`); `late_assets_tests.rs` (Regel der Render-Grenze: ein ohne Bäume gebautes Brett bleibt kompakt, wenn die Bäume später eintreffen, ein volles bleibt voll, wenn der Katalog sie wieder verliert, `<img>`-Anzahl gleich); Browser: `tests/preview/next/data.spec.js` (`runeTreeCount > 0`).
- Gates: `scripts/gates.sh rust` Exit 0 (1865 Tests grün), `win` Exit 0, `js` Exit 0 (720 Node-Tests, `oracle:check` ok), `NEXT_PORT=5272 NEXT_BASE_URL=http://127.0.0.1:5272 scripts/gates.sh next` Exit 0 (169 grün).

### Mutationsproben (jede zurückgenommen, danach grün)

1. `parse_rune_trees` gibt `None` zurück (Bäume weglassen) → `case board-tree-full diverges` (profile_history) und `the_meta_keeps_the_rune_trees_of_the_backend_answer` rot. Die Probe lief zufällig während eines `next`-Builds und machte `data.spec.js` rot (`runeTreeCount` null): der Browser-Test sieht den Fehler ebenfalls; der Lauf danach war ohne Mutation grün.
2. `parse_meta` schreibt `rune_trees: Value::Null` → `parse_meta_keeps_the_trees_of_a_real_response_unchanged` und `the_ipc_fixture_is_what_the_parser_writes` rot.
3. `skip_serializing_if` am ipc-Feld entfernt → `an_answer_from_before_the_trees_keeps_the_key_out` rot.
4. `Assets::from_catalogs` lässt die Bäume fallen → `the_catalog_carries_the_rune_trees_of_the_backend_answer` rot.
5. Sekundär-Slots ab `skip(0)` statt `skip(1)` → `case board-tree-full diverges`.

### Abweichungen vom Auftrag

1. `src-tauri/src/static_data_cmd.rs` gibt es nicht. Der Command steht in `src-tauri/src/commands.rs:573` und serialisiert `static_data::StaticMeta`; es war nichts zu ändern.
2. `companion-ipc` hatte keinen Meta-Antworttyp: `payloads/meta.rs` ist neu (und `lib.rs`/`payloads.rs` je eine Zeile). Die drei Tabellen bleiben `Value`, weil ihre Zeilen (Backend vs. Mock) verschieden breit sind; getypt ist, was dieses Ticket trägt.
3. `profile_history/data.rs`: drei Hilfsmodule (`int`, `text`, `records`) sind jetzt `pub(crate)`, damit `rune_trees` dieselben toleranten Leser nutzt statt sie zu kopieren.
4. `RUNE_TREES` des Orakels bekam die Runen 9101 und 9103 (Slot 2 und 3 von Precision), weil die Fixture-Spieler sie spielen; ohne sie leuchten im vollen Brett 8 statt 9 Runen. Das ist ein Fixture-Fehler des Orakels, kein Verhalten.
5. Die echte `runesReforged.json` für die Backend-Fixture kam einmalig per `curl` von `ddragon.leagueoflegends.com` (Test-Fixture, keine neue Datenquelle im Produkt).
6. Mechanische Folgeänderungen: `rune_trees: None` in den Literalen von `StaticMeta`/`Assets` der Tests (`builds/lane_tests.rs`, `builds/image_tests.rs`, `tests/builds_ssr.rs`, `tests/champs_ssr.rs`, `tests/assets_url.rs`).

### Offen

- `README.md` (Command-Tabelle, Zeile `get_static_meta`) und `contract.md` nennen das neue Antwortfeld `runeTrees` noch nicht (nicht in der Dateiliste dieses Tickets).
- Ticket 52 nutzt die Bäume über `Assets.rune_trees`; die Icons der Champion-Seite laufen weiter über den flachen Index.
- Offen bis Push: nichts Neues (keine Windows-Laufzeit berührt).

CHANGELOG-Zeile: - **Runen-Bäume und volles Runen-Board (Ticket 72):** `get_static_meta` liefert additiv `runeTrees`, die runesReforged-Antwort unverändert (Baum → Slots → Runen); `StaticMeta`, der App-Katalog und der Mock tragen sie, und die Match-Detailansicht des Profils zeichnet damit das volle Runen-Board der alten UI (alle Optionen jedes Slots, die gewählten hell, zwei Baum-Zeilen, Shards); ohne Bäume bleibt das kompakte Brett der Rückfall, und spät eintreffende Metadaten ändern kein bereits gebautes Brett. Der Antworttyp `StaticMetaPayload` in `companion-ipc` ist `null`-treu, seine Roundtrip-Fixture stammt vom echten Parser auf einer echten `runesReforged.json`; das Orakel (`profile_history.json`, 282 Golden-Fälle aus dem laufenden JS) deckt beide Zweige ab. Gates: rust, win, js, next grün.
