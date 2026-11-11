# 47 — Dioxus: Datenlayer (Item-DB, Meta, Bilder-URLs, Champion-Auswahl)
Status: ready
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
