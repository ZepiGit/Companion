# live-matchup.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `resolve: kein laufendes Spiel → null` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-01a` (`inGame: false`) und `live-matchup-01b` (`null`) |
| `resolve: eigener Champion nicht auflösbar → null` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-02` |
| `resolve: Solo-Lane → genau ein Lane-Gegner` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-03` (`ownId`, `role`, `hasLane`, `allies`, `opponents`) |
| `resolve: Bot-Duo → ADC + Support als Partner, beide gegnerischen Bot-Champs als Gegner` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-04` (ganzes Ergebnisobjekt) |
| `resolve: Support-Perspektive im Bot-Duo erkennt ADC-Partner korrekt` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-05` |
| `resolve: keine Position (ARAM/Arena) → gesamtes gegnerisches Team als Auswahl` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-06` (`hasLane` false, `role` leer, beide Gegner) |
| `resolve: Solo-Lane ohne gegnerischen Match → leerer opponents-Array (hasLane true)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-07` |
| `resolve: unbekannte gegnerische Champions werden übersprungen` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-08` |
| `key: null → null` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-09` |
| `key: stabiler Schlüssel, unabhängig von der Reihenfolge der Gegner/Verbündeten` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-10a` und `live-matchup-10b` (gleicher Schlüssel bei vertauschter Reihenfolge) |
| `key: wechselt bei neuem eigenen Pick oder anderem hasLane` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `live-matchup-11a` (Basis), `live-matchup-11b` (anderer `ownId`), `live-matchup-11c` (anderes `hasLane`) |
