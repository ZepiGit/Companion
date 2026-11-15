# 13 — Core: Gold- und Build-Mathematik
Status: resolved
Blocked by: 12
Phase: P1
Type: task

## Ziel
`companion_core::build` berechnet nächste Ziele, Komponentenrabatt und Restgold wie `LolData`.

## Lies zuerst
- `ui/shared.js:760-860` (Builds-Modell, `effectiveBuild`), `:1040-1130` (`remainingBuildTargets`, `cycleBuildTarget`), `:1215-1310` (`componentDiscount`, `creditTree`, `nextTargets`, `netCost`, `componentGoldRows`)
- `ui/tests/shared.test.mjs` — Fälle zu Build, Gold, Komponenten

## Ändere/Erzeuge
- `crates/companion-core/src/build.rs`, `tests/build.rs`, `tests/golden/build.json`, `tools/oracle/cases/build.mjs`, `CHANGELOG.md`

## Schritte
1. Fälle für alle acht Funktionen aus `porting-map.md` Abschnitt 2, Zeile `build`. Inventare: leer, ein Teil, zwei gleiche Teile, fertiges Item, Item mit geteilten Komponenten. Gold: 0, knapp darunter, genau, darüber.
2. Typen: `BuildData` in der JSON-Form von `builds_v2` (siehe `ui/shared.js:768-792`), `NextTargets { step, final }`, `GoldRow`.
3. Portiere Funktion für Funktion: Test rot, dann Implementierung.

## Orakel
`tests/golden/build.json`. Mutationsprobe wie in Regel 3.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle JS-Testtitel → Golden-`id` im Answer, vollständig für die genannten Funktionen.
- Commit `feat(core): port gold and build target maths`.

## Grenzen
Die JSON-Form von `builds_v2` bleibt byte-gleich lesbar und schreibbar.

## Answer
