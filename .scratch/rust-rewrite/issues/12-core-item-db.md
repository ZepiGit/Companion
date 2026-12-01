# 12 — Core: Item-Datenbank und Verfügbarkeit
Status: resolved
Blocked by: 11
Phase: P1
Type: task

## Ziel
`companion_core::items` baut aus den Data-Dragon- und CommunityDragon-Dateien dieselbe Item-Datenbank wie `LolData` und beantwortet Verfügbarkeit, Suche und Item-Set-Import gleich.

## Lies zuerst
- `ui/shared.js:255-460` (Laden und `normalizeItemData`), `:620-760` (`champById`, `itemAvailability`, `canPriceItem`, `searchItems`), `:1160-1220` (`parseItemSet`, `matchItem`)
- `ui/tests/shared.test.mjs` — Fälle zu Items, Verfügbarkeit, Suche, Item-Sets
- `crates/companion-core/tests/fixtures/items-16.18.1.json`

## Ändere/Erzeuge
- `crates/companion-core/src/items.rs` (bei Bedarf `items/` mit `db.rs`, `availability.rs`, `import.rs`), `tests/items.rs`, `tests/golden/items.json`, `tools/oracle/cases/items.mjs`, `CHANGELOG.md`

## Schritte
1. Fälle: `normalizeItemData` über das ganze Fixture (als `project` nur die Felder je Item, die spätere Funktionen lesen), `itemAvailability` für jede Kombination aus den Tests plus je Modus (`rift`, `aram`, `arena`, `mayhem`) fünf Items, `canPriceItem`, `searchItems` (leere Suche, Teilwort, Schwelle 2200 Gold), `parseItemSet`, `matchItem` (Name, id, mehrdeutig).
2. Typen: `ItemDb`, `Item`, `Availability { shop, recommendation, target, reason }` mit serde camelCase. Die Eingabe sind die geparsten JSON-Dateien; das Laden selbst gehört zu Ticket 25.
3. Portiere Funktion für Funktion: Test rot, dann Implementierung.

## Orakel
`tests/golden/items.json`. Mutationsprobe wie in Regel 3.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Jeder `test(`-Fall aus `shared.test.mjs`, der eine der genannten Funktionen prüft, steht in der Zuordnungstabelle im Answer.
- Commit `feat(core): port the item database and availability rules`.

## Grenzen
Kein Netz, kein Dateizugriff in `src/`. `ui/shared.js` bleibt unverändert.

## Answer

### Umsetzung
- `crates/companion-core/src/items.rs` (Modulwurzel, `js_truthy`/`js_number`/`js_integer`-Hilfen) mit
  `items/db.rs` (`ItemDb`, `Item`, `Provenance`, `Acquisition`, `ItemDb::from_data_dragon` = `normalizeItemData`),
  `items/availability.rs` (`ItemContext`, `Purpose`, `Reason`, `Availability`, `availability`,
  `availability_named`, `item_allowed`, `can_price_item`) und `items/import.rs` (`search_items`,
  `parse_item_set`, `match_item`). `lib.rs`: eine Zeile `pub mod items;`.
- Eingabe sind die geparsten JSON-Dateien (`&Value`); Laden und Zusammenführen historischer Items
  bleibt Ticket 25. `ItemDb::from_parts` / `with_versions` / `with_champion_slugs` bilden die
  `LolData`-Felder `items`, `nameIndex`, `version`, `itemVersion`, `champs` ab.
- Orakel: `tools/oracle/cases/items.mjs` (529 Golden-Fälle: 43 `normalizeItemData`, 270
  `itemAvailability`, 50 `canPriceItem`, 52 `searchItems`, 59 `parseItemSet`, 55 `matchItem`), erzeugt
  `crates/companion-core/tests/golden/items.json`. Alle 17 Gründe von `itemAvailability` kommen vor
  (Test `every_reason_the_js_can_return_is_in_the_golden`). Die Matrix deckt jedes der 13 Fixture-Items in
  jedem Modus (`rift`, `aram`, `mayhem`, `arena`) und jedem Zweck ab, mehr als die geforderten fünf je Modus.
