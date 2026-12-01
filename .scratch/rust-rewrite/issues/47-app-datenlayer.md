# 47 — Dioxus: Datenlayer (Item-DB, Meta, Bilder-URLs, Champion-Auswahl)
Status: resolved
Blocked by: 46, 25
Phase: P5
Type: task

## Ziel
Die App hat das Gegenstück zu `LolData`: Item-DB und Champion-/Runen-/Spell-Meta aus dem Backend, URL-Bauer für Bilder, die aktuelle Champion-Auswahl und die gespeicherten Builds als reaktiver Zustand.

## Lies zuerst
- `ui/shared.js:200-260` (Version, Locale), `:395-440` und `:630-690` (URL-Bauer, `champById`), `:760-850` (Builds laden/speichern), `:1055-1130` (`skillOrder`, `flexTarget`, `currentChamp`)
- `ui/main.js` (`selectChampion`: `grep -n "function selectChampion" -A 60 ui/main.js`; `lastChamp_v1`, `favChamps_v1`)
- `crates/companion-backend/src/static_data.rs`

## Ändere/Erzeuge
- `crates/companion-core/src/assets_url.rs` (URL-Bauer, pur, Golden-Fälle), `tests/golden/assets_url.json`, `tools/oracle/cases/assets_url.mjs`
- `crates/companion-app/src/data/{mod,static_data,champion,builds}.rs`, Tests, `CHANGELOG.md`

## Schritte
1. `assets_url` in core: jeder URL-Bauer aus `shared.js` und `profile-view.js:294-325` als Funktion; Golden-Fälle aus dem JS.
2. `data::static_data`: lädt `get_item_db` und `get_static_meta` beim Start und bei Sprachwechsel; Zustände Laden/Fehler/bereit; ein Sequenzzähler verwirft überholte Antworten.
3. `data::champion`: aktuelle Auswahl als Signal; `select_champion` setzt `currentChamp`, `lastChamp_v1` wie das JS.
4. `data::builds`: liest und schreibt `builds_v2`, `skips_v1`, `skillOrder_v1`, `flexTarget_v1` über den `PrefStore` in unveränderter JSON-Form.

## Orakel
Golden-Fälle für die URLs; Unit-Tests mit einem Fake-`Backend` für Laden, Fehler, Sprachwechsel und den Sequenzzähler. Mutationsprobe am Sequenzzähler.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Die App lädt im Web-Preview die Item-DB aus dem Mock (ein Spec-Fall in `tests/preview/next/` belegt es).
- Commit `feat(app): add the data layer for static data, champion and builds`.

## Grenzen
Die JSON-Formen der Storage-Keys bleiben byte-gleich.

## Answer

**Ergebnis:** Der Datenlayer steht und ist an die Shell angeschlossen. Zwei frühere, abgebrochene Läufe hatten Code geschrieben, der nie kompilierte (`pub mod data` fehlte in `lib.rs`, falscher `AppBackend`-Pfad, fehlender `ReadableExt`-Import, Lifetime-/Borrow-Fehler, ein Testfixture mit vertauschten Antworten, `use_catalog_loader` nirgends aufgerufen, kein Spec-Fall). Der Bestand wurde gegen das JS abgeglichen und die Lücken geschlossen.

**Umfang**
- `companion-core::assets_url`: jeder URL-Bauer aus `ui/shared.js` (`iconUrl`, `itemIconUrl`, `champById` inkl. JADE-Offset 60000..60999, `champIconUrl`, `abilityIconUrl` für Id- und Objektpfad, `runeIconUrl`, `runeShardIconUrl`, `spellIconUrl`) und die drei aus `ui/profile-view.js:294-325`; dazu die Parser für `get_item_db`/`get_static_meta` (Backend- und Mock-Form) und `patch_prefix`. Golden-Datei `tests/golden/assets_url.json`: **66 Fälle** aus dem laufenden JS.
- `companion-core::sequence::LoadSequence`: Sequenzzähler (`begin`, `is_current`), pur getestet (3 Tests).
- `companion-app::data::{static_data, champion, builds}`: `static_data` lädt beide Kataloge beim Start (sobald der Storage-Snapshot da ist) und bei jedem Sprachwechsel, getrennte Zustände Laden/Fehler/bereit je Kette, ein Sequenzzähler verwirft überholte Antworten; `champion` bildet `selectChampion` (`currentChamp`, `lastChamp_v1`, `favChamps_v1`, Start-Restore) ab; `builds` bildet `builds_v2` (inkl. Migration aus `builds_v1`/`build`), `skips_v1`, `skillOrder_v1`, `flexTarget_v1` über den `PrefStore` ab. JSON-Formen byte-gleich: unbekannte Felder bleiben erhalten, die JS-Schlüsselreihenfolge (ganzzahlige Schlüssel zuerst, aufsteigend) wird nachgebildet; ein unveränderter Roundtrip schreibt nichts.
- `AppState::with_store` bündelt Lesen und Schreiben der Helfer und flusht die entstandenen `storage_set`/`storage_remove`; das `locale`-Event speichert `locale_v1` wie `LolData.setLocale`; der Start-Restore läuft vor `boot_ready`.
- Web-Hook `window.__companionData = { locale, itemCount, version, patch }` (Gegenstück zum `LolData`-Global; Spec-Regel 6), nur für die jüngste Anfrage veröffentlicht.

