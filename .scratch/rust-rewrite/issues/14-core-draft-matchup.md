# 14 — Core: Draft- und Matchup-Helfer
Status: resolved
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

Umgesetzt in `companion_core::draft` (`src/draft.rs`) und `draft::live_matchup` (`src/draft/live_matchup.rs`); Orakel `tools/oracle/cases/draft.mjs` -> `tests/golden/draft.json` (180 Golden-Fälle), Test `tests/draft.rs`. Reihenfolge eingehalten: Fall-Datei, Golden, Test rot (Modul fehlte), dann Rust, grün.

**CHANGELOG-Zeile:** - **Draft- und Matchup-Helfer in companion-core (Ticket 14):** `companion_core::draft` portiert Bot-Duo, Lane-Gegner, Matchup-Filter und Win-Rates, Trinket-Rat, Ward-Tipps, Level-Plan, Spielprognose und Draft-Intel-Normalisierung aus `ui/shared.js` sowie `LiveMatchup.resolve`/`key` (`draft::live_matchup`, Zustand als Enum `LaneKind`); Texte bleiben i18n-Schlüssel. Warum: die Logik läuft später ohne JS im Rust-Frontend und ist über das Golden-Orakel auf das JS festgenagelt. Gates: `scripts/gates.sh rust` und `scripts/gates.sh js` grün, 180 Golden-Fälle (120 aus den 60 JS-Tests, Schleifen je Eingabe aufgefächert, plus 60 Zusatzfälle).

### Entscheidungen
- **Sandbox:** `shared.js` und `live-matchup.js` laufen ohne `window`/`document` beim Laden; der gemeinsame `loadUi()`-Sandkasten reicht. Nur `LiveMatchup.resolve` braucht eine Funktion als Argument: `FixedDate.__liveMatchupResolve(live, idsByName)` lädt `live-matchup.js` wie der JS-Test in einen privaten `vm`-Kontext und baut denselben `hasOwnProperty`-Resolver aus einer Name->Id-Tabelle (JSON-tauglich).
- **Typisierung:** lose Backend-JSONs kommen als `serde_json::Value` an und laufen durch kleine JS-Koerzionshelfer (`Number(x) || 0`, Truthiness, `String(x)`), damit kaputte Antworten wie im Browser degradieren. Zahlen werden wie `JSON.stringify` ausgegeben (`238`, nicht `238.0`). `matchup_win_rates` liefert die Schlüssel als JS-Zahlstring (wie das JS-Objekt).
- **`undefined` in Fällen:** wo ein JS-Test `undefined` übergab, tut der Fall es auch; das Golden hält `null`. Für alle betroffenen Funktionen sind beide Eingaben gleichwertig (`!x`, `x?.y`, `Number(...) || 0`).
- **Zusätzlich portiert** (stehen in `shared.js:1326-1517`/`:137`, werden von den 60 Tests genutzt): `draftTraitRows`, `draftTeamKnown`/`Unknown`, `matchupVerdictClass`, `draftTraitCompare`, `planActionKey`, `aggregateMatchupAdv`.
- **Rundungsfalle (Ticket 18):** nicht betroffen, keine Funktion dieses Tickets formatiert Zahlen mit fester Nachkommastelle.
- **Gate `win`** gehört nicht zu diesem Ticket und lief nicht.

### Mutationsprobe (alle zurückgestellt, `diff` gegen Sicherung leer)
1. `trinket_advice`: Schwelle `burst >= 2` -> `>= 3`: rot, `case draft-intel-20a diverges`.
2. `generate_level_plan`: Übergangsbedingung `early != 0 && early == late` -> `early != 0 || early == late`: rot, `case level-plan-01 diverges`.
3. `live_matchup::resolve`: Verbündeten-Filter `team == my_team` -> `!=`: rot, `case live-matchup-04 diverges`.
(Eine erste Variante von 2, `early == late` ohne `!= 0`, blieb grün: äquivalenter Mutant, denn bei 0/0 ist das Ergebnis ohnehin 0.)

### Zuordnungstabelle der 60 Fälle (Test -> Golden-Id)
draft-intel.test.mjs (36), Id `draft-intel-NN[x]` mit NN = Position des Tests in der Datei:
01 traitRows Reihenfolge; 02 fehlende Felder; 03 nicht-numerisch; 04a/b/c null/undefined/"nope"; 05a-e known/unknown; 06a-c Verdikt-Klassen; 07a/b unbekanntes Verdikt; 08 vollständige Antwort; 09 Warnungen; 10a-c null/undefined/"nope"; 11 beide Teams 0; 12 nur Teams; 13 nur Matchups; 14 ungültige Matchups; 15 fehlende Liste; 16 fehlende Teams; 17 utility; 18 jungle; 19a-c Lane ohne Burst; 20a/b Lane mit Burst; 21a/b utility/jungle bei Burst; 22a-d leer/unbekannt; 23a/b Groß-/Kleinschreibung; 24a-c fehlende enemyTraits; 25a-e 3 Tipps je Rolle; 26a/b Engage >= 2; 27 keine Duplikate; 28a-c leer/unbekannt; 29a-c fehlende Traits; 30 Groß-/Kleinschreibung; 31 kanonische Rollen (`draft-intel-31-<ROLLE>-trinket|-trinket-alias|-tips|-tips-alias|-tips-engage` für MID/ADC/SUPPORT); 32 endEarly; 33 scaleSafe; 34a/b pressLead/playCareful; 35 even; 36a-c null.
level-plan.test.mjs (13), Id `level-plan-NN[x]`: 01 18 Einträge; 02 Vorteil 1-8/12-18; 03 Übergang uneinig; 04a/b Übergang einig; 05 Übergang neutral; 06 Vorzeichen; 07 Spikes; 08 R nur wo gesetzt; 09 actionKey; 10a/b earlySafe/earlyFarm/lateGroup; 11a-f unbrauchbare Skill-Order; 12 aggregate Vorzeichen; 13a-c aggregate leer/ungültig/Summe 0.
live-matchup.test.mjs (11), Id `live-matchup-NN[x]`: 01a/b kein Spiel; 02 eigener Champion unbekannt; 03 Solo-Lane; 04 Bot-Duo; 05 Support-Perspektive; 06 ohne Position; 07 Solo-Lane ohne Gegner; 08 unbekannte Gegner; 09 key null; 10a/b key stabil; 11a-c key wechselt.
Zusatzfälle (`extra-*`, 60): Lane-Helfer aus `shared.test.mjs` (deriveBotDuo, scopeMatchups, matchupWinRates, laneOpponents, draftTraitCompare) und die losen Typisierungs- und Randpfade (numerische Strings, null-Einträge, ungültige Ids, fehlendes `team`, rohe Rollenschreibweisen).
`tests/draft.rs::every_ported_js_test_has_a_golden_case` prüft, dass jede der 60 Positionen mindestens einen Fall hat.

### Offen bis Push
nichts (reine Logik, kein Windows-Laufzeitverhalten).
