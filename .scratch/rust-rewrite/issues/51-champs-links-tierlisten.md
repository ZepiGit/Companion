# 51 — Dioxus: Champs-Tab, linke Spalte (Auswahl, Tier-Listen, Mayhem-Hub)
Status: ready
Blocked by: 47
Phase: P5
Type: task

## Ziel
Die linke Spalte des Champs-Tabs zeigt Champion-Suche, Rang- und Positionswahl, Schnellwahl, die Tier-Listen für Rift, ARAM und Arena und den Mayhem-Augment-Hub wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`.champs-left`, `#champion-overview-panel`, `#ov-tiers-host`, `#ov-mayhem-host`)
- `ui/main.js` (`grep -n "rec-champ\|rec-tier\|pos-tabs\|quick-pick\|qp-grid\|tier-list-container\|tier-queue-row\|tier-role-row\|tier-search\|mayhem-augment-grid\|mayhem-champ\|fetch_tier_list\|get_mayhem_tiers\|fetch_mayhem_augments\|favChamps\|quickPickOpen" ui/main.js`)
- Tests: `tests/preview/champ-detail.spec.js` (linke Spalte, Tier-Top-20), `augment-source.spec.js`, `ui/tests/augment-source.test.mjs` (8)

## Ändere/Erzeuge
- `crates/companion-core/src/champs_model.rs` (pur: Filter, Sortierung, Tier-Gruppierung, Mayhem-Hub-Fenster von 10 Karten), Tests
- `crates/companion-ipc/src/payloads.rs` (Tier-Liste, Mayhem-Tiers, Augments)
- `crates/companion-app/src/champs/{mod,picker,quick_pick,tier_lists,mayhem_hub}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Auswahl: Suche mit Autovervollständigung, Rang (`recTier_v1`), Positions-Tabs AUTO…ARENA, Favoriten (`favChamps_v1`), Schnellwahl (`quickPickOpen_v1`).
2. Tier-Listen: `fetch_tier_list(queue, role, tier, region)`; rollengefiltert für Rift; Suche; Offline-Zustand mit veraltetem Cache und einklappbarer Datenherkunft (`.data-provenance`).
3. Mayhem-Hub: `get_mayhem_tiers`, Event `mayhem-tiers`, `fetch_mayhem_augments`; 10-Karten-Fenster mit Detail-Drawer.
4. Jede Lade-Kette trägt eine Sequenznummer.

## Orakel
Die genannten Spec-Fälle im Paritäts-Manifest; Roundtrip-Tests der Payloads gegen Fixtures; Unit-Tests für Filter und Gruppierung. Mutationsprobe am Rollenfilter.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für die 8 Node-Fälle; eingetragene Spec-Fälle grün.
- Commit `feat(app): add champion picker, tier lists and the mayhem hub`.

## Grenzen
Datenherkunft und Offline-Kennzeichnung bleiben sichtbar wie heute.

## Answer
