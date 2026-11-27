# live-suite-fixture.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `runtime failure collector keeps every unconsumed failure` | offen: kein Rust-/Playwright-Test ersetzt diesen Fall; `RuntimeFailureCollector` (`tests/preview/live-suite.fixture.js:17`) ist Playwright-Testinfrastruktur, die unverändert weiterläuft und nicht nach Rust portiert wird |
| `runtime failure expectations consume exactly one exact field match` | offen: dito — die Erwartungs-/Verbrauchslogik des Fixtures (`expect`/`unexpected`) hat kein Gegenstück unter `crates/` oder `tests/preview/` und bleibt JS-Testcode |
| `runtime failure expectations reject missing and ambiguous matches` | offen: dito — die Fehlerfälle „got 0"/„got 2" werden nur im Node-Test des Fixtures geprüft |
