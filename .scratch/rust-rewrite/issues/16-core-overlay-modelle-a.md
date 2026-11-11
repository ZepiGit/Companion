# 16 — Core: Overlay-Modelle A (Item-Diff, Wards, Inhibitoren, Relikte, Timer)
Status: ready
Blocked by: 12, 15
Phase: P1
Type: task

## Ziel
Fünf Overlay-Modelle liegen als pure Funktionen in `companion_core::overlay` und stimmen mit dem JS überein.

## Lies zuerst
- `ui/item-diff.js` (`compute` ab :121), `ui/ward-counter.js` (`update` ab :108), `ui/inhibitor-timers.js` (`model` :40, `placement` :89), `ui/aram-heal-timers.js` (`model` :79, `drawables` :146), `ui/minimap-timers.js` (`timerRowsData` :16)
- Tests: `item-diff.test.mjs` (38), `ward-counter.test.mjs` (45), `inhibitor-timers.test.mjs` (21), `aram-heal-timers.test.mjs` (12), `minimap-timers.test.mjs` (12)
- `contract.md` Abschnitt 2 (Payloads `live`, `relic-timers`)

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/{mod,item_diff,wards,inhibitors,relics,timers}.rs`
- `tests/overlay_a.rs`, `tests/golden/overlay_{item_diff,wards,inhibitors,relics,timers}.json`, `tools/oracle/cases/overlay_*.mjs`, `CHANGELOG.md`

## Schritte
1. Je Modul: Eingabetypen als serde-Structs für genau die Felder des `live`-Payloads, die das JS liest; unbekannte Felder werden ignoriert.
2. `WardCounter.update` trägt Zustand über Ticks: bilde ihn als `fn update(state: WardState, tick: &LiveTick) -> WardState` ab; Golden-Fälle sind Folgen von Ticks.
3. Zeit kommt als Parameter (`game_time`, `now_ms`) in die Funktionen.
4. Die pure Seite jedes Testfalls wird Golden-Fall. Testfälle, die nur DOM prüfen, trägst du in die Tabelle mit dem Vermerk „Rendern → Ticket 30/31/32/33" ein.

## Orakel
Die fünf Golden-Dateien. Mutationsprobe je Modul.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 128 Fälle im Answer (Golden-`id` oder Verweis auf das Render-Ticket).
- Commit `feat(core): port item diff, ward, inhibitor, relic and timer models`.

## Grenzen
Keine Werte, die die Live-Client-API nicht liefert (DECISIONS D-04, D-66).

## Answer
