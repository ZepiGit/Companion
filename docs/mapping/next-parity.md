# next-parity.test.mjs

Alle 9 Fälle prüfen `scripts/next-parity.cjs` (Manifest-Auswahl der Dioxus-Suite). Der Helfer lebt in `scripts/` und wird von `playwright.config.js`, `scripts/next-test.mjs` und der Stufe `next` weiter benutzt; ein Ersatztest in `crates/` oder `tests/preview/` existiert nicht (grep nach `selectNextRuns`/`titleRegExp` findet dort nichts). Mit dem Cutover (Ticket 63 entfernt `ui/tests/`) verlöre der Helfer seinen einzigen Test.

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `maps every manifest entry to its file and keeps the entry kinds distinct` | offen: nur `ui/tests/next-parity.test.mjs` prüft `selectNextRuns` (`scripts/next-parity.cjs`); kein Rust-/Dioxus-Test, Helfer bleibt nach dem Cutover in Gebrauch → Ersatztest nötig (Nachtrag). |
| `selects exactly the registered tests from a mixed manifest` | offen: die exakte Auswahl „all" neben Titelliste hat keinen neuen Test; `next-parity.json` mischt weiterhin (22 Einträge „all", 6 Titellisten), aber kein Test prüft die Auswahl. |
| `matches the full anchored grep title of a registered test` | offen: `titleRegExp`/Grep-Titelform (`next:<datei> <datei> <kette> <titel>`) ist nur im alten Node-Test gepinnt. |
| `escapes every regex metacharacter of the registered titles` | offen: Escaping von Klammern/Punkten hat keinen Ersatztest. |
| `does not select a longer title that extends a registered one` | offen: der Präfix-Kollisionsfall hat keinen Ersatztest. |
| `does not select a longer title that a registered one is a suffix of` | offen: der Suffix-Kollisionsfall hat keinen Ersatztest. |
| `selects nothing for an empty title list` | offen: `titleRegExp([])` → `(?!)` ist nur im alten Test gepinnt. |
| `escapes pipes and brackets that titles may carry` | offen: Pipes/Brackets im Titel haben keinen Ersatztest. |
| `leaves plain titles untouched` | offen: `escapeRegExp` hat keinen Ersatztest. |