**Orakel**
- Golden: `tests/golden/assets_url.json` = Ausgabe von `node tools/oracle/run.mjs` (Kopie angelegt, Lauf, `cmp` identisch; `run.mjs --check` Exit 0).
- Unit-Tests mit Fake-`Backend` (`static_data`): Laden, Fehler je Kette unabhängig, fehlerhafte Antwort, Sprachwechsel mit überholter, geparkter Anfrage (zwei Loads, nur der jüngste rendert), Sequenz-Zustandsautomat.
- Spec `tests/preview/next/data.spec.js` (2 Fälle, in `next-parity.json` als `"next/data.spec.js": "all"`): Item-DB und Meta kommen aus dem Mock (`itemCount > 0`, genau ein Load je Command beim Start); ein `locale`-Event lädt beide Kataloge für `de_DE` neu, dieselbe Sprache erneut startet keinen weiteren Load. Rot-vor-Grün: ohne den Aufruf von `use_catalog_loader` beide Fälle rot, mit ihm grün.

**Mutationsproben**
1. `sequence.rs`: `seq == self.latest` → `seq <= self.latest`: `tests/sequence.rs` 2 rot, `static_data` 2 rot (`a_newer_load_discards_the_stale_responses`, `stale_applies_are_rejected…`); zurückgestellt (`cmp` identisch).
2. `assets_url.rs`: JADE-Fenster `60000..=60999` → `60000..=60998`: zuerst grün (Lücke im Golden: das Fensterende wurde nie mit vorhandener Basis-Id geprüft); zwei Golden-Fälle ergänzt (`champ-by-id-jade-window-end`, `champ-by-id-past-jade-window`), danach rot; zurückgestellt.

**Gates (alle Exit 0):** `scripts/gates.sh rust` (companion-app: 32 Lib-Tests, davon 30 in `data::`; core: `assets_url` 5, `sequence` 3), `win`, `next` (11 passed, davon 2 neu), `js` (inkl. `oracle:check`).

**Zusätzliche Datei (Begründung, Regel 4):** `vite.next.config.mjs` — `fixturesRoot` zeigte auf `./tests/fixtures/`, die Fixtures liegen unter `ui/tests/fixtures/` (der alte Server hat `ui/` als Root). Der Mock beantwortet `get_item_db`/`get_static_meta` aus `items-preview-16.18.1.json` und scheiterte deshalb mit HTTP 500 („Preview item metadata unavailable"). Eine Zeile plus Kommentar. Ticket 46 hatte das nicht bemerkt, weil die Shell den Mock nie danach fragte.

**Offen bis Push:** Der Desktop-Build (Windows) nutzt bis zum Desktop-Backend den `StubBackend`; dort endet der Katalog-Load im Fehlerzustand.
### Nachbesserung (Review)

- **Test-Hook nur im Web-Build:** Veröffentlichung von `window.__companionData` und der Aufruf sind jetzt auf `target_arch = "wasm32"` begrenzt (vorher auch `windows`), weil nur Specs des Web-Builds den Hook lesen (Spec „Muster: Dioxus-Bereich“, Schritt 6).
- **JADE-Grenzfall wirksam:** `champ-by-id-past-jade-window` bietet für die Anfrage 61000 die Basis-Id 1000 im Katalog an und erwartet weiterhin null; Golden neu aus dem echten JS (`cmp` identisch, `run.mjs --check` Exit 0). Mutationsprobe: Fensterende `..=61000` → `case champ-by-id-past-jade-window diverges from the golden`, zurückgestellt.
- **Verspätete Fehlerantworten getestet:** `DeferredBackend` kann jetzt `Err` liefern; neu `a_stale_error_never_overwrites_the_newer_catalogs` (älterer Item- UND Meta-Request enden nach dem neueren Load mit `Err`, der bereite Zustand bleibt) und `a_stale_error_leaves_a_still_loading_chain_loading` (reiner Zustandsautomat: ein alter Fehler lässt eine noch ladende Kette auf Laden, der Fehler der jüngsten Anfrage landet). Mutationsprobe: Staleness-Prüfung nur für `Ok` → beide neuen Tests rot, zurückgestellt.
- **Kommentar-Banner entfernt:** die Trennzeilen in `builds.rs` und `static_data.rs` (drei in den Tests) sind weg (CLAUDE.md:173).
- **StateCard-Befund:** vom Orchestrator verworfen; Ticket 47 verlangt Zustände, die Darstellung über `StateCard` gehört zu den Tab-Tickets 48–61.
- Gates danach: `rust` (companion-app 34 Lib-Tests), `win`, `next` (11 passed), `js` je Exit 0.

CHANGELOG-Zeile: - **App-Datenlayer (Ticket 47):** die Dioxus-App lädt Item-DB und Champion-/Runen-/Spell-Meta über den `Backend`-Trait (Start und Sprachwechsel; Laden/Fehler/bereit je Kette, ein Sequenzzähler verwirft überholte Antworten), hält die Champion-Auswahl (`currentChamp`, `lastChamp_v1`, `favChamps_v1`, Start-Restore) und die gespeicherten Builds (`builds_v2` mit Migration, `skips_v1`, `skillOrder_v1`, `flexTarget_v1`) byte-gleich zur alten UI im `PrefStore`; neu `companion-core::assets_url` (alle Bild-URL-Bauer aus `shared.js` und `profile-view.js`, 66 Golden-Fälle aus dem laufenden JS) und `companion-core::sequence`; `vite.next.config.mjs` liefert die Mock-Fixtures aus `ui/tests/fixtures/`. Warum: die Tab-Flächen der folgenden Tickets brauchen das Gegenstück zu `LolData` als reaktiven Zustand. Gates: `rust`, `win`, `next` (11 Specs, 2 neu: Item-DB aus dem Mock, Sprachwechsel), `js` je Exit 0; Mutationsproben am Sequenzzähler und am JADE-Fenster rot.
