# 18 — Core: Profil-, Trends- und Zustands-Helfer
Status: ready
Blocked by: 10
Phase: P1
Type: task

## Ziel
Formatierer, Profil-Aggregationen, Trends-Kontext und die Revisionslogik des Overlay-Schalters liegen als pure Funktionen in `companion-core`.

## Lies zuerst
- `ui/profile-view.js:330-345` (`fmtCompact`), `:1655-1680` (`statsWinrate`), `:1790-1830` (`championSummaryFromMatches`), `:2210-2240` (`seedRankHistoryFromRanked`), `:2285-2320` (`matchBadges`)
- `ui/main.js:870-900` (`profileRecap`), `ui/trends.js:90-125`, `ui/overlay-control.js` (ganz), `ui/dom.js` (Zeit- und Prozent-Formatierer)
- Tests: `lp-history.test.mjs` (13), `trends.test.mjs` (11), `overlay-control.test.mjs` (9), `profile-data.test.mjs` (13), `customize.test.mjs` (2)

## Ändere/Erzeuge
- `crates/companion-core/src/{profile,trends,format,overlay_control,layout}.rs`
- `tests/profile.rs`, `tests/golden/{profile,trends,format,overlay_control,layout}.json`, `tools/oracle/cases/*.mjs`, `CHANGELOG.md`

## Schritte
1. `overlay_control`: Zustand `{enabled, revision}`; ein Update mit älterer Revision wird verworfen. Fälle aus `overlay-control.test.mjs`.
2. `layout`: die pure Seite des Dashboard-Customize (Reihenfolge aus `liveLayout_v1`, versteckte Widgets aus `liveHidden_v1`; Quelle `ui/main.js` um :3570-3600) mit den Fällen aus `customize.test.mjs`.
3. `format`: alle Zahl-, Zeit- und Prozent-Formatierer, die mehrere Fenster nutzen.
4. `profile-data.test.mjs` prüft DOM: portiere die Datenableitung dahinter und verweise für das Rendern auf Ticket 57–59.

## Orakel
Die fünf Golden-Dateien. Mutationsprobe je Modul.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 48 Fälle im Answer.
- Commit `feat(core): port profile, trends, format and overlay-control helpers`.

## Grenzen
Kein DOM, keine Uhr: `now` ist Parameter.

## Answer