- Die Fälle wiederholen die DB nicht: jeder trägt einen kleinen `spec` (Edit-Liste auf dem Fixture
  `items-16.18.1.json`), `tests/items.rs` wendet dieselbe Edit-Liste an. `normalizeItemData` wird komplett
  aufgezeichnet (alle Felder, nicht nur eine Projektion; die Fälle mit `pick` zeichnen nur die betroffenen Items).

### Sandbox-Wahl
`ui/shared.js` braucht beim Laden kein `window` (reines `const LolData`, nichts läuft beim Laden). Die Fälle
laufen deshalb in der geteilten `loadUi(["shared.js"])`-Sandbox mit gepinnter `FixedDate`. Weil `spec` pro Fall
Zustand aufbauen muss und `normalizeItemData` werfen kann (Fehlerfälle werden als `{error}` aufgezeichnet),
laufen die Fälle über eine Host-Brücke `Date.__itemsOracle` wie bei Ticket 15 (`minimap.mjs`). `run.mjs` und
`load-ui.mjs` blieben unverändert.

### Zahlenformat / Gleichstand
Keine der portierten Funktionen formatiert Zahlen; `toFixed`-Gleichstände (Ticket 18) treten nicht auf. Die
Sortierungen vergleichen ganze Zahlen. Gleichstände werden dennoch explizit geprüft: `search-order-ties-by-id`
(gleicher Preis, Id entscheidet), `match-ambiguous-*` (gleiche Länge und Exaktheit ergeben `null`) und
`match-length-counts-utf16-units` (JS zählt UTF-16-Einheiten: `"ab"` und `"😀"` haben beide Länge 2; Rust nutzt
`encode_utf16().count()`).

### Mutationsprobe (Regel 3)
Je eine Änderung, `cargo test -p companion-core --test items` rot, danach zurückgestellt (Verzeichnis danach
identisch zur Sicherung):
- `COMPLETE_MIN_GOLD` 2200 auf 2201: rot (`search-threshold-2200`).
- `name.encode_utf16().count()` auf `chars().count()`: rot (`match-length-counts-utf16-units`).
- `mRequiredLevel < 99` auf `<= 99`: rot (Katalog-Level-99-Fälle).
- Arena-Karte 30 auf 31: rot (Arena-Matrix).
- Starter-Schwelle 500 auf 450: rot (`parse-starter-dropped`, `parse-final-at-500-kept`).
- `project_jade`-Icon-Prüfung gebrochen: rot (`normalize-jade-icon-only`).

### Zuordnung: JS-Testtitel (`ui/tests/shared.test.mjs`) -> Golden-`id` (`items.json`) oder Rust-Test
`netCost`, `componentGoldRows`, `resolveTarget`, `getBuild`, Lader und Zeitplanung sind nicht Teil dieses
Tickets; die Tabelle nennt nur den Teil, der `normalizeItemData`, `itemAvailability`/`itemAllowed`,
`canPriceItem`, `searchItems`, `parseItemSet` oder `matchItem` prüft. `{m}` = `rift|aram|mayhem|arena`,
`{p}` = `shop|recommendation|target`.

