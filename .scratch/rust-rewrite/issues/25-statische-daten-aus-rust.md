# 25 — Statische Daten aus Rust: Item-DB, Meta, Bilder
Status: ready
Blocked by: 12, 20
Phase: P2
Type: task

## Ziel
Das Backend lädt Data Dragon und CommunityDragon selbst, hält sie auf Platte vor und liefert Item-DB, Champion-/Runen-/Spell-Meta und Bilder über drei neue Commands.

## Lies zuerst
- `ui/shared.js:170-520` (`fetchJson`, Versionswahl, Laden von Items und Meta, Fallback-Kette über Versionen und Sprachen)
- `src-tauri/src/data_dragon.rs` (bestehender Loader), `porting-map.md` Abschnitt 3
- `src-tauri/tauri.conf.json` (CSP `img-src`: die erlaubten Bild-Hosts)

## Ändere/Erzeuge
- `Cargo.toml` (Mitglied), `crates/companion-backend/Cargo.toml`, `src/{lib,static_data,image_cache}.rs`, `tests/static_data.rs`
- `src-tauri/Cargo.toml` (Pfad-Dependency), `src-tauri/src/main.rs` (drei Commands registrieren), `src-tauri/src/overlay_host.rs` (die drei Commands freigeben)
- `crates/companion-ipc/src/commands.rs` (`CommandName` +3, Test auf 62 anpassen), `tools/preview/mock-bootstrap.js` (drei Handler), `.scratch/rust-rewrite/contract.md`, `README.md` (Command-Tabelle), `scripts/gates.sh` (`NEUTRAL_CRATES+=companion-backend`), `CHANGELOG.md`

## Dependencies
`companion-backend`: `companion-core`, `companion-ipc`, `serde`, `serde_json`, `reqwest` (Version und Features wie `src-tauri`), `tokio` (`fs`, `time`, `sync`), `sha2`, `base64`, `tracing`, `thiserror`, `anyhow` — alle schon im Lockfile.

## Schritte
1. `trait Fetch { async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> }` mit einer reqwest-Implementierung (10 s Timeout, 3 Versuche, `Retry-After` beachtet — wie `fetchJson`). Tests nutzen eine Fake-Implementierung mit Fixtures.
2. `static_data`: Versionswahl und Fallback-Kette wie im JS; `item_db(locale) -> ItemDb` (über `companion_core::items`), `static_meta(locale) -> StaticMeta { version, champions, runes, spells }`. Plattencache im Datenordner unter `cache/static/<version>/<locale>/`; versionierte Dateien werden nie neu geladen.
3. `image_cache`: `get(url) -> Vec<u8>`; erlaubt sind genau die Hosts aus der CSP (`ddragon.leagueoflegends.com`, `raw.communitydragon.org`, `blitz-cdn.blitz.gg`, `blitz-cdn-plain.blitz.gg`) plus `cdn.communitydragon.org`, nur `https`; Cache-Datei `cache/img/<sha256(url)>`.
4. Commands in `src-tauri`: `get_item_db(locale: Option<String>) -> Result<Value, String>`, `get_static_meta(locale: Option<String>) -> Result<Value, String>`, `get_image(url: String) -> Result<String, String>` (Base64).
5. `mock-bootstrap.js`: `get_item_db` und `get_static_meta` antworten aus den vorhandenen Fixture-Dateien, `get_image` mit einem 1×1-PNG.
6. Tests zuerst (Fake-Fetch): Cache-Treffer lädt nicht neu; Fallback auf die vorige Version bei 404; fremder Host und `http://` werden abgewiesen; die Item-DB aus dem Fixture gleicht der Golden-Datei aus Ticket 12.

## Orakel
`crates/companion-backend/tests/static_data.rs`; `tests/preview/runtime-contract.spec.js` bleibt grün. Mutationsprobe: nimm einen Host aus der Allowlist, sieh den Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- `contract.md` und README führen 62 Commands; der Namens-Test aus Ticket 20 ist angepasst und grün.
- Commit `feat(backend): load static data and images in rust with a disk cache`.

## Grenzen
Das JS lädt weiter selbst; es wird erst mit der Dioxus-UI abgelöst.

## Answer
