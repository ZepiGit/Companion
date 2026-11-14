# 72 — Runen-Bäume über die Host-Naht, volles Runen-Board in der Match-Detailansicht
Status: ready
Blocked by: 58
Phase: P5
Type: task

## Ziel
Der Meta-Katalog der Dioxus-App kennt die Runen-Bäume aus `runesReforged.json` (Baum → Slots → Runen) wie `LolData.runeTrees`, und die Match-Detailansicht des Profils zeigt das volle Runen-Board wie `ui/profile-view.js:909–944`; die kompakte Ansicht bleibt der Rückfall, wenn die Bäume fehlen. Ticket 52 nutzt dieselben Bäume für das Runen-Board der Champion-Seite (`ui/main.js:2426–2560`).

## Herkunft
Review von Ticket 58, Befund 6 (vom Orchestrator übergeben, weil es die Host-Naht ändert): Die alte UI holt `runesReforged.json` selbst (`ui/shared.js:507`, `:559`, `:596`) und hält die Rohantwort in `LolData.runeTrees`. Das Backend lädt dieselbe Datei (`crates/companion-backend/src/static_data.rs:372–386`), `parse_meta` (`:455–545`) flacht sie aber ab; `StaticMeta` trägt weder Bäume noch Slots. Ticket 58 zeichnet deshalb nur den kompakten Rückfall; das Golden `board-tree-full` und der Test `the_full_rune_board_needs_trees_the_catalog_does_not_carry` halten die Lücke fest.

## Lies zuerst
- `ui/shared.js:430–600` (`loadMeta`, `runeTrees`, `runes`), `ui/profile-view.js:860–970`, `ui/main.js:2426–2560`
- `crates/companion-backend/src/static_data.rs` (`parse_meta`), `src-tauri/src/static_data_cmd.rs`, `crates/companion-ipc` (Meta-Antwort), `crates/companion-core/src/assets_url.rs` (`StaticMeta`), `crates/companion-app/src/data/static_data.rs`
- `crates/companion-core/src/profile_history/runes.rs`, Answer von Ticket 58 (Abweichung 6)

## Ändere/Erzeuge
- Backend: `parse_meta` behält die Bäume additiv (Feld neben den bestehenden, die alte JS-UI liest es nicht und bricht nicht)
- `crates/companion-ipc` (Meta-Antwort mit Bäumen, `null`-treu), Roundtrip-Fixture aus dem Parser
- `companion-core` (`StaticMeta`), App-Katalog
- `crates/companion-core/src/profile_history/runes.rs` (volles Board), `tools/oracle/cases/profile_history.mjs` (Bäume nicht mehr auf `null` zwingen; beide Zweige als Golden)
- `CHANGELOG.md`

## Orakel
Golden aus dem laufenden JS für volles Board und Rückfall (`LolData.runeTrees` gesetzt bzw. `null`); Backend-Test: `parse_meta` liefert die Bäume einer echten `runesReforged.json`-Antwort unverändert; Roundtrip-Test der Meta-Antwort. Mutationsprobe: Bäume weglassen → Golden des vollen Boards rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Commit `feat(app): carry the rune trees and draw the full rune board`.

## Grenzen
Keine neue Quelle: dieselbe Datei, die das Backend schon lädt. Die alte JS-UI bleibt bis zum Cutover funktionsfähig.

## Answer