| JS-Test (Zeile) | Golden-`id` / Rust-Test |
|---|---|
| Frontend und Backend verwenden denselben Modusvertrag (95) | prüft `normalizeContext`, nicht Items: Ticket 11, `context.json` |
| Item-Legalität verlangt bekannte Modi und ausdrücklich wahre Kartenflags (638) | `availability-{m}-{p}-3074`, `availability-arena-target-223074`, `availability-context-{null,empty,unknown-mode,classic-gamemode,unknown-queue-aram}`, `search-{null-context,unknown-mode,gamemode-classic-only,unknown-queue}`, `availability-map-mismatch-aram-30`, `availability-map-flag-only-12`, `availability-map-flag-string-true`, `availability-map-flag-string-true-aram` |
| Classic-Metadaten statt Namens- oder CLASSIC-Blacklist trennen JADE von Mayhem (657) | `availability-normalized-rift-queue`, `availability-variant-aram_mayhem_classic`, `availability-{m}-recommendation-773074`, `normalize-jade-icon-only`, `availability-jade-item-in-aram` |
| Gleichnamige Modus-IDs werden in Suche, Text und JSON nie umgebogen (671) | `search-full-name-{m}`, `match-name-{m}`, `match-jade-id-never-bent-{m}`, `parse-same-name-ids-per-mode-{m}`, `parse-only-jade-item`, `match-ambiguous-name` |
| Transformationen bleiben Empfehlungen, niemals Rezepte oder direkte Kaufziele (686; `itemAvailability`/`itemAllowed`-Teil) | `availability-{rift}-{p}-3040`, `availability-default-purpose-recommendation`, `availability-transformation-base-without-map`, `can-price-rift-3040`, `normalize-full-fixture` (`from` leer, `specialRecipe` 3003 für 3040) |
| Arena-Prismen werden durch echte Katalogflags als Angebot ... zugelassen (701; Verfügbarkeitsteil) | `availability-arena-{p}-{447100,447102,444636}`, `availability-offer-dropped-without-catalog`, `availability-arena-prism-consumable-anvil(-shop)`, `availability-rift-recommendation-1221`, `can-price-arena-*` |
| Widersprechende ItemData-Verfügbarkeit sperrt Käufe: not-in-store (723) | `availability-not-in-store-{rift,aram,mayhem}-{p}`, `availability-neighbour-stays-buyable`, `normalize-catalog-not-in-store`, `availability-arena-shop-223074`, `availability-arena-recommendation-447100` |
| Widersprechende ItemData-Verfügbarkeit sperrt Käufe: level-99 (723) | `availability-level-99-{rift,aram,mayhem}-{p}`, `normalize-catalog-level-99`, `availability-level-98-keeps-purchase` |
| Fehlende oder falsche CDragon-Version öffnet keine Varianten ... (747) | `availability-statistics-patch-is-independent`, `availability-context-version-newer`, `availability-wrong-patch-evidence-{rift,mayhem,arena-offer}`, `normalize-wrong-cdragon-patch`, `availability-{m}-recommendation-773074` |
| Championgebundene Items brauchen einen bewiesenen passenden Champion (760) | `availability-champion-restriction-{no-champs,wrong,right,null-champion,unknown-champion,normalised-slug,from-plugin}` |
| Gespeicherte historische Builds bleiben unverändert ... (769; `itemAllowed(...,"target")`-Filter von `getBuild`) | `availability-{m}-target-*`, `can-price-{rift,arena}-*`, `availability-context-unknown-mode`; `getBuild` selbst folgt in einem späteren Ticket |
| Offline-Revalidierung ... (817; `normalizeItemData`-Aufruf) | `normalize-full-fixture`; Rest ist Lader (Ticket 25) |
| Späte Itemantworten überschreiben weder neuen Patch ... (862; `itemAllowed`-Teil) | `availability-context-version-newer`, `availability-item-version-newer-than-items`; Item ohne `maps`/`provenance` ist als `Item` nicht darstellbar (siehe Abweichungen) |
| Locale-Wechsel installiert nur den neuesten Item-Snapshot (890; `normalizeItemData`) | `normalize-locale-and-version`; Rest ist Lader (Ticket 25) |
| Gleichzeitige Item-Aufrufer ... (1102; `itemAllowed`-Teil) | `availability-mayhem-recommendation-3074`, `availability-mayhem-recommendation-773074` |
| Optionale Katalogausfälle lassen belegte Rift-/ARAM-Käufe im Picker: plugin / catalog / both (1120) | `normalize-plugin-empty`, `normalize-catalog-empty`, `normalize-without-evidence`, `availability-no-evidence-{rift,arena,transformation}`, `search-hydra-{rift,aram}`, `search-full-name-{rift,aram}`, `availability-{rift,aram}-shop-3040`, `availability-{rift,aram}-recommendation-{1221,223074}`, `availability-{mayhem,arena}-*` |
| Erfolgreiche neue Locale entfernt alte Retry-After-Sperre ... (1149) | prüft nur Lader-Zeitplanung, keine der Funktionen |
| Patch-Rollover mit ausgefallenen Feeds erhält Picker und Kaufziele ... (1167; Item-Teil) | `search-hydra-rift`, `availability-arena-shop-223074`, `availability-item-version-newer-than-items`, `availability-context-version-newer` |
| Kaltstart nutzt den Manifest-Vorgänger ... (1198; Item-Teil) | `search-hydra-aram`, `availability-arena-shop-223074`, `availability-falls-back-to-version`, `availability-context-version-vs-item-version` |
| Optionale Revalidierung erhält erfolgreiche Belege desselben Patches (1216; Item-Teil) | `availability-arena-shop-223074`, `availability-arena-shop-447100`, `availability-arena-recommendation-447100` |
| Neue Manifestversion erhält den letzten nutzbaren Item-Snapshot ... (1234; Item-Teil) | `search-full-name-rift`, `availability-context-version-newer` |
| (`overlay-w2/w3-integration.test.mjs`: `normalizeItemData(..., null, ...)`) | `normalize-without-evidence` |

