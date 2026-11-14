# 74 — Last-empfindliche Specs im next-Gate
Status: ready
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
