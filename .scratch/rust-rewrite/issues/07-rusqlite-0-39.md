# 07 — rusqlite 0.32 → 0.39
Status: ready
Blocked by: 02, 03
Phase: P0
Type: task

## Ziel
Das gebündelte SQLite ist frei von RUSTSEC-2026-0459; die Ignores für diesen Befund sind entfernt.

## Voraussetzung
`.scratch/rust-rewrite/baseline.md` enthält `backend-tests-lokal: ja`. Steht dort `nein`: setze `Status: deferred`, schreibe „wartet auf Ticket 40 (Storage nativ testbar)" unter `## Answer` und beende die Arbeit ohne Änderung.

## Lies zuerst
- `src-tauri/Cargo.toml` (Zeile `rusqlite`), `deny.toml` (Abschnitt `[advisories]`), `scripts/gates.sh` (`stage_supply`), `.github/workflows/verify.yml` (Schritt „Audit advisories")
- Changelog von rusqlite zwischen 0.32 und 0.39 (Doku lesen, Quelle nennen)
- `grep -rn "rusqlite::" src-tauri/src --include=*.rs -l`

## Ändere/Erzeuge
- `src-tauri/Cargo.toml`, `Cargo.lock`, betroffene `.rs`-Dateien, `deny.toml`, `scripts/gates.sh`, `.github/workflows/verify.yml`, `CHANGELOG.md`

## Schritte
1. Lies den Backend-Testbefehl aus `baseline.md` und führe ihn einmal aus; notiere die Zahlen (Vorher-Stand).
2. `rusqlite = { version = "0.39", features = ["bundled"] }`, dann `cargo update -p rusqlite`.
3. Behebe Kompilierfehler nach dem Changelog. Die Migrationen in `storage.rs` (`MIGRATIONS`) bleiben Zeichen für Zeichen gleich.
4. Entferne `RUSTSEC-2026-0459` aus `deny.toml` (Liste und Kommentar), aus `stage_supply` in `scripts/gates.sh` und aus dem Audit-Schritt in `verify.yml`.
5. Backend-Tests erneut; die Zahlen müssen dem Vorher-Stand entsprechen.

## Orakel
Der Backend-Testlauf (Storage-, Migrations- und Match-Historie-Tests) vor und nach dem Bump mit gleichen Zahlen; `cargo audit` ohne `--ignore` meldet 0 Vulnerabilities.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply`

## Fertig, wenn
- `cargo audit` (ohne Ignore) endet mit Exit 0.
- `grep -rn "RUSTSEC-2026-0459" deny.toml scripts/gates.sh .github/workflows/verify.yml` findet nichts.
- Commit `chore: bump rusqlite to 0.39 and drop the sqlite advisory ignore`.

## Grenzen
Keine Schemaänderung, keine neue Migration.

## Answer
