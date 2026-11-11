# 10 — Orakel-Werkzeug und `companion-core`-Gerüst
Status: resolved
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

Umgesetzt wie beschrieben. Der Test wurde zuerst rot gesehen (Golden-Datei aus dem JS erzeugt,
`normalize` als Stub), dann grün implementiert.

- **Orakel-Kette:** `tools/oracle/load-ui.mjs` (vm-Kontext wie `ui/tests/shared.test.mjs`),
  `tools/oracle/cases/context.mjs` (12 Fälle für `LolData.normalize`: Leerzeichen, Satzzeichen,
  Groß/Klein, Umlaute, leerer String, NBSP/Tabs, nur strippbare Zeichen),
  `tools/oracle/run.mjs` (Golden-Dateien, `--check` nennt die erste abweichende `id`),
  `tools/oracle/export-fixtures.mjs` (Szenarien + Item-DB-Kopie, ebenfalls `--check`).
- **Szenario-Fixtures:** 41 (plus `items-16.18.1.json`, byte-exakt kopiert).
- **Uhr im Orakel gepinnt:** `fixtures.js` schreibt `Date.now()` in Felder von zwei Szenarien
  (`sourceGeneratedAtUnixSeconds` u. a.), der Export war dadurch zwischen Läufen nicht
  byte-stabil. Beide Orakel-Sandboxes bekommen deshalb eine `FixedDate`-Klasse mit
  `now = 1700000000000` — dem W2-Anker `W2_STALE_OBSERVED_AT_UNIX_MS`, damit clock-abgeleitete
  Felder zu den Konstanten passen. Danach ist `run.mjs && git diff --exit-code` über zwei Läufe
  sauber. `FixedDate` wird aus `load-ui.mjs` exportiert (eine Definition für beide Sandboxes).
- **`scripts/check-js.mjs`:** zählt Verzeichnisse explizit auf, daher `tools/oracle` ergänzt.
- **`package.json`:** `oracle` = `run.mjs && export-fixtures.mjs` (erzeugt beide),
  `oracle:check` = beide mit `--check`. Bestehende Skripte unangetastet.
- **Dependencies:** exakt `serde = { version = "1", features = ["derive"] }` und `serde_json = "1"`.
- **Mutationsprobe 1 (Rust):** `s.to_lowercase()` → `s.to_string()` kompiliert und der
  Golden-Test ist rot (`left: String("Goredrinker"), right: String("goredrinker")`);
  zurückgestellt, Test wieder grün, `git diff` an der Datei leer.
- **Mutationsprobe 2 (Golden):** `"result": "goredrinker"` von Hand auf `"goredrinkerX"` geändert,
  `npm run oracle:check` endet mit Exit 1 und `first diverging case: plain-lowercase`;
  per `node tools/oracle/run.mjs` aus dem JS regeneriert, `oracle:check` wieder grün.
- **Format-Lauf:** `cargo fmt --all` hat die Testscaffold-Dateien umgebrochen (erste `rust`-Stufe
  rot, danach grün); clippy verlangte eine echte Lesung von `GoldenCase.id` — die steckt jetzt in
  der Panic-Meldung des Dispatch („case <id>: no Rust port dispatches …").

CHANGELOG-Zeile: - **Golden-Orakel und companion-core (Ticket 10):** Das Node-Werkzeug `tools/oracle` erzeugt aus dem laufenden JS Golden-Dateien (12 Fälle für `LolData.normalize`) und 41 Szenario-Fixtures, das neue Crate `companion-core` liest sie und pinnt den ersten Rust-Port (`context::normalize`) auf denselben JSON-Vertrag. Warum: jeder weitere Port (Tickets 11 ff.) wird so gegen das echte JS-Verhalten getestet statt gegen Nachbau aus Erinnerung. Gates: `rust`, `win`, `js` (js jetzt inkl. `npm run oracle:check`), Mutationsprobe in beiden Richtungen rot/greift.
