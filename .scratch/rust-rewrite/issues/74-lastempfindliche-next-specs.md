# 74 — Last-empfindliche Specs im next-Gate
Status: resolved
Blocked by: —
Phase: P5
Type: bug

## Ziel
Das next-Gate ist auf dieser VM reproduzierbar grün, auch wenn parallel gebaut wird; kein Fall liegt knapp an seinem Zeitlimit.

## Herkunft
Mehrfach beobachtet (Tickets 49, 57, 58, 59, 72): `tests/preview/settings-previews.spec.js:315` („captions and card texts follow every existing language, closed and opened", rund 700 Aktionen) braucht im next-Projekt 27–29 s bei 30 s Limit und war auch ohne Last einmal rot; `tests/preview/next/history.spec.js:461` („wheel and keyboard scrolling at 1080x720") und `profile.spec.js:418` (axe) liefen unter Last ins Timeout und einzeln grün.

## Schritte
1. Je Fall messen, wo die Zeit hingeht (Trace), und klären, ob die Dioxus-Seite langsamer ist als die alte (dann ist es ein Performance-Befund für die App) oder nur der Test viele Aktionen hat.
2. Ist die App langsamer: Ursache beheben. Ist es der Testumfang: Zeitlimit im next-Projekt gezielt für diese Fälle anheben (`test.slow()` oder Projekt-Timeout), ohne Assertions zu ändern oder Fälle aus dem Manifest zu nehmen.
3. Stabilität belegen: jeden Fall 10× hintereinander und einmal parallel zu einem Rust-Build grün.

## Gates
`scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Commit `test(preview): keep the slow parity cases inside their limits`.

## Grenzen
Das Manifest wird nicht gekürzt, Assertions bleiben unverändert.

## Answer

#### Messung: wohin geht die Zeit, ist die Dioxus-Seite langsamer?
Trace je Fall (next-Projekt, ein Lauf mit `--trace=on`), danach dieselbe Spec gegen die alte UI (Projekt `chromium`) im Wechsel mit dem next-Projekt, Zeitlimit angehoben, damit die Dauer messbar bleibt:

| Fall | Aktionen im Trace | alte UI | Dioxus (next) | Urteil |
|---|---|---|---|---|
| `settings-previews.spec.js:315` (dieselbe Spec in beiden Projekten) | 916 Aufrufe, davon 112 `click` (10,5 s, je rund 94 ms wegen Stabilitätsprüfung), 120 `toContainText`, 120 `evalOnSelectorAll`, 120 `evaluate` | 34,9 / 55,9 / 35,6 s | 36,5 / 32,4 / 34,3 s | gleich schnell; die alte UI reißt das 30-s-Limit unter Last genauso (33,4 und 32,4 s bei Last 17 bis 18 gegen 34,0 und 31,5 s im next-Projekt) |
| `next/history.spec.js:461` (beide Viewports teilen die Zeile) | 84 Aufrufe, 15 s unter Last | `profile-repair.spec.js:173`, 1080x720: 7,7 / 6,5 / 6,0 s | 7,8 / 6,4 / 6,1 s | gleich schnell |
| `next/profile.spec.js:418` (axe, drei Scans) | 104 Aufrufe, davon 30 `evaluateExpression` mit 8,1 s (axe selbst) | `profile-v2-contract.spec.js:273`: 10,9 / 8,8 / 8,0 s | 11,2 / 10,3 / 9,9 s | gleich schnell, axe-Laufzeit dominiert |

Kein Fall ist ein App-Performance-Befund: keine Neuaufbauten pro Aktion, keine eval-Rundläufe, die in der alten UI fehlten. Die Zeit gehört dem Test (rund 900 Browser-Rundläufe, drei axe-Scans, echte Wheel-Eingaben bei 100 Zeilen). Leerlauf: 5 bis 9 s (history), 8 bis 11 s (axe), 26 bis 29 s (settings). Neben einem Rust-Build: 10 bis 14 s, 16 bis 21 s und bis 50 s.

#### Änderung
Nur diese Fälle bekommen mehr Zeit, und nur im next-Projekt (`test.slow()`, also das dreifache Limit von 90 s); keine Assertion geändert, nichts aus dem Manifest genommen:
- `tests/preview/settings-previews.spec.js`: `test.slow(testInfo.project.name.startsWith("next:"), ...)`; die Spec läuft auch gegen die alte UI, die ihr 30-s-Limit behält.
- `tests/preview/next/history.spec.js` und `tests/preview/next/profile.spec.js`: `test.slow(true, ...)`; die Dateien laufen nur im next-Projekt.

#### Stabilität
- Jeder Fall 10 Mal hintereinander im next-Projekt ohne Änderung der Assertions: settings 10/10 grün (26,4 bis 33,6 s, vier Läufe über 30 s, also nur mit dem neuen Limit grün), history 10/10 grün in beiden Viewports (5,1 bis 9,1 s), axe 10/10 grün (8,3 bis 17,4 s).
- Je ein Lauf parallel zu einem Rust-Build (`cargo test --no-run` über core, backend, overlay, Last 9 bis 12): settings grün in 50,0 s (ohne neues Limit rot), history grün in 12,0 und 10,8 s, axe grün in 21,0 s.
- Hinweis zur alten UI: dieselbe settings-Spec liegt auch dort bei 31 bis 36 s gegen 30 s; sie ist nicht Teil des next-Gates und blieb unberührt.

CHANGELOG-Zeile: (keine; reine Test-Konfiguration, kein Anwendernutzen)
