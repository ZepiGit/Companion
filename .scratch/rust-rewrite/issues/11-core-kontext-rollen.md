# 11 — Core: Kontext und Rollen
Status: resolved
Blocked by: 10
Phase: P1
Type: task

## Ziel
`companion_core::context` normalisiert Rollen und Spielkontext wie `ui/shared.js`, und `src-tauri` nutzt dieselbe Implementierung statt einer zweiten.

## Lies zuerst
- `ui/shared.js:19-62` (`normalize`, `normalizeRole`, `normalizeContext`)
- `src-tauri/src/game_context.rs` (ganz), `src-tauri/src/fixtures/mode-context.json`
- `ui/tests/shared.test.mjs` — alle Fälle, die `normalizeRole`, `normalizeContext` oder `mode-context.json` nutzen (`grep -n "normalizeRole\|normalizeContext\|mode-context" ui/tests/shared.test.mjs`)

## Ändere/Erzeuge
- `crates/companion-core/src/context.rs`, `tests/context.rs`, `tests/golden/context.json`, `tools/oracle/cases/context.mjs`
- `src-tauri/Cargo.toml` (Pfad-Dependency `companion-core`), `src-tauri/src/game_context.rs`
- `CHANGELOG.md`

## Schritte
1. Erweitere `cases/context.mjs` um `LolData.normalizeRole` und `LolData.normalizeContext`: jeder Eintrag aus `mode-context.json` wird ein Fall; dazu jeder Eingabewert aus den genannten Tests.
2. Vergleiche `game_context.rs` mit dem JS. Die Rust-Logik zieht nach `companion_core::context` um; was das JS zusätzlich liefert (Rollen-Aliasse, Anwendbarkeits-Flags), kommt dort dazu. Typen sind Structs mit `#[serde(rename_all = "camelCase")]`, deren JSON der JS-Ausgabe entspricht.
3. `src-tauri/src/game_context.rs` wird zu einer dünnen Weiterleitung auf `companion_core::context` (öffentliche Namen bleiben, damit kein Aufrufer bricht). Tests aus der Datei ziehen mit um.
4. Weichen JS und Rust bei einem Fixture-Eintrag voneinander ab: Ändere keines von beiden. Notiere den Fall im Answer unter „Abweichung JS/Rust" und nimm die JS-Ausgabe als Golden.

## Orakel
Golden-Fälle aus `mode-context.json` und den JS-Tests; umgezogene Rust-Tests. Mutationsprobe wie in Regel 3.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Tabelle im Answer: JS-Testtitel → Golden-`id` oder Rust-Testname, für jeden genannten Fall.
- `grep -c "fn " src-tauri/src/game_context.rs` zeigt nur noch Weiterleitungen.
- Commit `feat(core): port context and role normalisation`.

## Grenzen
Kein Aufrufer von `game_context` in `src-tauri` ändert sein Verhalten.

## Answer

Ein vorheriger Lauf hatte den Code geschrieben und wurde vor den Gates abgebrochen. Dieser Lauf hat den
Stand gegen das Ticket geprüft (kein Code geändert), die Gates gefahren und die Proben gemacht.

### Umsetzung
- `companion_core::context` enthält jetzt `normalize_role` (JS `normalizeRole`: trim, Großschreibung,
  BOT/BOTTOM=ADC, UTILITY=SUPPORT, MIDDLE=MID, Unbekanntes unverändert), `canonical_role` (Filter auf die
  fünf Rollen), `mode`, `mode_with_map` (wortgleich aus `game_context.rs` umgezogen) und
  `normalize_context` mit dem Struct `GameContext` (`#[serde(rename_all = "camelCase")]`, JSON gleich
  `LolData.normalizeContext`, inklusive `runesApplicable`/`augmentsApplicable`).
- `src-tauri/src/game_context.rs`: vier `fn`, alle reine Weiterleitungen (`grep -c "fn "` = 4), Namen und
  Signaturen unverändert. Diff-Umfang: 11 Zeilen hinzu, 75 weg; keine neue Logik. `normalize` serialisiert
  `GameContext` nach `Value`; die Schlüsselmenge ist dieselbe wie zuvor.
- `src-tauri/Cargo.toml`: eine Zeile Pfad-Dependency `companion-core` (Workspace-Mitglied, keine neue
  Fremd-Dependency); `Cargo.lock` bekommt dazu eine Zeile.
- `companion-core` bleibt rein: `#![forbid(unsafe_code)]` steht in `lib.rs`; `context.rs` importiert nur
  `serde` und `serde_json`, kein `std::fs`/`std::time`/`std::net`, keine Uhr, kein I/O.
- `ui/*.js` unverändert (`git diff --stat -- ui` leer).

### Orakel
`node tools/oracle/run.mjs`: `context.json` 59 Fälle (11 `normalize` + 18 `normalizeRole` + 29
`normalizeContext`), Datei nach dem Lauf byte-gleich zum Stand davor (`cmp`), die anderen Golden-Dateien
unverändert. `oracle:check` meldet `golden/context.json ok (59 cases)`. Die „disk full"-Stacktraces in der
Ausgabe stammen vom absichtlichen Fehlerfall im `prefs`-Orakel, nicht von diesem Ticket.

