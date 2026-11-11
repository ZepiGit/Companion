# 59 — Dioxus: Profil, Champion-Pool und Collection
Status: ready
Blocked by: 58
Phase: P5
Type: task

## Ziel
Die Sub-Tabs „Pool" und „Collection" zeigen Champion-Statistiken aus der Historie und die Sammlung aus Skins, Icons, Wards und Emotes mit Lightbox wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/profile-view.js:1660-2200` (Pool), `:2330-2983` (Collection, Lightbox, Seltenheiten)
- Tests: Pool- und Collection-Fälle in `tests/preview/profile-v2-contract.spec.js`

## Ändere/Erzeuge
- `crates/companion-ipc/src/payloads.rs` (Collection)
- `crates/companion-app/src/profile/{pool,collection,lightbox}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Pool: `champion_summary_from_matches` aus `companion_core::profile`; aufklappbare Zeilen.
2. Collection: `get_collection(puuid, catalog)`; Ward- und Emblem-Bilder über `get_collection_asset` (liefert eine data-URI); Seltenheitsfarben über die Tokens `--rarity-*`.
3. Lightbox mit Tastatursteuerung und Fokusfalle.

## Orakel
Pool- und Collection-Fälle im Paritäts-Manifest (inklusive axe). Mutationsprobe an der Seltenheits-Zuordnung.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- `profile-v2-contract.spec.js` ist vollständig im Manifest und grün.
- Commit `feat(app): add champion pool and collection`.

## Grenzen
Bilder nur von den erlaubten Hosts.

## Answer
