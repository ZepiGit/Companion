# 65 — Dokumentation auf den neuen Stand
Status: ready
Blocked by: 64
Phase: P6
Type: task

## Ziel
README, CLAUDE.md und die Entwickler-Doku beschreiben die Rust-App so, wie sie ist; jede Befehlszeile darin läuft.

## Lies zuerst
- `README.md`, `CLAUDE.md`, `docs/DEVELOPMENT.md`, `docs/LIVE_SUITE.md`, `docs/README.md`, `.design-sync/NOTES.md`, `.design-sync/build.mjs`
- `.scratch/rust-rewrite/{spec,contract,porting-map}.md`, `docs/adr/0001-rust-rewrite-dioxus-egui.md`

## Ändere/Erzeuge
- `README.md`, `CLAUDE.md`, `docs/DEVELOPMENT.md`, `docs/LIVE_SUITE.md`, `docs/DECISIONS.md` (D-26 als abgelöst kennzeichnen, Verweis auf D-71), `.design-sync/` (Pfade der CSS-Dateien), `docs/architecture/` (Text-Übersicht der Crates), `CHANGELOG.md`

## Schritte
1. `CLAUDE.md`: Befehle (`scripts/gates.sh`, `npm run verify`, `dx`-Befehle), Architektur (Crates, Naht, Overlay-Prozess), Modulkarte nach Crates, Konventionen (View-Model-Muster, Golden-Dateien, i18n-Datei, Prefs). Der Abschnitt zur read-only-Grenze bleibt wörtlich erhalten; die Liste der sorgfältig zu prüfenden Dateien nennt die neuen Pfade.
2. `README.md`: Features unverändert, Tabellen der Commands und Events aus `contract.md`, Bauen und Testen, natives Overlay als Standard, Hinweis auf WebView2 als Laufzeit des Hauptfensters.
3. `docs/LIVE_SUITE.md` und `docs/DEVELOPMENT.md`: Preview auf dem Web-Build, native Overlay-Tests, Szenarien.
4. Führe jede dokumentierte Befehlszeile einmal aus und notiere das Ergebnis im Answer. Befehle, die Windows brauchen, kennzeichnest du so.
5. `.design-sync/build.mjs` läuft mit den neuen CSS-Pfaden.

## Orakel
`node .design-sync/build.mjs` endet mit Exit 0; jede Linux-fähige Befehlszeile aus den Dokumenten läuft. `grep -rn "src-tauri\|tauri dev\|ui/main.js" README.md CLAUDE.md docs/DEVELOPMENT.md docs/LIVE_SUITE.md` findet nichts.

## Gates
`scripts/gates.sh all`

## Fertig, wenn
- Tabelle „Befehl → Ergebnis" im Answer.
- Commit `docs: describe the rust app, its crates and its gates`.

## Grenzen
`docs/archive/` und `docs/HISTORY.md` bleiben historisch unverändert.

## Answer
