# 45 — `recommendations.rs` aufteilen, HTTP-Fabrik, reqwest 0.13, Datei-I/O aus async
Status: ready
Blocked by: 44
Phase: P4
Type: task

## Ziel
Das größte Modul ist in Provider-Dateien geteilt, externe HTTP-Clients entstehen an einer Stelle, reqwest ist auf 0.13, und kein async-Pfad blockiert mehr auf Datei-I/O — bei gleichen Testergebnissen.

## Lies zuerst
- `crates/companion-backend/src/recommendations.rs` (Gliederung: Cache, je Provider, Normalisierung, Commands, Tests)
- `porting-map.md` Abschnitt 9 (HTTP-Clients, blockierendes I/O)
- reqwest-Changelog 0.12 → 0.13 (TLS-Default, Feature-Namen; Quelle im Answer)

## Ändere/Erzeuge
- `crates/companion-backend/src/recommendations/{mod,cache,opgg,blitz,deeplol,probuilds,trends,tier_list,normalize}.rs` (aus der einen Datei), `src/http.rs` (neu)
- `mayhem.rs`, `data_dragon.rs`, `augment_catalog.rs`, `jungle_tracker.rs` (Client-Bau), `Cargo.toml`-Dateien, `Cargo.lock`, `CHANGELOG.md`

## Schritte
1. Notiere vorher die Testzahl: `cargo test -p companion-backend 2>&1 | tail -3`.
2. **Aufteilen** in vier Commits-würdigen Schritten innerhalb des einen Commits: erst `cache`, dann je Provider, dann `normalize`; nach jedem Schritt Tests. Öffentliche Namen bleiben über `pub use` in `mod.rs` erreichbar. Reines Verschieben: keine Logikänderung.
3. **HTTP-Fabrik** `http::external(timeout)`: User-Agent und TLS-Einstellung einmal; die Clients mit eigener Redirect-Regel (`augment_catalog`, `augment_provider`, `jungle_tracker`) bekommen sie als Parameter. `local_http.rs` bleibt unverändert.
4. **reqwest 0.13**: Bump in allen Crates; behebe Kompilierfehler nach dem Changelog. Der lokale Client (`danger_accept_invalid_certs`, nur 127.0.0.1) und der LCU-WebSocket behalten ihr Verhalten; belege das mit den bestehenden Tests und notiere, welche TLS-Implementierung nun aktiv ist.
5. **Datei-I/O**: `mayhem.rs` (`store`) und der Cache-Persist in `recommendations/cache.rs` schreiben über `tokio::fs` oder `spawn_blocking`; die Semantik „fehlgeschlagener Schreibvorgang bleibt vorgemerkt" bleibt, mit Test. `game_config.rs` bleibt unberührt.

## Orakel
Gleiche Testzahl vor und nach; ein neuer Test für den vorgemerkten Schreibfehler. Mutationsprobe an diesem Test.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh supply`

## Fertig, wenn
- Keine Datei unter `recommendations/` hat mehr als 1.500 Zeilen (`wc -l`).
- `grep -rn "Client::builder" crates/companion-backend/src` zeigt nur `http.rs` und `local_http.rs`.
- Commit `refactor(backend): split recommendations, centralise http clients, bump reqwest`.

## Grenzen
Keine Verhaltensänderung an Providern: gleiche URLs, Timeouts, Cache-Formate.

## Answer
