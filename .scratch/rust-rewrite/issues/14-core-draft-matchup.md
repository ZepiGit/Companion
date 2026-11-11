# 14 — Core: Draft- und Matchup-Helfer
Status: ready
Blocked by: 11
Phase: P1
Type: task

## Ziel
`companion_core::draft` liefert Bot-Duo, Lane-Gegner, Matchup-Filter, Trinket-Rat, Ward-Tipps, Level-Plan, Spielprognose und den Live-Matchup-Zustand wie das JS.

## Lies zuerst
- `ui/shared.js:62-135` (`deriveBotDuo`, `scopeMatchups`, `matchupWinRates`, `laneOpponents`), `:1350-1517` (`normalizeDraftIntel`, `trinketAdvice`, `wardTips`, `generateLevelPlan`, `gamePrediction`)
- `ui/live-matchup.js` (ganz)
- `ui/tests/draft-intel.test.mjs` (36 Fälle), `ui/tests/level-plan.test.mjs` (13), `ui/tests/live-matchup.test.mjs` (11)

## Ändere/Erzeuge
- `crates/companion-core/src/draft.rs` (bei Bedarf `draft/`), `tests/draft.rs`, `tests/golden/draft.json`, `tools/oracle/cases/draft.mjs`, `CHANGELOG.md`

## Schritte
1. Jeder der 60 Testfälle wird mindestens ein Golden-Fall mit denselben Eingaben.
2. Texte bleiben i18n-Keys: Funktionen geben Keys und Parameter zurück, nie fertige Sätze.
3. `LiveMatchup.resolve` (live-matchup.js:29) wird `draft::live_matchup::resolve` mit einem Enum für den Zustand.

## Orakel
`tests/golden/draft.json`. Mutationsprobe wie in Regel 3.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 60 Fälle im Answer.
- Commit `feat(core): port draft and matchup helpers`.

## Grenzen
Keine erfundenen Werte (DECISIONS D-04): nur was das JS berechnet.

## Answer
