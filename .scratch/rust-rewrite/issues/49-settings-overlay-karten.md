# 49 — Dioxus: Einstellungen › Overlay (12 Karten)
Status: ready
Blocked by: 48
Phase: P5
Type: task

## Ziel
Der Sub-Tab „Overlay" zeigt die elf schaltbaren Karten und die Vollbild-Infokarte mit Vorschaugrafiken, Hold-Tasten, Opacity, Move-Mode und Kalibrierung wie `overlay-cards.js`.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/overlay-cards.js` (ganz: `CardDefs`, `illustration()`, Hold-Zeilen, Disclosures), `ui/overlay-cards.css`, `ui/overlay-control.js`
- `ui/main.js` (`grep -n "OverlayCards\|detect_jungle_tracker_calibration\|minimapCalibration" ui/main.js`), `docs/research/overlays/2026-10-19/PREVIEW-DESIGN.md`
- Tests: `overlay-cards.test.mjs` (34), `settings-previews.test.mjs` (10), `tests/preview/settings-previews.spec.js`, `fullscreen-card.spec.js`, `overlay-control.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/overlay_cards.rs` (pur: Karten-Registry, Hold-Zeilen, Legenden; Golden-Fälle), `tools/oracle/cases/overlay_cards.mjs`
- `crates/companion-app/src/settings/overlay/{mod,card,illustration,hold,calibration}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Registry in core: die Karten mit Schalter-Key, Hold-Panel, Disclosure-Text, Vorschau-Typ; Zahlen laut Changelog Build 34/35: 11 CardDefs, 12 Gridkinder, 8 Hold-Zeilen, 11 Disclosures — ein Test hält diese Zahlen fest.
2. Vorschau-SVGs als RSX: je Knoten genau eine `preview-`-Klasse, keine Inline-Farben, `aria-hidden`, `focusable="false"`, Kopf mit Anker-Label und „SAMPLE".
3. Master-Schalter (`set_overlay_control`, Event `overlay-control`, Revisionsregel), Opacity (`overlayOpacity_v1`), Hold-Tasten (`overlayHold_v1`, `set_monitored_keys`), Move-Mode (`set_overlay_move_mode`, `preview_overlay`, Event `move-mode`), Loadscreen-Schalter (vier Commands), Relikt-Tracker, Jungle-Tracker-Config, Augment-Overlay, Kalibrierung (`detect_jungle_tracker_calibration`).
4. Neuer Schalter „Natives Overlay": schreibt `overlayRenderer_v1` (`webview`/`native`).
5. Vollbild-Karte mit den drei Spielkonfig-Knöpfen.

## Orakel
Die drei Specs im Paritäts-Manifest; Golden-Fälle für die Registry; SSR-Tests je Kartentyp. Mutationsprobe an der Zahl der Hold-Zeilen.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 44 Node-Fälle; die drei Specs grün (Screenshot-Baselines für `next` bewusst erzeugt und per zweitem Lauf stabil).
- Commit `feat(app): add the overlay settings cards`.

## Grenzen
Die Vorschauen zeigen nur, was das Overlay kann (Changelog Build 35, „Ehrlichkeit").

## Answer
