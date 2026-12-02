# Spec: Companion-Produktcode komplett in Rust

Status: accepted (Michel, 2026-11-11)
Feature-Slug: `rust-rewrite`

## Ziel

Am Ende ist der Produktcode 100 % Rust:

- Hauptfenster in **Dioxus 0.7** (`lol-companion.exe`).
- In-Game-Overlay und Loadscreen in **egui 0.37** als eigener Prozess (`companion-overlay.exe`).
- Backend ohne Tauri (`companion-backend`).

Volle Parität: jedes Feature aus `README.md` bleibt erhalten. Die Tauri-App bleibt bis Phase 6
auslieferbar (Strangler). Zwei Dinge bleiben Nicht-Rust:

- `native-overlay/` (C++) ist eingefroren (D-70). Kein Ticket ändert dort eine Datei.
- `tools/preview`, `tools/standalone`, `tests/preview` (Mock-Client, Playwright Live Suite) bleiben
  Node-Testwerkzeug. Sie sind das Orakel für die Dioxus-UI.

## Referenzen

Lade eine Referenz, sobald dein Ticket sie unter „Lies zuerst" nennt.

- `contract.md` — die Naht: 63 Commands, 18 Events, 55 Storage-Keys mit Datei:Zeile.
- `porting-map.md` — JS-Module, pure Funktionen, Test-Zuordnung, DOM-Baum, Overlay-Mechanik, Backend-Fakten.
- `baseline.md` — welche Gates auf dieser VM vor dem Umbau grün oder rot waren (entsteht in Ticket 02).
- `STATE.md` — Fortschritt, Entscheidungspunkte, Liste „Wartet auf Windows-CI".
- `CLAUDE.md` an der Repo-Wurzel gilt weiter. Bei Widerspruch gewinnt diese Spec für Dateien unter `crates/`.

## Architektur

```text
Companion/
├── Cargo.toml              Workspace-Wurzel (ab Ticket 03): Cargo.lock, [patch], [profile], rust-toolchain.toml, deny.toml
├── crates/
│   ├── companion-core/       reine Logik + View-Models. Kein I/O, keine Uhr, kein Netz. Baut und testet nativ auf Linux.
│   ├── companion-ipc/        AppEvent (18 Varianten), Command-Typen, JSON-Lines-Framing, trait Backend
│   ├── companion-win/        Win32-Schicht (aus src-tauri/src/win_overlay.rs), nur Windows (ab Phase 4)
│   ├── companion-backend/    LCU, Live-Client, Provider, SQLite, Tracker — ohne tauri (ab Phase 4)
│   ├── companion-overlay/    egui: lib (Panels, auf Linux testbar) + bin companion-overlay.exe
│   └── companion-app/        Dioxus: lib (Komponenten für web + desktop) + bin lol-companion.exe
├── src-tauri/              die ausgelieferte App bis zum Cutover
├── ui/ tools/ tests/       ui/*.js und ui/*.html entfallen am Cutover; CSS, Mock und Specs bleiben
└── native-overlay/         unangetastet
```

**Die Naht** ist der bestehende IPC-Vertrag. Command-Namen, Event-Namen und JSON-Formen aus
`contract.md` bleiben byte-gleich. Darüber liegt in `companion-ipc` ein `trait Backend` mit
`invoke(cmd, args) -> Result<Value, String>` und einem Event-Strom. Drei Implementierungen:

| Impl | Läuft in | Zweck |
|---|---|---|
| `PipeBackend` | Overlay-Prozess | Named Pipe zum Hauptprozess: Events und Requests |
| `WebMockBackend` | Dioxus-Web-Build | ruft `window.__TAURI__` aus `tools/preview/mock-bootstrap.js`; die Live Suite läuft damit gegen die neue UI |
| `InProcBackend` | Dioxus-Desktop | direkter Aufruf in `companion-backend` |

**Overlay-Prozess.** Der Hauptprozess bleibt Entscheider: Foreground-Hook, Fullscreen-Erkennung,
Hold-Keys, Tracker. Er startet `companion-overlay.exe`, schickt Events und Fenster-Kommandos
(sichtbar, Monitor-Rect, Loadscreen-Rect, interaktiv). Das Kind wendet sie auf seine eigenen
Fenster an und meldet seine HWNDs zurück. Der Overlay-Prozess greift auf nichts im Spiel zu.

Bis Phase 4 bleiben die Tauri-Fenster `overlay` und `loadscreen` als unsichtbare **Anker** bestehen:
die vorhandene Fensterlogik (`overlay_window.rs`, `win_overlay.rs`, `loadscreen_manager.rs`) steuert
sie unverändert weiter, und der Overlay-Host spiegelt ihre Sichtbarkeit und Geometrie an das Kind.
So ändert Phase 2 und 3 keine Vanguard-Datei.

**Muster für jede Oberfläche:** `model(state) -> Model` ist pur und liegt in `companion-core`;
`paint(ui, &model)` (egui) bzw. die RSX-Komponente (Dioxus) bleibt dünn. Getestet wird das Model.

