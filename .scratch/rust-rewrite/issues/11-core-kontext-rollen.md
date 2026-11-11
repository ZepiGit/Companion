# 11 — Core: Kontext und Rollen
Status: ready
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