### Mutationsprobe
1. `"UTILITY" => "SUPPORT"` zu `"SUPP"` in `normalize_role`: `context_reproduces_the_js_golden` rot.
2. `Some(2400 | 3270) => "MAYHEM"` zu `Some(2400)` in `mode`: beide Tests
   (`context_reproduces_the_js_golden`, `frontend_backend_share_mode_cases`) rot.
Beide Brüche zurückgestellt (`cmp` gegen Sicherungskopie), danach `2 passed`.

### Tabelle: JS-Test → Golden-`id` / Rust-Test
| JS-Testtitel / Eingabe | Golden-`id` oder Rust-Test |
|---|---|
| „Frontend und Backend verwenden denselben Modusvertrag", Fixture-Einträge 1–26 | `fixture-01` … `fixture-26` (Golden); Rust `frontend_backend_share_mode_cases` |
| dort: `augmentMode("ARAM")` → null / `augmentMode("KIWI")` → "mayhem" (`augmentMode` selbst gehört nicht zu diesem Ticket) | `augment-aram-null`, `augment-kiwi-mayhem` (Eingaben an `normalizeContext`) |
| `normalizeContext(input = {})` ohne Argument | `no-input-default` |
| `normalizeRole`: Alias-Tabelle | `role-alias-bot`, `-bottom`, `-utility`, `-middle` |
| `normalizeRole`: kanonische Rollen | `role-canonical-top`, `-jungle`, `-mid`, `-adc`, `-support` |
| `normalizeRole`: Champ-Select-Schreibweisen (`ui/main.js`) | `role-champ-select-top`, `-jungle`, `-middle`, `-bottom`, `-utility` |
| `normalizeRole`: trim/Großschreibung, leer, null, `AUTO` (`ui/trends.js`) | `role-trims-and-folds`, `role-empty-string`, `role-null-input`, `role-unknown-passes-through` |
| `trends.test.mjs:200` reicht `normalizeRole`/`normalizeContext` nur durch | keine eigene Eingabe; abgedeckt durch obige Fälle |
| umgezogener Rust-Test `frontend_backend_share_mode_cases` (aus `game_context.rs`) | `crates/companion-core/tests/context.rs::frontend_backend_share_mode_cases` |

### Abweichung JS/Rust
Kein Fixture-Eintrag weicht ab (alle 26 Golden-Fälle grün). Ein Randfall außerhalb der Fixture:
`normalizeContext({ gameMode: "classic", mapId: 11 })` (ohne `queueId`, klein oder mit Leerzeichen
geschrieben) liefert im JS `RIFT`, weil dort `raw` vorher getrimmt und großgeschrieben wird. Die
Rust-Logik (`mode_with_map`) vergleicht `raw == "CLASSIC"` auf dem Rohwert und liefert `UNKNOWN`. Das
war schon vor diesem Ticket so; laut Regel 4 unverändert gelassen und nicht als Golden aufgenommen (der
Test würde sonst rot). Realwerte kommen großgeschrieben, daher ohne Verhaltensänderung für Aufrufer.
Kleiner Folgepunkt gleicher Art: `normalize_role` nutzt Rusts `trim()` (U+0085 ja, U+FEFF nein), JS-`trim`
umgekehrt; bei Lane-Namen ohne Bedeutung.

### Gates
- `scripts/gates.sh rust` → Exit 0 (fmt, clippy `-D warnings`, Tests; `companion-core` context: 2 passed)
- `scripts/gates.sh win` → Exit 0 (clippy `x86_64-pc-windows-gnu`, ganzer Workspace)
- `scripts/gates.sh js` → Exit 0 (`npm test` 709/709, `oracle:check` alle vier Golden-Dateien ok)

### Offen bis Push
Nichts Windows-spezifisches. Die Tests aus `src-tauri` laufen nativ nicht (nur `clippy` im `win`-Gate);
der umgezogene Test liegt deshalb im nativ laufenden `companion-core`.

### CHANGELOG-Zeile
- **Kontext und Rollen in companion-core (Ticket 11):** `companion_core::context` normalisiert Rollen (`normalize_role`, Alias-Tabelle) und den Spielkontext (`GameContext`, Modus-Zulassung, Anwendbarkeits-Flags) wie `ui/shared.js`; `src-tauri/src/game_context.rs` ist nur noch eine dünne Weiterleitung, damit es keine zweite Implementierung gibt und das Orakel beide Seiten festnagelt. Gates: `rust`, `win`, `js` grün (709 JS-Tests, `oracle:check`), Mutationsprobe zweimal rot. 59 Golden-Fälle in `context.json` (11 `normalize`, 18 `normalizeRole`, 29 `normalizeContext`, davon 26 aus `mode-context.json`).
