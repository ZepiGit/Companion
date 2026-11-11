# 19 — Core: i18n und getypte Prefs
Status: ready
Blocked by: 10
Phase: P1
Type: task

## Ziel
`companion_core::i18n` übersetzt die 1.020 Keys mit derselben Fallback-Regel, und `companion_core::prefs` gibt getypten Zugriff auf alle 52 Storage-Keys bei unveränderter Schreibweise.

## Lies zuerst
- `ui/i18n.js:1-80` (Sprachen, `t`, `baguettify`, Sprachwahl) und der Aufbau von `DICT` ab :81
- `ui/storage.js` (ganz), `ui/tests/storage.test.mjs` (11 Fälle)
- `contract.md` Abschnitt 4

## Ändere/Erzeuge
- `tools/oracle/export-i18n.mjs`, `crates/companion-core/assets/i18n.json`
- `crates/companion-core/src/{i18n,prefs}.rs`, `tests/i18n.rs`, `tests/prefs.rs`, `tests/golden/{i18n,prefs}.json`, `tools/oracle/cases/{i18n,prefs}.mjs`
- `package.json` (`oracle:check` prüft auch `i18n.json`), `CHANGELOG.md`

## Schritte
1. `export-i18n.mjs` lädt `ui/i18n.js` und schreibt `DICT` als `{ key: { en, de, es, ko } }` nach `assets/i18n.json`, Keys sortiert. Solange `ui/i18n.js` existiert, ist diese Datei abgeleitet: `--check` hält sie synchron.
2. `i18n`: `pub fn t(key: &str, lang: Lang) -> Cow<str>`; fehlender Key → der Key; `Lang::Fr` → `baguettify(en)`; sonst `lang` → `en` → Key. Das Wörterbuch wird per `include_str!` eingebettet und einmal geparst.
3. Golden: `I18N.t` für 60 Keys × 5 Sprachen, darunter Keys ohne `ko` oder `es` und ein unbekannter Key. Zusätzlicher Rust-Test: Anzahl der Keys in `i18n.json` gleich der Anzahl in `DICT`.
4. `prefs`: ein Enum oder Konstanten für jeden Key aus `contract.md` Abschnitt 4 mit getyptem Lesen und Schreiben (`bool` als `"1"`/`"0"`, JSON-Werte als serde-Structs). Ein `PrefStore` hält die Map, wendet `app-storage-changed` an, ignoriert die eigene `sourceId` und rollt bei gemeldetem Schreibfehler zurück — nach `ui/storage.js` und den 11 Testfällen.
5. Test: Jeder Key aus `contract.md` kommt in `prefs.rs` genau einmal vor (ein Test zählt sie gegen eine Liste).

## Orakel
Golden-Dateien `i18n.json` und `prefs.json`; der Zähl-Test. Mutationsprobe: vertausche die Fallback-Reihenfolge, sieh Rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- 1.020 Keys (oder die tatsächliche Zahl, im Answer notiert) sind eingebettet.
- Zuordnungstabelle für die 11 Storage-Fälle im Answer.
- Commit `feat(core): port i18n lookup and typed prefs`.

## Grenzen
Kein Key wird umbenannt, keine Übersetzung geändert.

## Answer
