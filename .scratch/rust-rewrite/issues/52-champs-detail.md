# 52 — Dioxus: Champs-Tab, Detailseite (Build, Runen, Skills, ProBuilds, Matchups)
Status: ready
Blocked by: 51, 72
Phase: P5
Type: task

## Ziel
Die rechte Spalte des Champs-Tabs zeigt die durchgehende Champion-Seite mit Sprungankern, Build-Varianten, Spells, Start- und Kern-Items, Runen-Board, Skill-Reihenfolge, ProBuilds und Matchups; Runen und Spells lassen sich per Klick importieren.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/index.html` (`.champs-right`, `#rec-content`, `#champion-build-panel`), `ui/draft.css`, Runen-Regeln in `ui/style.css` (`grep -n "rune" ui/style.css | head -40`)
- `ui/main.js` (`grep -n "fetch_recommendations\|fetch_synergies\|fetch_probuilds\|import_runes\|import_spells\|btn-auto-import\|rec-variants\|rec-runes\|rec-skills\|rec-starter\|rec-completed\|rec-favored\|rec-counters\|recElem_\|rec-adopt\|recSeq" ui/main.js`), `ui/probuilds.js`, `ui/dom.js` (`skillMatrix`)
- Tests: `tests/preview/champ-detail.spec.js`, `context-repair.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/rec_model.rs` (pur: Varianten, Sichtbarkeit je Modus, Runen-Board-Layout, Skill-Matrix), Tests/Golden
- `crates/companion-ipc/src/payloads.rs` (Recommendations, Synergies, ProBuilds)
- `crates/companion-app/src/champs/detail/{mod,variants,spells,items,runes,skills,probuilds,matchups,actions}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Daten: `fetch_recommendations`, `fetch_synergies`, `fetch_probuilds` mit Sequenzzähler; Wechsel von Champion, Modus oder Region verwirft laufende Antworten (das prüft `context-repair.spec.js`).
2. Sichtbarkeit je Modus und je Element (`recElem_<elem>_v1`); Sprunganker `nav#champion-detail-tabs`.
3. Runen-Board mit Baumfarben aus den Tokens; Auto-Import (`import_runes`, `import_spells`) nur nach Klick, mit Rückmeldung über den Toast.
4. ProBuilds: Liste 6/15 mit aufklappbaren Details.
5. Aktionen: „Speichern" (in Builds), „Live setzen", „Ins Overlay".

## Orakel
Beide Specs im Paritäts-Manifest (inklusive Screenshots und axe für diese Seite); Roundtrip-Tests; Unit-Tests für das Model. Mutationsprobe am Sequenzzähler.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- `champ-detail.spec.js` und `context-repair.spec.js` sind bis auf die Trends- und Draft-Fälle (Tickets 53, 54) grün; die offenen Fälle stehen namentlich im Answer.
- Commit `feat(app): add the champion detail page`.

## Grenzen
`import_runes` und `import_spells` bleiben nutzerausgelöste Opt-ins (DECISIONS D-01).

## Answer
