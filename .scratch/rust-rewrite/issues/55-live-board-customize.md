# 55 — Dioxus: Live-Tab, Live-Board und Customize-Drawer
Status: ready
Blocked by: 54, 13
Phase: P5
Type: task

## Ziel
Im Spiel zeigt der Live-Tab Runen, Skill-Reihenfolge, Matchups, Next-Buy mit Komponenten, Spells, Power-Spikes und die Mayhem-Karte; der Customize-Drawer ordnet und versteckt Widgets wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`#live-rec`, `#live-empty`, `#customize-drawer`)
- `ui/main.js` (Listener `live` um `:5811` und `:5951`; `grep -n "live-runes\|live-skills\|live-matchups\|next-row\|next-components\|next-then\|live-spells\|live-power\|live-mayhem\|liveLayout\|liveHidden\|customize\|drawer-widgets\|augment-picks" ui/main.js`)
- `crates/companion-core/src/{build,layout}.rs`
- Tests: `ui/tests/customize.test.mjs`, Szenarien `ingame-*` in `tests/preview/preview.spec.js`

## Ändere/Erzeuge
- `crates/companion-ipc/src/payloads.rs` (was vom `live`-Payload noch fehlt)
- `crates/companion-app/src/live/board/{mod,runes,skills,matchups,next_buy,spells,power,mayhem}.rs`, `src/live/customize.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Der `live`-Stream (1 s) aktualisiert nur Signale, deren Wert sich ändert, damit das Board nicht jede Sekunde neu aufbaut.
2. Next-Buy über `companion_core::build` (gleiche Funktionen wie das Overlay-Panel); Goldfortschritt als `transform: scaleX()` wie im CSS vorgesehen.
3. Customize-Drawer: Reihenfolge per Drag und Tastatur, Verstecken, Zurücksetzen; Persistenz in `liveLayout_v1`, `liveHidden_v1` über `companion_core::layout`.
4. Mayhem-Karte: gewählte Augments aus `augment-picks` und Tiers.
5. Leerzustand `#live-empty` mit den zwei Sprungknöpfen.
6. Übergabe aus dem Review von Ticket 49: der Lebenszyklus des `live`-Handlers, den die Overlay-Vorschau mitliest, muss in den gemeinsamen Zustand schreiben (Naht im Answer von Ticket 49): `LolData.setCurrentChamp({ id, name })` aus dem Snapshot vor dem Goldziel (`ui/main.js:5844`), `skips_v1` beim Betreten eines Matches leeren (`:5830–5831`), gekaufte Rezeptbäume anrechnen und `flexTarget_v1`/`targetMode_v1` beim Kauf des manuellen Ziels zurücksetzen (`:5852–5866`). Tests über echte `live`-Events: anderer Live-Champion als der gespeicherte Pick, Skips aus dem Vormatch, Kauf des manuellen Ziels.

## Orakel
`ingame-*`-Fälle im Paritäts-Manifest; Unit-Tests für das Layout. Mutationsprobe an der Persistenz der Reihenfolge.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für `customize.test.mjs`; eingetragene Spec-Fälle grün.
- Commit `feat(app): add the live board and the customize drawer`.

## Grenzen
Keine Werte, die die Live-Client-API nicht liefert (DECISIONS D-04).

## Answer