## Rollen

- **Orchestrator** (die Hauptsitzung): wählt das nächste Ticket, dispatcht genau einen Worker,
  prüft dessen Bericht mit `scripts/gates.sh` und `git show --stat`, pflegt `STATE.md`.
- **Worker** (`worker-glm`, GLM-5.3-Flash, effort max): setzt genau ein Ticket um. Startet keine Subagenten.

## Parallelbetrieb

Mehrere Worker laufen gleichzeitig, jeder in einem eigenen Git-Worktree auf einem eigenen Branch
`rewrite/tNN`. Nennt dein Auftrag einen Worktree, gilt zusätzlich:

- Arbeite ausschließlich im Worktree-Pfad aus deinem Auftrag; dort committest du.
- `CHANGELOG.md` bleibt unberührt. Dein Eintrag steht unter `## Answer` als Block `CHANGELOG-Zeile:`;
  der Orchestrator trägt ihn beim Mergen ein. Das ersetzt Regel 9.
- Geteilte Dateien (`Cargo.toml` der Wurzel, `Cargo.lock`, `scripts/gates.sh`, `package.json`,
  `playwright.config.js`) änderst du so knapp wie möglich: eine Zeile hinzufügen statt Blöcke umstellen.
- Vite und Playwright nutzen den Port aus deinem Auftrag (`VITE_PORT`, `PLAYWRIGHT_BASE_URL`).
- Der Orchestrator mergt die Ticket-Branches in den Phasen-Branch und fährt danach die Gates.

## Regeln für den Worker

