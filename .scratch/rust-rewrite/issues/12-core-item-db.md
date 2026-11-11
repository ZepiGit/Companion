# 12 — Core: Item-Datenbank und Verfügbarkeit
Status: ready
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
