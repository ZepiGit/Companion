# level-plan.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `generateLevelPlan: 18 Einträge mit level 1..18 und erwarteten Feldern` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-01` (der ganze Plan des JS-Laufs, Feld für Feld) |
| `advantage: 1–8 = earlyAdv, 12–18 = lateAdv` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-02` |
| `advantage-Übergang 9–11: 0, wenn Phasen uneinig` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-03` |
| `advantage-Übergang 9–11: übernimmt Wert, wenn beide Phasen einig` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-04a` (1/1) und `level-plan-04b` (-1/-1) |
| `advantage-Übergang 9–11: 0, wenn eine Phase neutral ist` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-05` |
| `advantage: nicht-±1-Eingaben werden auf ihr Vorzeichen reduziert` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-06` (5/-3) |
| `spike: Ult-Level 6/11/16 + erstes Skill-Max (9) aus der Fixture` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-07` |
| `spike: Ult-Level nur markiert, wenn dort wirklich R liegt` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-08` (R auf 16 durch W ersetzt) |
| `actionKey: phasen-generische Zuordnung nach Vorteil und Spike` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-09` |
| `actionKey: earlySafe/earlyFarm und lateGroup je nach Vorteil` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-10a` (-1/1) und `level-plan-10b` (0/0) |
| `generateLevelPlan: null bei fehlender/unbrauchbarer Skill-Order` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-11a` (null) bis `level-plan-11f` (X statt Taste) |
| `aggregateMatchupAdv: Vorzeichen des Mittelwerts je Phase` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-12` |
| `aggregateMatchupAdv: leer/ungültig → 0/0` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `level-plan-13a` (leer), `level-plan-13b` (null), `level-plan-13c` (Summe 0) |
