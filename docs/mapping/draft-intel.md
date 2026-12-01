# draft-intel.test.mjs

Golden `<id>` ist der Fall in `crates/companion-core/tests/golden/draft.json`, den `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` replayt; `crates/companion-core/tests/draft.rs:140::every_ported_js_test_has_a_golden_case` pinnt, dass jeder Fall mindestens einen Golden-Fall hat. Pfade relativ zu `/home/Companion`; 36 Fälle in Dateireihenfolge.

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `draftTraitRows liefert alle 5 Traits in fester Reihenfolge` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-01` (`key`/`count` aller fünf Traits) |
| `draftTraitRows: fehlende Trait-Felder werden zu 0 (echte Info, kein Verstecken)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-02` |
| `draftTraitRows: nicht-numerische Werte fallen auf 0` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-03` (alle fünf `count` 0) |
| `draftTraitRows: kein/ungültiges Team-Objekt → null (Spalte ausblenden)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-04a` (null), `draft-intel-04b` (undefined), `draft-intel-04c` ("nope") |
| `draftTeamKnown/Unknown sind defensiv gegen fehlende Felder` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-05a` bis `draft-intel-05e` |
| `matchupVerdictClass bildet Verdikte auf CSS-Klassen ab` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-06a` bis `draft-intel-06c` |
| `matchupVerdictClass: unbekanntes/fehlendes Verdikt → neutral` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-07a` ("HUH"), `draft-intel-07b` (null) |
| `normalizeDraftIntel: vollständige Antwort bleibt erhalten` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-08` (ganzes normalisiertes Objekt, strenger als die vier JS-Asserts) |
| `normalizeDraftIntel behält Comp-Warnungen und filtert Müll` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-09` (`warnings` = `["comp.noAp","comp.noFrontline"]`) |
| `normalizeDraftIntel: null/kaputt → null` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-10a` (null), `draft-intel-10b` (undefined), `draft-intel-10c` ("nope") |
| `normalizeDraftIntel: keine Matchups UND beide Teams 0 bekannt → null` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-11` |
| `normalizeDraftIntel: nur bekannte Teams (leere Matchups) bleibt erhalten` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-12` (`allyKnown` 3, `matchups` [], `heuristic` false) |
| `normalizeDraftIntel: nur Matchups (Teams 0 bekannt) bleibt erhalten` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-13` |
| `normalizeDraftIntel: ungültige Matchups (fehlende id/verdict) fliegen raus` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-14` (nur `championId` 238 bleibt) |
| `normalizeDraftIntel: fehlende matchups-Liste wird zu leerem Array` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-15` (`matchups` []) |
| `normalizeDraftIntel: fehlende Team-Objekte → null-Felder, aber Matchups tragen die Sektion` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-16` (`ally`/`enemy` null, `allyKnown` 0, ein Matchup) |
| `trinketAdvice: utility → Sweeper (Vision-Kontrolle)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-17` |
| `trinketAdvice: jungle → Sweeper (Tracking)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-18` |
| `trinketAdvice: Lane ohne Burst → gelbes Trinket (Standard)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-19a` (top), `draft-intel-19b` (middle), `draft-intel-19c` (bottom) |
| `trinketAdvice: Lane gegen viel Burst (≥2) → Sweeper-Swap` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-20a` (burst 2), `draft-intel-20b` (burst 3) |
| `trinketAdvice: utility/jungle ignorieren die Burst-Bedingung` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-21a`, `draft-intel-21b` (burst 5) |
| `trinketAdvice: leere/unbekannte Position → null` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-22a` bis `draft-intel-22d` |
| `trinketAdvice: Position case-insensitiv` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-23a` ("UTILITY"), `draft-intel-23b` ("Middle") |
| `trinketAdvice: null/fehlende enemyTraits werden als 0 gewertet` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-24a` bis `draft-intel-24c` |
| `wardTips: je Rolle 3 statische Tipps ohne Engage` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-25a` bis `draft-intel-25e` (drei `draft.ward.*` je Rolle) |
| `wardTips: Engage ≥ 2 fügt genau EINEN defensiven Tipp hinzu (max 4)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-26a` (Engage 2), `draft-intel-26b` (Engage 9, weiter 4 Tipps) |
| `wardTips: keine Duplikate` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-27` (exakte Viererliste, also ohne Duplikat) |
| `wardTips: leere/unbekannte Position → [] (Block aus)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-28a` bis `draft-intel-28c` |
| `wardTips: null/fehlende enemyTraits → nur die statischen Rollen-Tipps` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-29a` bis `draft-intel-29c` |
| `wardTips: Position case-insensitiv` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-30` ("UTILITY") |
| `canonical MID/ADC/SUPPORT preserve advice and ward locations from LCU aliases` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-31-MID-trinket` bis `draft-intel-31-SUPPORT-tips-engage` (15 Fälle, Rolle und Alias je Trinket und Tipps) |
| `gamePrediction: early-stark vs late-stark → endEarly` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-32` (`early` 1, `late` -1, `tipKey` endEarly) |
| `gamePrediction: besser skalierend, früh schwächer → scaleSafe` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-33` |
| `gamePrediction: einseitiger Vorteil → pressLead / playCareful` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-34a` (pressLead), `draft-intel-34b` (playCareful) |
| `gamePrediction: ausgeglichen → even` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-35` |
| `gamePrediction: ein Team ohne bekannte Champs → null (ausblenden)` | `crates/companion-core/tests/draft.rs:123::draft_reproduces_the_js_golden` — Golden `draft-intel-36a` bis `draft-intel-36c` |
