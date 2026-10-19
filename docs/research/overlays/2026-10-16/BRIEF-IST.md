# Brief für plan-analyst (Phase 1: Companion-Ist-Analyse)

Lies zuerst `docs/research/overlays/2026-10-16/README.md` (Ist-Template, Grenzen) und `CLAUDE.md`
(Zustandsschichten, Lock-Regeln, i18n, DOM-Helfer `el()/svgEl()`, Live Suite/Interaktionsmanifest,
Preview-Mocks same-shape). Repo: `C:\Users\miche\Desktop\Companion - Kopie`.

- Der Arbeitsbaum enthält viele uncommittete Änderungen von Michel; sie sind der maßgebliche Stand.
  Lies Dateien, nicht `git`-Historie.
- Read-only gegenüber Code. Schreiben nur deine Datei `docs/research/overlays/2026-10-16/ist-<slug>.md`.
- Jede Aussage mit `path:line`. Nichts raten; Unklares als offene Frage.
- `flash-scout` für Fleißsuche (alle Stellen eines Bezeichners, Event-Namen, Settings-Keys, Tests,
  Manifest-Einträge). Bestätige den unten genannten Ist-Stand per flash-scout und vermerke Abweichungen.
- Gemeinsam genutzte Dateien (Konfliktfläche): `ui/overlay.js`, `ui/overlay.html`, `ui/main.js`,
  `ui/index.html`, `ui/i18n.js`, `src-tauri/src/main.rs`, `live_client.rs`, `state.rs`, `settings.rs`,
  `tests/preview/interaction-manifest.js`, `tools/preview/fixtures.js`, `tools/preview/mock-bootstrap.js`,
  `tools/standalone/backend.js`. Liste genau, welche Bereiche (Funktion/Zeilen) dein Feature dort
  berühren müsste, und ob sich das Feature in ein eigenes Modul auslagern lässt, sodass nur ein
  Integrations-Ticket die gemeinsamen Dateien berührt.
- Die zugehörige Fremd-App-Spec `spec-<slug>.md` entsteht parallel; du musst nicht darauf warten.
  Falls sie bei Abschluss schon existiert, gleiche Annahmen ab.

Abschlussbericht: Pfad der Datei, Kernbefund (5–10 Zeilen), Konfliktliste gemeinsamer Dateien,
offene Fragen an den Orchestrator.
