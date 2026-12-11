# next-parity.test.mjs

Alle 9 Fälle prüfen `scripts/next-parity.cjs` (Manifest-Auswahl der Dioxus-Suite). Der Helfer lebt in `scripts/` und wird von `playwright.config.js`, `scripts/next-test.mjs` und der Stufe `next` weiter benutzt; sein Test ist `tests/preview/next-parity.spec.js` (die neun Fälle unten, in `npm test` enthalten). Einen Rust-Ersatztest in `crates/` gibt es nicht, weil der Helfer als Node-Skript weiterlebt (grep nach `selectNextRuns`/`titleRegExp` findet in `crates/` nichts, in `tests/preview/next-parity.spec.js` die Fälle unten).

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `maps every manifest entry to its file and keeps the entry kinds distinct` | `tests/preview/next-parity.spec.js:25 maps every manifest entry to its file and keeps the entry kinds distinct` — jede Manifest-Zeile findet ihre Datei, die Arten bleiben getrennt. |
| `selects exactly the registered tests from a mixed manifest` | `tests/preview/next-parity.spec.js:39 selects exactly the registered tests from a mixed manifest` — Auswahl „all“ neben Titelliste wählt genau die registrierten Titel. |
| `matches the full anchored grep title of a registered test` | `tests/preview/next-parity.spec.js:89 matches the full anchored grep title of a registered test` — die Grep-Titelform ist verankert und trifft genau den Titel. |
| `escapes every regex metacharacter of the registered titles` | `tests/preview/next-parity.spec.js:112 escapes every regex metacharacter of the registered titles` — Klammern und Punkte sind escaped. |
| `does not select a longer title that extends a registered one` | `tests/preview/next-parity.spec.js:127 does not select a longer title that extends a registered one` — Präfix-Kollision wählt nichts Fremdes. |
| `does not select a longer title that a registered one is a suffix of` | `tests/preview/next-parity.spec.js:136 does not select a longer title that a registered one is a suffix of` — Suffix-Kollision ebenso. |
| `selects nothing for an empty title list` | `tests/preview/next-parity.spec.js:152 selects nothing for an empty title list` — `titleRegExp([])` trifft nie. |
| `escapes pipes and brackets that titles may carry` | `tests/preview/next-parity.spec.js:118 escapes pipes and brackets that titles may carry` — Pipes und Brackets im Titel bleiben Literale. |
| `leaves plain titles untouched` | `tests/preview/next-parity.spec.js:171 leaves plain titles untouched` — `escapeRegExp` lässt harmlose Titel in Ruhe. |
