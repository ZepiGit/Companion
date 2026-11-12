# 19 — Core: i18n und getypte Prefs
Status: resolved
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

**Umsetzung.** `companion_core::i18n` bettet `crates/companion-core/assets/i18n.json` per
`include_str!` ein (einmal geparsed, Strings geleakt, Lookup ohne Allokation) und bietet
`t(key, lang)` mit der JS-Regel — fehlender Key → der Key, `Lang::Fr` → `baguettify(en)`, sonst
lang → en → Key — sowie `baguettify` mit exakter ECMAScript-`\s`-Klasse (U+FEFF rein, U+0085
raus). `companion_core::prefs` portiert den reinen Teil von `ui/storage.js`: `PrefStore` hält
die Map, wendet `app-storage-changed` an (`apply_remote_change`), ignoriert die eigene
`sourceId`, pendiert Schreibvorgänge (`WriteTicket`/`WriteCommand`) und rollt bei gemeldetem
Schreibfehler zurück (`write_failed`, Fehlerliste wie `writeFailures`,
`WRITE_FAILURE_MESSAGE` wie die AggregateError von `flush`). Alle 52 Storage-Keys aus
contract.md Abschnitt 4 liegen im `keys`-Modul mit getyptem Lesen/Schreiben (bool als
`"1"`/`"0"`, Zahlen, JSON als serde-Structs: `BuildHotkeys` samt get/set-Normalisierung,
`OverlayHold`/`OverlayHoldEntry` + `hold_config_for` (Default hold on Tab), `PanelPos`,
`LoadingCalibration`, `RelicTrackerSettings`, `MinimapCalibrations` =
`BTreeMap<String, minimap::Calibration>`). `jungleTracker_v1` (Config gehört dem Backend) und
`builds_v2` (`BuildData` gehört ui/main.js) bleiben generisch über `get_json::<T>`, weil
contract.md ihre inneren Formen nicht auflöst — getypter Zugriff besteht trotzdem.

**Zahl der Keys/Sprachen.** 1020 DICT-Keys, alle vier Sprachen (en/de/es/ko) vollständig —
kein realer Key fehlt ko oder es (beim Export geprüft). Die im Ticket geforderten „Keys ohne
ko oder es" existieren in den Daten nicht; der lang→en-Fallback wird deshalb über zwei
synthetische Einträge gepinnt, die nur im Oracle-Sandbox-DICT bzw. im Test-Dictionary
existieren und nie nach `ui/i18n.js` oder in den Export wandern. Alle 52 Contract-Keys stehen
je genau einmal in `prefs::keys::KEYS` (Zähl-Test gegen die Contract-Liste).

**Golden.** `tests/golden/i18n.json`: 322 Fälle — 60 Keys × 5 Sprachen (en/de/fr/ko/es, davon
10 Format-Keys mit `{n}`/`{total}`), unbekannter Key in allen Sprachen, die zwei
synthetischen Fallback-Keys, 8 direkte `baguettify`-Fälle (inkl. U+00A0/U+FEFF/U+0085) und
`dict-key-count` für den Zähl-Test. `tests/golden/prefs.json`: 14 Szenarien gegen das echte
`ui/storage.js` in einer vm-Harness (Tauri-Stub nach ui/tests/storage.test.mjs), beobachtet
werden Backend-Calls, Change-Log, persistence-errors, Get-Ergebnisse und die Flush-Fehlermeldung.

**Zuordnungstabelle der 11 Storage-Testfälle** (ui/tests/storage.test.mjs):

