# Handoff: design-sync Tokens-Refresh + Grid-Overlay (Claude Design DS 6055a835)

**Datum:** 2026-08-25 · **Branch:** `worktree-design-sync-refresh` · **Auslöser:** `/design-sync`

Ziel-Projekt: Claude Design **"LoLCompanion Design System"**
`6055a835-d4a6-46c6-a01e-37c0b0a4573f` (`PROJECT_TYPE_DESIGN_SYSTEM`).

## Ausgangslage (Befund, nicht Annahme)

Der Auftrag lautete „LoLCompanion in Claude Design bringen". Die Untersuchung ergab:
das ist **bereits geschehen** — ein früherer Lauf hatte ein Tokens-only-DS angelegt
und in OpenDesign (`LoLCompanionPreview`, `_ds/lolcompanion-design-system-6055a835-…/`)
eingebunden. Die UUID im OD-Ordnernamen ist der Beweis der Zuordnung.

Fehlend war die `.design-sync/config.json` im Repo — deshalb sah der Lauf wie ein
Erst-Sync aus (SKILL-Fall „re-adopting the project after the config was lost").

Das DS stand auf dem Stand **2026-07-16** und trug fünf konkrete Defekte:

| Defekt | Beleg |
|---|---|
| `--off: #6c6c7c` → 3.88:1 auf `--bg`, unter WCAG-AA | Repo hatte längst `#868695` (≥4.5:1 auf allen vier Flächen) |
| Google-Fonts-`@import` in `tokens.css` | CSP der App verbietet googleapis/gstatic (`tauri-config.spec`) |
| Font-Mismatch Inter/JetBrains vs. Fira Sans/Fira Code | `ui/tokens.css` Z. 104–105 |
| `_ds_bundle.css` 67 KB vs. `ui/style.css` 134 KB | rund die Hälfte der Komponenten-Styles fehlte |
| README erfand `.card-head` und `.scope-tab` | verifiziert: existieren in `ui/style.css` nicht; Kartentitel ist `h2` |

## Was gebaut wurde

- **`ui/tokens.css`** — 17 `@kind`-Marker gesetzt (Gradients → `color`, Shadow-Listen
  → `shadow`, Dauern/Easings → `other`) plus Header-Warnung, sie nicht zu entfernen.
  Sie lagen vorher nur in der hochgeladenen Kopie und gingen bei jedem Rebuild verloren.
  **Einzige Änderung an App-Code**; reine Kommentare, kein Wertwechsel.
- **`.design-sync/build.mjs`** — deterministischer Bundle-Build mit eingebauten Gates
  (`[CSS_IMPORT_MISSING]`, `[CSS_BUNDLE_UNREACHABLE]`, Remote-Font-Regression,
  `--off`-Regression, `@kind`-Verlust). Der Standard-Konverter ist nicht anwendbar:
  kein React, kein `dist/`, keine `.d.ts` — SKILL erlaubt für diesen Fall das Erzeugen
  des Layouts mit Repo-Mitteln.
- **`.design-sync/grid-overlay.css`** — umschaltbares Ausrichtungsraster
  (`data-grid` / `="columns"` / `="baseline"` auf `<html>`). Bewusst **nicht** in `ui/`:
  es ist eine Review-Hilfe des DS, kein App-Feature — läge es in `ui/style.css`, würde
  es als Teil von `_ds_bundle.css` bei jedem Sync überschrieben.
- **`.design-sync/verify-grid.mjs`** — Render-Check in echtem Chromium.
- **`.design-sync/conventions.md`** — Conventions-Header; Klassenvokabular gegen
  `ui/style.css` verifiziert, die zwei erfundenen Klassen entfernt, Grid dokumentiert
  (inkl. der Anweisung an den Design-Agenten, `data-grid` **nicht** auszuliefern).
- **`.design-sync/config.json` / `NOTES.md`** — Pin auf `projectId` + Fallstricke.

## Gates (Belege)

- `npm test` — exit 0, vor und nach der `ui/tokens.css`-Änderung.
- `node .design-sync/build.mjs` — `81 Tokens, 17 @kind-Marker, validate: clean`.
- `node .design-sync/verify-grid.mjs` — 4/2/2 Gradients für `both`/`columns`/`baseline`,
  `color-mix()` aufgelöst, ohne `data-grid` kein Overlay, `.card` = `rgb(22,22,31)`
  (= `--card`, beweist dass die `@import`-Hülle trägt).
- Sicht-Check `ds-bundle/.grid-check.png`: erste Fassung (20 %/42 %) war eine blaue
  Wand — auf 7 %/18 % korrigiert und erneut belegt. Der maschinelle Check war bei
  beiden Fassungen grün; nur der Blick aufs Bild hat es gefunden.
- Nach-Upload `list_files`: `grid-overlay.css` neu vorhanden, **alle** fremden Pfade
  unverändert vorhanden.

## ⚠️ Warum `deletes: []` — nicht verhandelbar

Das Zielprojekt enthält Arbeit, die **kein** Build erzeugt. Die SKILL-Standardregel
(„lösche, was der Build nicht produziert") hätte sie vernichtet:

- `templates/redesign-2026/**` — Redesign „Variante A": 5 Mockups, `ds-base.js`,
  `support.js`, `handoff/` mit `style-patch.md` (8 Patch-Punkte) und `tokens.css`
- `components/Foundations/{Tokens,Patterns}.html` — handgeschriebene Preview-Karten
- `uploads/**` — 9 Referenz-Screenshots

Es gibt **kein `_ds_sync.json`** (kein Anchor), also ist keine Löschliste ableitbar.
Jeder künftige Lauf muss `deletes: []` fahren, solange das so bleibt.

## Reproduzieren / Rückbau

```bash
node .design-sync/build.mjs        # erzeugt ds-bundle/ (gitignored)
node .design-sync/verify-grid.mjs  # Render-Check + ds-bundle/.grid-check.png
```

Rückbau des DS: es existiert keine Sicherung des 07-16-Stands. Die alten Werte stehen
oben in der Defekt-Tabelle; `_ds_bundle.js`, `_ds_manifest.json` und
`_adherence.oxlintrc.json` wurden nie angefasst. Rückbau im Repo: `ui/tokens.css`
revertieren (nur Kommentare) und `.design-sync/` löschen.

## Offene Punkte

- **`templates/redesign-2026` ist noch nicht in `ui/` eingeflossen.** Solange das offen
  ist, beschreiben DS-Tokens und Redesign-Handoff zwei verschiedene Zielzustände. Vor
  dem nächsten Repo→DS-Push klären, welche Richtung gilt.
- **Fonts:** Fira Sans/Fira Code werden nicht mitgeliefert; ohne lokale Installation
  greift `system-ui`. Vom Nutzer am 2026-08-25 ausdrücklich so entschieden.
- **`themes.css` nur kopiert, nicht geprüft** — die vier Themes sind ungetestet gegen
  das Grid; auf `oled` (echtes Schwarz) könnte das Raster anders wirken.
- **Komponenten-Picker bleibt leer** (`_ds_bundle.js` hat `components: []`). Das ist bei
  einer Vanilla-HTML/CSS/JS-App korrekt und kein Fehler.