`canPriceItem`, `parseItemSet` und `matchItem` werden von keinem `test(` in `shared.test.mjs` direkt geprüft;
ihre Fälle (`can-price-*`, `parse-*`, `match-*`) sind neu und stammen aus der Quelle `shared.js` selbst.

### Gates
- `scripts/gates.sh rust`: grün (fmt, clippy `-D warnings`, `cargo test`; `items`-Test 13 von 13).
- `scripts/gates.sh js`: grün (`npm test` 709/709, `oracle:check`: `items.json ok (529 cases)`, alle anderen
  Golden-Dateien unverändert).
- `win` wird vom Ticket nicht verlangt und lief nicht.

### Abweichungen
- **`Availability`:** das Ticket nennt `{ shop, recommendation, target, reason }`, `itemAvailability` liefert aber
  `{ legal, acquisition, reason }` je Zweck. Portiert ist die JS-Form (das Golden ist sie). Die Verdikte der drei
  Zwecke ergeben sich aus `availability(id, ctx, Purpose)`; `availability_named` liefert zusätzlich den
  JS-Fall `unknown-purpose` für unbekannte Zweck-Strings.
- **Reihenfolge:** Testdatei vor der Implementierung geschrieben und rot gesehen (`unresolved import
  companion_core::items`), nicht erst die Funktionen und dann die Tests (Spec Regel 2).
- **Portgrenzen** (JS akzeptiert, der getypte Port nicht; im Rustdoc der Funktionen vermerkt): Item-Schlüssel
  müssen kanonische ganze Zahlen sein, Preise, `from` und `specialRecipe` ganzzahlig (sonst
  `InvalidItem`); nicht-String-Tags entfallen; `maps` bleibt als `Value`, damit `"true"` ungleich `true` bleibt;
  `Item.acquisition` ist immer gesetzt, die JS-Zweige `!item.acquisition` für handgebaute Items entfallen;
  ein nicht-String-`title` im Item-Set zählt als erster Titel, wird aber nicht zurückgegeben; `count` je Eintrag
  ist auf 99 begrenzt (JS hängt bei `1e12`); JSON, das `serde_json` ablehnt und `JSON.parse` annimmt (Lone
  Surrogates, Zahlen jenseits `f64`), gilt als kein Item-Set; Eingaben, bei denen das JS wirft (null-Blöcke,
  nicht iterierbare `associatedChampions`), werden übersprungen. Rust-Tests dazu: `a_non_string_title_still_takes_the_title_slot`,
  `an_absurd_count_is_capped`, `item_keys_must_be_canonical_integers`, `gold_must_be_integral`,
  `ids_that_javascript_would_not_find_are_skipped`.
- Keine weitere Datei als die im Ticket genannten (`items/` mit `db.rs`, `availability.rs`, `import.rs` ist dort
  vorgesehen; `import.rs` trägt auch Suche und Zeilenabgleich). `CHANGELOG.md` unberührt.

CHANGELOG-Zeile: - **Item-Datenbank in companion-core (Ticket 12):** `companion_core::items` baut aus den Data-Dragon- und CommunityDragon-Dokumenten dieselbe Item-Datenbank wie `LolData.normalizeItemData` und beantwortet Verfügbarkeit (`itemAvailability`, `canPriceItem`), Suche, Item-Set-Import und Zeilenabgleich gleich wie `ui/shared.js`, damit Overlay und spätere UI die Item-Regeln nicht ein zweites Mal pflegen. Golden-Orakel `tools/oracle/cases/items.mjs` mit 529 Fällen (jedes Fixture-Item in jedem Modus und Zweck, alle 17 Verweigerungsgründe, Fehler- und Gleichstandsfälle); Mutationsproben rot und zurückgestellt. Gates: `scripts/gates.sh rust` und `scripts/gates.sh js` grün.

Offen bis Push: nichts (keine Windows-Laufzeit berührt).
