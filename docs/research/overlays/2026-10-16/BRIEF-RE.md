# Brief für re-analyst (Phase 1)

Lies zuerst `docs/research/overlays/2026-10-16/README.md` (Quellen, Grenzen, Spec-Template) und
`CLAUDE.md`. Vorarbeit vom 10.10. (`docs/research/overlays/blitz.md`, `opgg.md`, `feature-matrix.md`,
`technical-findings.md`, `augment-*-deep-dive.md`) ist Ausgangspunkt, nicht Ergebnis: Blitz ist jetzt
**3.0.9** (frische Extraktion `C:\Users\miche\ReverseEngineering\GameCompanions\2026-10-16\Blitz\`),
Zeilennummern der Vorarbeit beziehen sich auf 3.0.7 und müssen in 3.0.9 neu belegt werden.
Änderungsliste: `…\2026-10-16\Blitz\reports\diff-vs-3.0.7.txt`. OP.GG 3.1.4 ist unverändert
(`…\2026-10-10\OP.GG\`).

## Werkzeuge

- JavaScript: `readable/` (formatiert) für Lesen, `extracted/` für Original-Zeilen. REA
  `xd://mcp__rea_analyze_javascript_application` / `trace_application_feature` auf die ASAR oder den
  extrahierten Ordner, wo statisches Grep nicht reicht.
- Native (`blitz_league.dll`, `blitz-overlay.dll`, `game-shim.exe`, `graphics-utils.dll`,
  `flutter/app.so`, OP.GG `owutility.dll`): zuerst rabin2-Strings/Imports aus `native-reports/<sha256>/`
  (Zuordnung über `reports/native-inventory.json`), dann REA/Ghidra (`xd://mcp__rea_open_binary`,
  `search_strings`, `trace_feature`, `analyze_function`) auf die **Kopie** in `original/`, nie auf die
  Installation. Flutter-AOT (`app.so`): Strings, Dart-Dateinamen, Asset-Manifeste; Snapshot-Offsets
  angeben.
- `flash-scout` nur für reine Suchaufgaben (Datei finden, Stelle zitieren).

## Grenzen

- Nichts ausführen, was zu Blitz/OP.GG gehört (keine Injektoren, keine DLL laden, kein Start der Apps).
  Laufzeitbeobachtung nur, wenn statische Evidenz nicht reicht — dann **stoppen und im Bericht
  begründen**, nicht selbst starten. League nie starten oder fokussieren.
- Installationsordner und Snapshots nicht verändern. Schreiben nur deine Spec-Datei unter
  `docs/research/overlays/2026-10-16/`.
- Wenn Blitz/OP.GG eine verbotene Quelle nutzen (Spielspeicher, verborgene Spielzustände, Hooks zum
  Auslesen): das klar belegen und **erlaubte Alternativen mit Evidenz** listen (Live Client Data API
  `allgamedata`/`eventdata`-Felder, LCU, öffentliche Stats/APIs, Data Dragon/CommunityDragon,
  sichtbare Bildschirm-/Minimap-/HUD-Aufnahme per WGC+OCR/Template-Match wie D-55). Für jede
  Alternative: Genauigkeit, Latenz, Fehlerbilder, Aufwand.
- Riot-Policy: Game-Policy-Abschnitt der Riot-Dev-Doku (`https://developer.riotgames.com/docs/lol`)
  ist für Ult-/Cooldown-/Jungle-Timer relevant; zitiere wörtlich, wenn du dich darauf stützt.

## Ausgabe

Datei `docs/research/overlays/2026-10-16/spec-<slug>.md` exakt nach Spec-Template im README.
Jede Aussage über Fremdcode mit `Pfad:Zeile` (Pfad relativ zum Snapshot-Root, z. B.
`2026-10-16/Blitz/readable/src/gameHandlers/lol/overlaySettings.js:123`) oder Binär-Offset bzw.
REA-Evidence-ID. Beobachtung, `[INFERENCE]` und Unbekannt strikt trennen. Konkrete Zahlen
(Koordinaten, Timings, Respawnzeiten, Schwellen) immer mit Quelle; ohne Quelle als Unbekannt.
Abschlussbericht: Pfad der Spec, 5–10 Zeilen Kernbefund, Empfehlung Blitz/OP.GG, Datenquellen-
Einstufungsvorschläge, offene Fragen.
