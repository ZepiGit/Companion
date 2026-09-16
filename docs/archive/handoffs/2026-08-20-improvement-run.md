/# Handoff: Improvement Run (Semantic States, Action Row, Quality Sweep)

Datum: 2026-08-20 · Commit: `84c096c` auf `origin/main` · Operator: OMP-Session „Improve" (w30)

## Plan

- **Objective:** Voller Sweep — Layout aller Features modernisieren (bestehende Identität), Funktionalität
  bestehender Features verbessern (keine neuen), Code-Qualitäts-Pass Rust+JS. 7-Tab-IA, Element-IDs und
  AppStorage-Keys stabil.
- **Owner:** OMP-Hauptsession; datei-disjunkte Pakete an herdr-Agents (rust-quality, overlay-polish).
- **Akzeptanz:** `npm run verify` + Rust-Gate grün, alle Pages gewalkt, Commit auf `main` (WORKFLOW_POLICY).
- **Riskante Systeme:** keine externen Writes; GitHub-Push am Ende.

## Queue (Pakete → Ergebnis)

| Paket | Inhalt | Ausführung |
|---|---|---|
| Foundation | `--state-*`-Token, `.state-card`/`.state-chip`, `stateCard()` (dom.js), Fokus-Fix (`--primary`-Vars waren NIE definiert → Ringe tot), Hit-Areas | inline |
| A Live | Undo-Toast, Tastatur-Reorder ▲/▼, Edit-Status am Customize-Knopf (aria-pressed), Remove als echtes `<button>` | inline |
| B Champions | Aktionsleiste (Save/Use-in-Live/Overlay) + Meta `Provider · Patch · Lane`, State-Cards Laden/Fehler/ProBuilds mit Retry | inline |
| C Tiers/Mayhem | Status-Renderer → State-Cards mit Retry; R-3/R-4 aus Audit 2026-08-05 **verified fixed** | inline |
| D Builds | Provenienz-Chips (src/Custom), `patch`-Stempel + Stale-Chip, Save/Fav/Import-Toasts, build-empty als State-Card | inline |
| E Profil | Recap-Klartextzeile, Top-Champ-Kacheln → Champion+Trends, History-Empty-Card, Cache-Notice im Stale-Vokabular | inline |
| F Overlay/Settings | Preflight-Checkliste (Module/Hold/Vollbild), Live-Status-Pill; Fenster-Polish (Token, i18n, `–`-Fallbacks) | inline + herdr `overlay-polish` (Fable 5) |
| G Rust | `lock_ext.rs` NEU (+Poison-Tests), unwrap-Sweep 11 Module, `LOADSCREEN_MAX_MS`-Hardcap + LCU-tot-Exit, Storage-Init-Fehler sichtbar, emit außerhalb Lock | herdr `rust-quality` (Grok 4.6), von Operator verifiziert |
| H i18n/A11y | Escape für Deep-Dive+Vollbild-Modal, Fokus-Handling, Customize-Chrome i18n; ~60 Keys (en/de/es/ko) | inline |

Kontingenz aktiv: `task`-Subagents ohne Backend-Konnektivität → sequentiell inline + herdr für disjunkte Pakete.

## Run (Besonderheiten)

- herdr: Agents künftig mit `agent_args "--model <id>"` starten (Pane-Default unvorhersehbar);
  omp-Panes strippen `/` aus Eingaben — Steering slashfrei.
- Gefundener+gefixter Bug während Verifikation: `stateCard` prüfte `window.I18N` — `const`-Bindings
  klassischer Scripts landen nicht auf `window` → rohe i18n-Keys beim Erst-Render. Fix: `typeof`-Guard.
- Stale-Memory-Korrektur: `lock_ext.rs` existierte auf `main` NICHT (nur auf unmerged Branch) — Agent
  hat die dokumentierte Konvention korrekt neu materialisiert.

## Gate (Evidenz)

- `npm run verify`: Unit **153/153** · HMR ✓ · Playwright **30/30** (Snapshots bewusst regeneriert,
  Re-Run stabil; Diff = Action-Row + Pill, 984→1018px).
- Rust: check ✓ · clippy `-D warnings` ✓ · `cargo test` **146/0/10 ignored** (Baseline 144, +2 lock_ext) · fmt ✓.
- Browser-Walk (Dev-Server): Save-Flow end-to-end (Chip „Preview" + Toast), Undo restauriert
  `liveHidden_v1` exakt, Sprachwechsel übersetzt State-Cards live, Preflight reagiert auf Toggles,
  **0 Konsolenfehler** über alle 15 Fixtures inkl. Overlay/Loadscreen/Mayhem.
- `tests/preview/interaction-manifest.js` +3 Einträge (customize-card-tools 12, rec-actions 3, live-actions 2);
  `ui/tests/customize.test.mjs` um aria-pressed/Move-Assertions erweitert.

## Handoff

- **Done:** alles oben; AGENTS.md → „Repository Guidelines"; Graph aktualisiert; Push `f079351..84c096c`.
- **Blocked (Owner: Repo-Inhaber):** GitHub Actions Run 32355443133 startete nicht — Account-Billing
  („recent account payments have failed / spending limit"). Nach Billing-Fix: Run re-runnen; lokal ist
  das Gate vollständig bestanden.
- **Resume:** Nächster Sweep über `.agents/skills/lolcompanion-improvement-run/SKILL.md` fahren.
  Offene P2-Kandidaten aus `docs/UX_OPPORTUNITIES.md`: Match-Workspace (phasenweise), Evidenz-Drawer
  pro Empfehlung, Post-Game-Lernschleife.