1. Arbeite genau das Ticket ab, dessen Pfad dir der Orchestrator nennt. Setze zuerst `Status: claimed`.
2. **Orakel zuerst.** Schreibe den Test (Golden-Datei, portierter JS-Testfall, Spec-Eintrag) und sieh ihn rot. Dann implementiere.
3. **Mutationsprobe** nach Grün: brich eine Konstante oder Bedingung im neuen Code, sieh den Test rot, stelle den Code wieder her. Notiere die Probe unter `## Answer`.
4. Ändere die Dateien aus „Ändere/Erzeuge". Brauchst du eine weitere Datei, begründe sie unter `## Answer`.
5. Füge die Dependencies hinzu, die das Ticket nennt, in der dort genannten Version. Jede weitere braucht eine Zeile Begründung unter `## Answer`.
6. **Vanguard-Dateien** (`lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `win_overlay.rs`, `game_config.rs`) werden verschoben, nicht umgeschrieben: `git diff -M --stat` zeigt Rename plus geänderte Importpfade. Einzige inhaltliche Ausnahme, nur in den Tickets 42 und 43: der mechanische Ersatz von `AppHandle`/`app.emit`/Tauri-Fensteraufrufen durch die Backend-Entsprechung. Jede so geänderte Zeile steht im Answer; URLs, Endpunkte, HTTP-Methoden, Tastenlisten und Win32-Aufrufe bleiben Zeichen für Zeichen gleich.
7. **Vertrag byte-gleich:** Storage-Keys, SQLite-Migrationen, Event- und Command-Namen und ihre JSON-Formen behalten ihre Schreibweise.
8. Gates aus dem Ticket laufen lokal grün. Dann ein Commit auf dem aktuellen Branch, Präfix wie im Log (`feat:`, `fix:`, `refactor:`, `test:`, `docs:`, `chore:`, `ci:`). Es wird lokal committet; Push und Branchwechsel gehören dem Orchestrator.
9. Ergänze `CHANGELOG.md`: ein Bullet im obersten Block `## [Unveröffentlicht — Rust-Rewrite Phase N: …]` mit Was, Warum, Gates. Deutsch, bestehendes Format.
10. Bei API-Fragen zu Dioxus, egui oder anderen Crates: lies zuerst die Doku (context7 oder Websuche) und nenne die Quelle unter `## Answer`.
11. **Stopp-Regel:** scheitert dasselbe Gate nach drei Reparaturversuchen, setze `Status: blocked`, beschreibe Befund und Versuche unter `## Answer` und beende die Arbeit.
12. Code-Kommentare englisch; sie erklären das Warum.
13. Dein Schlussbericht hat fünf Zeilenblöcke: `STATUS`, `FILES CHANGED`, `COMMANDS` (mit Ergebnis), `DEVIATIONS`, `OPEN`.

## Befehle

Jede Shell braucht `export PATH="$HOME/.cargo/bin:$PATH"`. Alle Gates laufen über `scripts/gates.sh`
(entsteht in Ticket 01):

| Stufe | Inhalt |
|---|---|
| `rust` | `cargo fmt --check`; clippy `-D warnings` und Tests der plattformneutralen Crates, nativ |
| `win` | clippy `-D warnings` für `--target x86_64-pc-windows-gnu`, ganzer Workspace |
| `js` | `npm test` |
| `live` | `npm run test:hmr` und `npm run test:ui` (alte UI) |
| `next` | Live Suite gegen den Dioxus-Web-Build (ab Ticket 09) |
| `supply` | `cargo deny check`, `cargo audit` |

„Live Suite grün" heißt in jedem Ticket: keine Fehlschläge, die nicht schon in `baseline.md` stehen.

## Windows-Bestätigung

Es wird nicht gepusht. Windows-Laufzeitverhalten (Fenster-Styles, Pipe-ACL, Tray, WebView2)
steckt in Selbsttests, die in der Windows-CI laufen, sobald Michel einen Phasen-Branch pusht.
Trage jeden solchen Punkt unter `## Answer` als „Offen bis Push: …" ein; der Orchestrator sammelt
sie in `STATE.md`.

## Ticket-Schablone

```markdown
# NN — Titel
Status: ready | claimed | resolved | blocked | deferred
Blocked by: NN, NN
Phase: PN
Type: task | spike

## Ziel            ein Satz, beobachtbar
## Lies zuerst     Dateien mit Zeilenbereichen
## Ändere/Erzeuge  exakte Pfade
## Orakel          welcher Test beweist es
## Schritte        nummeriert
## Gates           gates.sh-Stufen und Einzelbefehle
## Fertig, wenn    prüfbar und vollständig
## Grenzen         was unberührt bleibt
## Answer          füllt der Worker aus
```

## Muster: Overlay-Panel (Tickets 28–38)

1. Lies die JS-Renderfunktion und das CSS des Panels.
2. `crates/companion-overlay/src/panels/<name>.rs` bekommt `pub fn paint(ui: &mut egui::Ui, model: &Model, ctx: &PanelCtx)`. Das Model kommt aus `companion_core::overlay`; fehlt ein Feld, ergänze es dort mit einem Golden-Fall. `PanelCtx` trägt Theme, Sprache und Skalierung.
3. Sichtbarkeit (Schalter-Key, Hold-Gating, Frische) entscheidet die Shell über `PanelGate`; das Panel zeichnet.
4. Tests in `tests/panel_<name>.rs` mit `egui_kittest`, je passendem Szenario aus `crates/companion-core/tests/fixtures/scenarios/`: Textinhalte über AccessKit-Abfragen und ein Snapshot `<panel>_<szenario>`. Dazu Leerzustand und veraltete Daten.
5. Maße und Farben kommen aus dem CSS des Panels (Pixel bei Skalierung 1.0, Farben über das Theme), Texte über i18n-Keys.
6. Jeder alte Testfall für das Panel (Node und Playwright) steht in der Zuordnungstabelle im Answer mit seinem neuen Test.

## Muster: Dioxus-Bereich (Tickets 48–61)

1. Lies den DOM-Teilbaum in `ui/index.html` (ids stehen im Ticket) und die JS-Funktionen, die ihn füllen (`grep -n "<id>" ui/*.js`).
2. Komponenten liegen unter `crates/companion-app/src/<bereich>/`. RSX reproduziert Elementtypen, ids, Klassen, `role`, `aria-*`, `data-*` und die `data-i18n`-Texte. Das CSS bleibt in `ui/*.css`.
3. Logik liegt als View-Model in `companion-core` (pur, mit Golden- oder Unit-Test); die Komponente bleibt dünn. Jede asynchrone Kette trägt eine Sequenznummer, nur die jüngste Antwort rendert.
4. Daten kommen über den `Backend`-Trait. Neue getypte Payloads stehen in `companion-ipc::payloads` mit einem Roundtrip-Test gegen ein Fixture.
5. Laden, Leer und Fehler zeigt die `StateCard`-Komponente.
6. Orakel: die im Ticket genannten Specs stehen in `tests/preview/next-parity.json` und sind mit `scripts/gates.sh next` grün; dazu ein SSR-Test je Komponente. Liest ein Spec einen JS-Global, stellt der Web-Build einen gleichnamigen Test-Hook bereit.
7. Jeder alte Node-Testfall des Bereichs steht in der Zuordnungstabelle im Answer mit seinem neuen Test.

## Phasen

Jede Phase ist ein Branch `rewrite/pN-<name>`, gestapelt auf der vorigen. Michel pusht und mergt.

| Phase | Tickets | Inhalt |
|---|---|---|
| P0 Fundament | 01–09 | VM-Umgebung, Baseline, Workspace, CI, ADR, Sofort-Fixes, zwei Spikes |
| P1 Core-Logik | 10–19 | pure Funktionen aus `ui/*.js` nach `companion-core`, Golden-Orakel |
| P2 Vertrag + IPC | 20–25 | `companion-ipc`, Event-Abgriff, Protokoll, Pipe, Overlay-Host, Daten aus Rust |
| P3 egui-Overlay | 26–39 | alle Panels, Loadscreen, Preview, Snapshot-Suite |
| P4 Backend ohne Tauri | 40–45 | `companion-backend`, `InProcBackend`, Aufteilung großer Module |
| P5 Dioxus | 46–62 | alle Tabs, Desktop-Shell |
| P6 Cutover | 63–66 | Umschalten, Standalone, Doku, Audit |
