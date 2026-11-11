# 28 — Panel: Gold bis Ziel-Item (Next Buy)
Status: ready
Blocked by: 27, 25, 13
Phase: P3
Type: task

## Ziel
Das Panel `#panel` zeigt Ziel-Item, Komponenten mit Restgold und Fortschritt wie das Webview-Overlay; die Build-Hotkeys wechseln das Ziel.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/overlay.js` (`render` und Hilfsfunktionen für `#panel`; `grep -n "panel\b\|next-\|itemProgress\|targetMode\|buildHotkeys" ui/overlay.js`), `ui/overlay.html` (Markup und Styles von `#panel`)
- `crates/companion-core/src/build.rs`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/next_buy.rs`, `src/icons.rs` (Bild-Cache über `get_image` → egui-Textur), `tests/panel_next_buy.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Model: `companion_core::build::next_targets` und `component_gold_rows` aus dem `live`-Payload, `builds_v2`, `skips_v1`, `flexTarget_v1`, `targetMode_v1`, `overlayItemMode_v1`, `itemProgress_v1`.
2. `icons`: lädt Item-Icons über den Backend-Command `get_image`, dekodiert PNG mit der `png`-Crate (schon im Lockfile) und hält Texturen im Speicher; bis das Bild da ist, zeichnet das Panel einen Platzhalter gleicher Größe.
3. Hotkeys: `buildHotkeys_v1` (`previous`, `next`) wechseln das Ziel über `companion_core::build::cycle_build_target`; der neue Wert wird wie im JS gespeichert.
4. Der Fortschrittsbalken füllt sich anteilig (`itemProgress_v1` an).

## Orakel
Nach dem Panel-Muster: Szenarien mit Build im Spiel, ohne Build, mit vollem Gold, mit fertigem Item. Mutationsprobe am Restgold-Text.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnungstabelle für die `#panel`-Fälle aus den Overlay-Tests und `preview.spec.js`.
- Commit `feat(overlay): add the next-buy panel`.

## Grenzen
Keine Goldwerte außer denen aus `live` und der Item-DB.

## Answer
