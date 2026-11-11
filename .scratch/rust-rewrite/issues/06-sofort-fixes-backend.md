# 06 — Sofort-Fixes im Backend: Update-URL und Float-Sortierung
Status: ready
Blocked by: 02, 03
Phase: P0
Type: task

## Ziel
Der Update-Check nennt das richtige Repo an genau einer Stelle, und sieben Sortierungen in `recommendations.rs` können bei NaN nicht mehr abbrechen.

## Lies zuerst
- `src-tauri/src/updates.rs` (ganz, inklusive der Tests am Dateiende)
- `src-tauri/src/recommendations.rs` um die Zeilen 2955, 2993, 2996, 2998, 3661, 3663, 3666 (`grep -n "partial_cmp" src-tauri/src/recommendations.rs`)
- `.scratch/rust-rewrite/baseline.md` (Zeile `backend-tests-lokal:`)

## Ändere/Erzeuge
- `src-tauri/src/updates.rs`, `src-tauri/src/recommendations.rs`, `CHANGELOG.md`

## Schritte
1. **updates.rs.** Heute stehen `ZepiGit/LoLCompanion` in `RELEASES_URL` (Zeile 11) und im Präfix von `valid_release_url` (Zeile 123). Das Repo heißt `ZepiGit/Companion`.
   - Führe `const REPO: &str = "ZepiGit/Companion";` ein und leite beide Stellen daraus ab (`format!`).
   - Ergänze am Modulkopf einen Kommentar: Der Check liefert `None`, solange das Repo privat ist, weil GitHub anonyme Anfragen an private Repos mit 404 beantwortet (geprüft am 2026-11-11).
   - Test zuerst: ein Test, der `valid_release_url("https://github.com/ZepiGit/Companion/releases/tag/v1")` als gültig und dieselbe URL mit `LoLCompanion` als ungültig erwartet. Passe bestehende Tests an, die den alten Namen fest verdrahten.
2. **recommendations.rs.** Ersetze an den sieben Stellen `x.partial_cmp(&y).unwrap()` durch `x.total_cmp(&y)`; behalte die Reihenfolge der Operanden (auf- oder absteigend) exakt bei.
   - Test zuerst: ein Test, der eine der betroffenen Sortierfunktionen mit einem NaN-Wert aufruft und erwartet, dass sie zurückkehrt. Ist die Funktion privat und nicht direkt erreichbar, schreibe den Test im selben Modul.
3. Tests ausführen: Steht in `baseline.md` `backend-tests-lokal: ja`, nutze den dort notierten Befehl mit Filter (`updates::` und den Namen deines neuen Tests). Steht dort `nein`, trage unter `## Answer` ein: „Offen bis Push: `cargo test` für updates.rs und recommendations.rs".

## Orakel
Die zwei neuen Tests; `scripts/gates.sh win` beweist, dass der Code für Windows kompiliert und clippy-sauber ist. Mutationsprobe: setze `REPO` kurz auf den alten Namen und sieh den neuen Test rot (nur wenn Tests lokal laufen).

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- `grep -c "LoLCompanion/" src-tauri/src/updates.rs` zählt nur noch den User-Agent `LoLCompanion/<version>` (Zeile 9), keine URL.
- `grep -c "partial_cmp" src-tauri/src/recommendations.rs` liefert 0 für Nicht-Test-Code.
- Commit `fix: point the update check at the renamed repo and make float sorts total`.

## Grenzen
`game_config.rs` bleibt unberührt. Das blockierende Datei-I/O (`mayhem.rs:149`, `recommendations.rs:144`) gehört zu Ticket 45.

## Answer