| # | JS-Testfall | Portierung in companion-core |
|---|---|---|
| 1 | init uebergibt Altwerte, laedt SQLite und leert den Altbestand | Legacy-Migration/`localStorage` bleibt I/O; reiner Teil: Snapshot → Map (`PrefStore::with_snapshot`), Golden `init-pins-snapshot` |
| 2 | setItem und removeItem schreiben SQLite und melden lokale Aenderungen | `set_item`/`remove_item` → `StorageChange` + `WriteCommand` (`storage_set`/`storage_remove`), Golden `set-and-remove-write-through` |
| 3 | Backend-Event aktualisiert das Abbild eines anderen Fensters | `apply_remote_change` (fremde sourceId), Golden `remote-foreign-update` |
| 4 | eigene Backend-Echos ueberschreiben keinen neueren lokalen Write | `apply_remote_change` (eigene sourceId) poppt die Pendier-Queue, Golden `own-echo-keeps-newer-local` |
| 5 | Aenderungen waehrend des Snapshots gehen beim Start nicht verloren | Buffering ist Listener-I/O; reiner Teil: anwenden nach dem Snapshot, Golden `remote-during-init-applied-after-snapshot` |
| 6 | fehlgeschlagener Write rollt den sichtbaren Wert zurueck und flush lehnt ab | `write_failed` → Rollback + Fehlerliste + `WRITE_FAILURE_MESSAGE`, Golden `failed-write-rolls-back` |
| 7 | fehlgeschlagenes removeItem stellt den alten Wert wieder her | `write_failed` nach `remove_item`, Golden `failed-remove-restores` |
| 8 | neuerer erfolgreicher Write gewinnt trotz Fehler des ersten | `write_failed` mit `hasNewerOperation` → kein Rollback, Golden `newer-write-wins-despite-failure` |
| 9 | init rejects → degraded storage is usable | `createDegradedStorage`/boot ist Frontend-I/O, bleibt unportiert (companion-core hat kein I/O) |
| 10 | normal init → AppStorage works without degraded mode | get/set-Basis, abgedeckt durch die Goldens und die Typed-Tests |
| 11 | init timeout → watchdog fires and fallback activates | `boot()`-Watchdog ist Frontend-I/O, bleibt unportiert |

Zwei zusätzliche Szenarien über die 11 Fälle hinaus: `pending-local-write-wins` (fremdes Event
verliert gegen pendierenden lokalen Write) und `echo-consumed-failure-no-rollback` (Echo hat
den Queue-Eintrag verbraucht, der Fehlschlag rollt nicht zurück — der zweite schon).

**Mutationsprobe.** Fallback-Reihenfolge in `i18n.rs` vertauscht (`entry.de.or(entry.en)` →
`entry.en.or(entry.de)`): `cargo test --test i18n` rot — 2 von 3 Tests schlagen an
(`i18n_reproduces_the_js_golden`, `the_public_lookup_uses_the_embedded_catalog`), u. a.
„{n} of {total} cards match" statt „{n} von {total} Karten stimmen überein". Zurückgestellt,
danach wieder grün.

**Zusätzliche Dateien über die Ticketliste hinaus.** `tools/oracle/run.mjs`: `evaluateCase`
wartet jetzt auf Promise-Ergebnisse, weil die prefs-Szenarien die Write-Queue awaiten müssen,
damit Rollbacks sichtbar werden; synchrone Fälle liefern byte-identische Golden-Dateien
(context/minimap per `--check` verifiziert, `git diff` leer). `package.json`: über das
geforderte `oracle:check` hinaus auch `oracle` um `export-i18n.mjs` ergänzt, damit die
abgeleitete `assets/i18n.json` regenerierbar bleibt.

CHANGELOG-Zeile: - **i18n und getypte Prefs in companion-core (Ticket 19):** Die 1020
i18n-Keys (5 Sprachen: en/de/fr/ko/es — fr als Baguette-Transform, 4 Übersetzungsspalten)
liegen als per `include_str!` eingebetteter, einmal geparsedes Katalog-Golden hinter
`i18n::t` (Fallback lang→en→Key), die 52 Storage-Keys aus contract.md Abschnitt 4 hinter
getyptem Zugriff auf `prefs::PrefStore` mit der `ui/storage.js`-Mechanik (Remote-Änderungen,
eigene Echos, Pendier-Queue, Rollback bei Schreibfehlern); die Golden-Dateien
`tests/golden/i18n.json` (322 Fälle) und `tests/golden/prefs.json` (14 Szenarien) halten
beide Rust-Ports an den JS-Stand, `oracle:check` hält `assets/i18n.json` synchron. Gates:
rust, win, js.
