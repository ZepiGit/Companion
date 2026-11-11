# 29 — Panel: Skill-Reihenfolge
Status: ready
Blocked by: 28
Phase: P3
Type: task

## Ziel
Das Panel `#skills` zeigt die Max-Reihenfolge und den nächsten Rang wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/overlay.js` (`grep -n "skills\|skillOrder" ui/overlay.js`), `ui/dom.js` (`skillMatrix`), `ui/overlay.html` (`#skills`)
- `ui/tests/overlay-skills.test.mjs`

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/skills.rs` (Model + Golden-Fall), `crates/companion-overlay/src/panels/skills.rs`, `tests/panel_skills.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Model in core: aus `skillOrder_v1`, dem aktuellen Champion und dem Level aus `live` die Reihenfolge und den nächsten Rang. Golden-Fall aus dem JS.
2. Panel nach dem Muster; Schalter-Key `skills_v1`.

## Orakel
Golden-Fall für das Model; kittest für Szenarien mit und ohne Skill-Reihenfolge. Mutationsprobe am „nächster Rang".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für `overlay-skills.test.mjs`.
- Commit `feat(overlay): add the skill order panel`.

## Grenzen
Wie im Muster.

## Answer
