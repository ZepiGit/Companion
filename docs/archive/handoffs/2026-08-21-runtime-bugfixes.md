# Handoff: Laufzeit-Bugfixes (Screenshots vom 2026-08-21)

**Agenten:** Claude (Orchestrator + Edit-Mode/Chart), Qwen-3.8-max-free w4Y:p1 (Rust-Retry), Qwen-3.8-max-free w4Y:p4 (Champion-Resolver)

Der Nutzer meldete drei Laufzeit-Brüche per Screenshot; alle lokalen Gates waren grün — reine Runtime-Probleme.

## 1. Empfehlungen brechen bei transientem op.gg-503 ab

**Symptom:** `Recommendations failed: opgg: HTTP status server error (503 Service Unavailable)` — derselbe Endpoint lieferte Minuten später wieder 200 (verifiziert mit/ohne Browser-UA).

**Fix (`src-tauri/src/recommendations.rs`):** Neuer `get_with_retry` in den geteilten Helfern `get_json`/`get_text` (alle Provider): bis zu 2 Wiederholungen mit 400 ms/900 ms Backoff bei 5xx sowie reqwest-Timeout/-Connect-Fehlern. 4xx (inkl. 429) wird nie wiederholt. Retry-Entscheidung als reine Funktion `ist_transient` mit Unit-Test `transient_status_selection`.

## 2. Match-Historie: „Unbekannt" + fehlende Icons bei JADE-Matches

**Root Cause (Nutzer-DB `state.sqlite3`):** JADE-Matches (Queue 4310) tragen championIds mit Offset +60000 — belegt: `60015` (= Sivir 15), `60081` (= Ezreal 81). Data Dragon kennt diese IDs nicht → Name-Lookup und `champIconUrl` liefen ins Leere.

**Fix (`ui/shared.js`, `ui/profile-view.js`, `ui/main.js`, `ui/i18n.js`):**
- `LolData.champById(id)` — direkter Lookup, sonst Normalisierung 60000..60999 → Basis-ID; unbekannt → `null`.
- `champIconUrl` nutzt intern `champById` (Icons überall normalisiert).
- Alle direkten `LolData.champs?.[…]`-Lookups in `profile-view.js` auf `champById` umgestellt.
- Chart-Label in `main.js` (`matchesSection`): hartkodiertes `"Unbekannt"` → i18n-Key `champ.unknown` ({en,de,es,ko}).
- Tests: `ui/tests/shared.test.mjs` — direkte ID, 60xxx-Offset, unbekannte IDs → null, Icon-URL für 60015.

Queue-Labels „JADE"/„KIWI" bleiben bewusst der rohe gameMode-String (öffentliche Modusnamen nicht verifizierbar; kein erfundenes Mapping).

## 3. Edit-Mode (Anpassen) zerquetscht das Live-Tab

**Root Cause (`ui/style.css`):** `.customize-drawer` war ein 320 px breiter Seiten-Drawer + `body.edit-mode main { margin-right: 320px }`. Auf dem 477 px-Portrait-Fenster blieben ~150 px Inhalt: Karten unlesbar, ▲▼⠿✕-Werkzeuge überlappten die Action-Row („Overlay settings").

**Fix:**
- Drawer ist jetzt ein **Bottom-Sheet** (fixed unten, volle Breite, `max-height: 40vh`, `translateY`-Transition); `main` bekommt `margin-bottom: 42vh`, damit die unterste Karte erreichbar bleibt.
- `body.edit-mode .dashboard-grid > .card { padding-top: 44px }` — Kopffreiheit für die absolute Werkzeugleiste.
- Browserverifiziert (477×848): Kartenbreite 437 px, Sheet unten (volle Breite), kein Overlap Werkzeuge↔Action-Row, kein horizontaler Overflow.
- Regressionstest: `tests/preview/interaction-contract.spec.js` — „customize drawer docks at the bottom and keeps cards full-width" (Geometrie-Asserts: Sheet unten/volle Breite, Kartenbreite > 80 % Viewport, kein Overlap, kein hScroll).

## Nebenbefund (Infrastruktur, kein Code)

- Verwaister Vite-Devserver blockierte Port 5173 (Playwright-Start schlug fehl) — beendet.
- Vite kann nach parallelen Datei-Writes eine **leere** style.css cachen (served len 0, Sheet mit 0 Regeln); `touch ui/style.css` erzwingt den Re-Read. Bei „plötzlich ungestyltem" Preview zuerst das prüfen.

## Verifikation

- `node --test ui/tests/shared.test.mjs` — 43/43.
- `cargo +gnu test recommendations` — 22 passed.
- Vollgate: `npm run verify` + volles Rust-Gate (check/clippy/test/fmt) — Ergebnisse im Sitzungsprotokoll; Commit erfolgt erst nach grünem Gate.

## Offen / bewusst nicht gemacht

- CI auf GitHub schlägt weiterhin nach ~4 s fehl (Billing/Spending-Limit des Accounts, kein Code-Problem — Jobs starten gar nicht). Nach Behebung in GitHub Billing & plans: Workflow re-runnen.
- Kein Mapping der Queue-IDs 4310/2400 auf Anzeigenamen (unbekannt/unverifizierbar).
