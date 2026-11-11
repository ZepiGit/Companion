# 06 — Sofort-Fixes im Backend: Update-URL und Float-Sortierung
Status: resolved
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

Umgesetzt vom Orchestrator, nachdem der Worker zweimal an der Concurrency-Grenze starb, bevor er Code schrieb.

### updates.rs

- `const REPO: &str = "ZepiGit/Companion";` neu. `RELEASES_URL` war eine `const` und konnte `format!` nicht aufnehmen; sie wurde zur Funktion `releases_url()`, einzige Aufrufstelle `latest_release` (`.get(releases_url())`). `valid_release_url` leitet den Präfix aus `REPO` ab (`format!("https://github.com/{REPO}/")`).
- `const GH_UA` (`LoLCompanion/<version>`, Zeile 12) unverändert. Der Asset-Name `LoLCompanion_0.2.0_x64-setup.exe` im Test-Fixture bleibt, weil er den Dateinamen prüft, nicht die Repo-URL.
- Kommentar am Modulkopf: der Check liefert `None`, solange das Repo privat ist (GitHub 404 auf anonyme Anfragen, geprüft 2026-11-11).
- Test ergänzt in `valid_release_url_rejects_foreign_hosts_and_metachars`: die neue URL gilt, dieselbe URL mit `LoLCompanion` gilt nicht. Die übrigen Fixtures des Tests, die den alten Namen fest verdrahteten, auf `ZepiGit/Companion` umgestellt.

### recommendations.rs

Alle sieben `partial_cmp(&…).unwrap()`-Stellen (2955, 2993, 2996, 2998, 3661, 3663, 3666 im Stand vor der Änderung) auf `total_cmp` umgestellt, Operandenreihenfolge unverändert. Zusätzlich die achte Stelle in der Tier-Sortierung (2286), die `partial_cmp(…).unwrap_or(Equal)` nutzte: `Equal` bei NaN ist selbst eine falsche Ordnung, `total_cmp` ist dort die konsistente Wahl. `grep -c partial_cmp` liefert danach 0.

Test zuerst: `matchup_envelope_sorts_with_nan_win_rates_without_panicking` ruft `matchup_envelope` mit einem `null`-Winrate auf (wird über `f()` zu NaN) und erwartet, dass die Sortierung zurückkehrt.

### Verifikation

- `baseline.md`: `backend-tests-lokal: nein`. Der Lib-Lauf unter wine (`cargo test --lib`) filtert die Tests heraus, weil `updates` und `recommendations` Module von `main.rs` sind, nicht der Lib. Der Bin-Lauf scheitert an der fehlenden `WebView2Loader.dll` (c0000135), wie in Ticket 02 belegt.
- `cargo fmt --all -- --check` → Exit 0.
- `cargo clippy --locked --target x86_64-pc-windows-gnu --all-targets --all-features -- -D warnings` → Exit 0 (1 min 16 s).

### Mutationsprobe

Nicht ausgeführt: sie verlangt einen lokalen Testlauf, und der steht erst nach einem Push zur Verfügung (siehe Offen).

### Abweichungen

Die Tier-Sortierung (2286) stand nicht auf der Sieben-Stellen-Liste des Tickets; sie ist die einzige weitere `partial_cmp`-Stelle und ohne den Ersatz wäre `grep -c partial_cmp` nicht 0 gewesen, was das Fertig-Kriterium verlangt.

CHANGELOG-Zeile: - **Update-Check und Float-Sortierung (Ticket 06):** der Update-Check leitet Releases-URL und Asset-Präfix aus `const REPO = "ZepiGit/Companion"` ab, und acht Float-Sortierungen in `recommendations.rs` nutzen `total_cmp` statt `partial_cmp().unwrap()`. **Warum:** der Check zielte auf den alten Repo-Namen, und ein NaN in den Winrate-Daten brach die Sortierung ab. **Gates:** `cargo fmt --check` und Cross-Clippy für `x86_64-pc-windows-gnu` grün; die neuen Tests laufen erst in der Windows-CI (Bin-Target, D1 = nein).

Offen bis Push: `cargo test` für `updates::valid_release_url_rejects_foreign_hosts_and_metachars` und `recommendations::matchup_envelope_sorts_with_nan_win_rates_without_panicking`, beide im Bin-Target.
