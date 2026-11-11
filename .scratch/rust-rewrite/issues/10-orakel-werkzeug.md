# 10 — Orakel-Werkzeug und `companion-core`-Gerüst
Status: ready
Blocked by: 03
Phase: P1
Type: task

## Ziel
Ein Node-Werkzeug erzeugt aus dem laufenden JS Golden-Dateien; `companion-core` hat ein Test-Gerüst, das sie liest; ein erster Fall (`LolData.normalize`) läuft durch die ganze Kette.

## Lies zuerst
- `ui/tests/shared.test.mjs:1-120` (wie die Tests `ui/shared.js` in einen `vm`-Kontext laden)
- `ui/shared.js:1-30`, `tools/preview/fixtures.js:1-60` und `:880-900` (Aufbau von `scenarios`)
- `.scratch/rust-rewrite/porting-map.md` Abschnitt 2

## Ändere/Erzeuge
- `tools/oracle/load-ui.mjs`, `tools/oracle/run.mjs`, `tools/oracle/export-fixtures.mjs`, `tools/oracle/cases/context.mjs`
- `Cargo.toml` (Mitglied), `crates/companion-core/Cargo.toml`, `src/lib.rs`, `src/context.rs`, `tests/common/mod.rs`, `tests/context.rs`
- `crates/companion-core/tests/golden/context.json`, `crates/companion-core/tests/fixtures/` (Szenarien, `items-16.18.1.json`)
- `package.json` (Skripte `oracle`, `oracle:check`), `scripts/gates.sh` (`NEUTRAL_CRATES+=companion-core`; Stufe `js` ruft zusätzlich `npm run oracle:check`), `scripts/check-js.mjs` falls es Verzeichnisse aufzählt, `CHANGELOG.md`

## Dependencies
`serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`. Sonst keine.

## Schritte
1. `load-ui.mjs`: `loadUi(scripts: string[]) -> context` lädt die genannten `ui/*.js` in der Reihenfolge in einen `vm`-Kontext, so wie die bestehenden Tests es tun, und gibt den Kontext zurück.
2. Fall-Dateien: `tools/oracle/cases/<modul>.mjs` exportiert `{ module, scripts, cases: [{ id, fn, args, project? }] }`. `fn` ist ein Pfad wie `LolData.normalize`. `project` ist optional und bildet ein Ergebnis auf reines JSON ab (für `Map`, `Set`, `undefined`).
3. `run.mjs`: ohne Flag schreibt es je Modul `crates/companion-core/tests/golden/<modul>.json` als `{ "module": …, "cases": [{ "id", "fn", "args", "result" }] }`, Schlüssel in dieser Reihenfolge, zwei Leerzeichen Einzug, Zeilenende am Schluss. Mit `--check` erzeugt es im Speicher, vergleicht mit den Dateien und endet bei Abweichung mit Exit 1 und dem Namen der ersten abweichenden `id`.
4. `export-fixtures.mjs`: lädt `tools/preview/fixtures.js`, schreibt jedes Szenario nach `crates/companion-core/tests/fixtures/scenarios/<name>.json` und kopiert `ui/tests/fixtures/items-16.18.1.json` nach `crates/companion-core/tests/fixtures/`. Auch hier `--check`.
5. `companion-core`: `#![forbid(unsafe_code)]`; Modul `context` mit `pub fn normalize(s: &str) -> String` nach `ui/shared.js:19`.
6. `tests/common/mod.rs`: `load_golden(module) -> Vec<Case>` und `assert_json_close(actual, expected)` (Zahlen bis 1e-9 gleich, alles andere exakt).
7. Test zuerst: `tests/context.rs` iteriert die Fälle aus `context.json`, ruft je `fn` die Rust-Funktion und vergleicht. Mindestens acht Fälle für `LolData.normalize` (Leerzeichen, Satzzeichen, Groß/Klein, Umlaute, leerer String).

## Orakel
`npm run oracle:check` grün; `cargo test -p companion-core` grün. Mutationsprobe: ändere `normalize` in Rust (z. B. ohne Lowercase), sieh den Golden-Test rot; ändere eine Golden-Datei von Hand, sieh `oracle:check` rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- `node tools/oracle/run.mjs && git diff --exit-code crates/companion-core/tests/golden` zeigt keine Änderung.
- Die Szenario-Fixtures liegen als JSON vor; ihre Anzahl steht im Answer.
- Commit `feat: add the golden oracle tool and the companion-core crate`.

## Grenzen
`ui/*.js` bleibt unverändert. In `companion-core` gibt es kein I/O, keine Uhr und kein Netz.

## Answer
