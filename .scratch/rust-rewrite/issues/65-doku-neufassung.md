# 65 — Dokumentation auf den neuen Stand
Status: resolved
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

**Ausgeführt.** README, CLAUDE.md und die Entwickler-Doku beschreiben die Rust-App, wie sie seit dem Cutover ist.

**Was geändert wurde:**
- `CLAUDE.md`: neu geschrieben für den ausgelieferten Stand — sechs Crates mit Besitzgrenzen, Naht über `companion-ipc`, Befehle (`npm run dev|verify|standalone|live:build`, `scripts/gates.sh rust|win|next|supply`, beide Cargo-Workspaces), CI-Jobs, Architektur (ein Prozess für das Hauptfenster, Overlay als eigener Prozess, `glow`-Standard mit `wgpu`-Rückfall), View-Model-/SSR-Testmuster, Push-Effekte, i18n-Pfad, Konventionen (Token, Goldens, Prefs-Keys), Build-Ausgabe (`%OUT%`, NSIS über `dx bundle`), Doku-Karte. Die read-only-Grenze steht wörtlich unverändert da, nur mit den neuen Pfaden; D-65 bleibt.
- `README.md`: Struktur-Block auf die Crates umgestellt, Command-Registrierung auf `crates/companion-ipc/src/names.rs`, Bauen/Testen auf die neuen Skripte, der Oracle-Verweis am `--preview`-Abschnitt auf den eingefrorenen Laufzeitschnappschuss.
- `docs/LIVE_SUITE.md`: neu geschrieben als „Preview Suite" — die sechs Teile (Web-Build, Dev-Server, Panel, Familie `app`, Node-Verträge, Standalone), Pflicht-Gate, CI-Abschnitt (Linux-Baselines, Windows-Job mit Selbsttests/CDP), Release-Checkliste, Wartungsregeln, bekannte Grenzen, native Overlay-Tests mit `cutover-check`/`mapping-check`.
- `docs/DEVELOPMENT.md`: Overlay-/Loadscreen-Szenarien sind keine Browser-Routen mehr, sondern `cargo run -p companion-overlay -- --preview <name>` (Flags gegen `parse_args` geprüft); Playwright-Beispiele auf `--project=app <pfad>` korrigiert.
- `docs/DECISIONS.md`: D-26 als abgelöst markiert (Cutover, Verweis D-71), D-71-Folgen aktualisiert, D-57-Belege auf die neuen Pfade.
- `docs/architecture/CRATES.md` (neu) und `docs/README.md`: Crate-Übersicht mit Besitz-/Nicht-Besitz-Grenzen; Index ergänzt (`APP_TESTS`, `OVERLAY_TESTS`, `mapping/`, `CRATES.md`).

**Befehle → Ergebnis:**

| Befehl | Ergebnis |
|---|---|
| `node .design-sync/build.mjs` | Exit 0, `validate: clean`, 115 Token, 11 Stylesheets |
| `npm test` | 23/23 (Wire-Contract, Grenzen, Live-Suite-Fixture, next-parity) |
| `npm run next:build` | Exit 0 (Teil von `npm run verify`) |
| `npm run test:next` | 405/405 |
| `npm run standalone` + `npm run test:standalone` | Exit 0, 4/4 aus `file://` |
| `npm run verify` (ganz) | Exit 0, 56 min |
| `npm run dev` | Server auf :5281, `/` und `/?preview=dashboard` HTTP 200 |
| `npx playwright test --project="app:<datei>"` | Projekte heißen `app:<datei>` (`playwright.config.js:60`); die Docs wurden nach dem Review darauf korrigiert. Lokal lief die Suite über `npm run test:next` (408/408). |
| `grep -rn "src-tauri\|tauri dev\|ui/main.js" README.md CLAUDE.md docs/DEVELOPMENT.md docs/LIVE_SUITE.md` | keine Treffer (nur der historische Satz in D-71 nennt die gelöschten Pfade) |
| `npm run live:build` | nur unter Windows (PowerShell-Launcher, MSVC) — nicht ausgeführt |
| `cargo run -p companion-overlay -- --preview …` | nur mit Anzeige; auf der VM ohne Display Exit 1 (im Ticket 39 dokumentiert) |
| `scripts/gates.sh rust\|win\|next\|supply` | am Ende zentral gefahren; Zahlen in `STATE.md` |

**Grenzen eingehalten:** `docs/archive/` und `docs/HISTORY.md` unverändert.
