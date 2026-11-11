# 44 — `InProcBackend` und Vertragstest
Status: ready
Blocked by: 43
Phase: P4
Type: task

## Ziel
`companion_backend::InProcBackend` implementiert `trait Backend`: jeder der 62 Commands ist per Name mit JSON-Argumenten aufrufbar, jedes der 18 Events kommt im Strom an.

## Lies zuerst
- `crates/companion-ipc/src/{backend,commands,events}.rs`, `src-tauri/src/commands.rs`, `contract.md` Abschnitt 1
- Tauri-Doku zur Umbenennung von Command-Argumenten (snake_case → camelCase), Quelle im Answer

## Ändere/Erzeuge
- `crates/companion-backend/src/inproc.rs`, `src/startup.rs` (startet die Hintergrundaufgaben aus `contract.md` Abschnitt 5 ohne Tauri), `tests/contract.rs`, `CHANGELOG.md`

## Schritte
1. `InProcBackend::invoke(cmd, args)`: ein `match` über alle `CommandName`-Varianten; je Arm ein Argument-Struct mit `#[serde(rename_all = "camelCase")]`, das dieselben Namen annimmt wie Tauri, dann der Aufruf der Backend-Funktion, dann `serde_json::to_value`. Fehler behalten ihren Text.
2. `subscribe()` liefert den Strom des `EventBus`.
3. `startup::start(backend)` startet Game-Watcher, Hold-Key-Poller, Observer und Bridge in derselben Reihenfolge wie der setup-Hook; unter Nicht-Windows startet es nur die plattformneutralen Aufgaben.
4. `tests/contract.rs`:
   - Jede `CommandName`-Variante ergibt mit leeren Argumenten entweder ein Ergebnis oder einen Argument-Fehler, nie „unknown command".
   - Für jeden Command aus dem Mock (`tools/preview/mock-bootstrap.js:368-695`) werden die dort verwendeten Argumentnamen akzeptiert (der Test liest eine aus dem Mock exportierte Liste; ergänze dafür `tools/oracle/export-command-args.mjs`).
   - `storage_set` gefolgt von `subscribe` liefert `app-storage-changed` mit gleichem Key.
5. Die Tauri-Wrapper in `src-tauri/src/commands.rs` bleiben, wie sie sind.

## Orakel
`tests/contract.rs`. Mutationsprobe: entferne einen `match`-Arm, sieh den Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- 62 von 62 Commands sind im `match`; die Zahl steht im Answer.
- Commit `feat(backend): add the in-process backend and the contract test`.

## Grenzen
Kein Command ändert Namen, Argumente oder Ergebnisform.

## Answer
