# 58 — Dioxus: Profil, Match-Historie und Match-Details
Status: ready
Blocked by: 57
Phase: P5
Type: task

## Ziel
Die Übersicht zeigt die 100-Spiele-Historie mit Queue-Filter und aufklappbaren Details (CS, Schaden, Items, Skill-Zeitleiste, Gold-Kurve, Backfill) wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/profile-view.js:420-1660` (Historie, Detail, Zeitleiste, Gold-Kurve)
- `ui/main.js:840-870` (`get_match_timeline`, `get_match_v5_timeline`), `:1260-1360` (`sync_match_history`, `riot_backfill`, `get_match_history`)
- Tests: Historien- und Detail-Fälle in `tests/preview/profile-v2-contract.spec.js`, `profile-repair.spec.js`, `ui/tests/profile-data.test.mjs`

## Ändere/Erzeuge
- `crates/companion-core/src/profile.rs` (erweitern: Zeilen-Model, Badges, Gold-Kurven-Punkte — pur), Golden-Fälle
- `crates/companion-ipc/src/payloads.rs` (Match-Liste, Details, Timelines)
- `crates/companion-app/src/profile/history/{mod,row,detail,timeline,gold_curve,backfill}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Liste: `get_match_history(limit, offset, queue_id)` in Seiten bis 100 Spiele, Queue-Filter, Scrollen per Rad und Tastatur wie in `profile-repair.spec.js`.
2. Sync: `sync_match_history` beim Öffnen und auf das Event `match-history`; Sequenzzähler `historySeq`.
3. Details: `get_match_details`, `get_match_detail`, `get_match_timeline`; Gold-Kurve als SVG aus `get_match_v5_timeline`; Backfill über `riot_backfill`, sichtbar nur mit gesetztem `riotApiKey_v1`.
4. Lange Zeilen bleiben in ihrer Karte (das prüft der Stresstest in `profile-repair.spec.js:46`; steht er in `baseline.md` als rot, notiere sein Verhalten in `next`).

## Orakel
Historien-Fälle der Specs im Paritäts-Manifest; Golden-Fälle für Zeilen-Model und Kurvenpunkte. Mutationsprobe am Queue-Filter.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Eingetragene Spec-Fälle grün; Zuordnung im Answer.
- Commit `feat(app): add match history and match details`.

## Grenzen
Der Riot-API-Key verlässt das Gerät nur Richtung Riot-API.

## Answer
