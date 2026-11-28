# live-suite-fixture.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `runtime failure collector keeps every unconsumed failure` | `tests/preview/live-suite-fixture.spec.js:22 runtime failure collector keeps every unconsumed failure` — jeder ungelesene Laufzeitfehler bleibt im Sammler. |
| `runtime failure expectations consume exactly one exact field match` | `tests/preview/live-suite-fixture.spec.js:39 runtime failure expectations consume exactly one exact field match` — eine Erwartung verbraucht genau einen Treffer. |
| `runtime failure expectations reject missing and ambiguous matches` | `tests/preview/live-suite-fixture.spec.js:61 runtime failure expectations reject missing and ambiguous matches` — 0 und 2 Treffer werden abgelehnt. |
