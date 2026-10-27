# Handoff: Redesign-2026-Audit (Phase 1) + Reparatur (Phase 2)

- **Agent:** Claude Fable (Worktree `agent/fable-audit-redesign-2026`)
- **Datum:** 2026-08-29/30
- **Auftrag:** `Surface selection and variations/design_handoff_redesign_2026/PROMPT-AUDIT.md` — Ist-Zustand der Redesign-2026-Umsetzung gegen `design_handoff_redesign_2026/README.md` prüfen (52 Punkte), belegen, nach Go reparieren. Zusätzliche User-Anforderung während des Laufs: „when Window size is being increased, all elements must scale with it" (als P53 aufgenommen).

## Ergebnis

- **`docs/archive/audits/AUDIT.md`** (früher Repo-Root) ist das vollständige Protokoll: 52 Punkte + S1 + P53, je mit Beobachtung, Status, Datei:Zeile, Messwerten, Reparaturliste nach Schwere, Phase-2-Abschluss mit Abnahme.
- Phase-1-Stand: 25 OK · 21 TEILWEISE · 4 FALSCH · 2 FEHLT → Nachbessern.
- **Phase-2-Endstand: 50/52 OK**, 2 TEILWEISE als begründete D1-Ausnahme (P4 Tiers-/Mayhem-Rail-Einträge, P26 Champions-Subtab-Struktur — Produktentscheidung nötig, ob Tiers/Trends/Mayhem-Hub in Champs›Overview aufgehen).

## Commits (ein Commit pro Prüfgruppe, Reihenfolge der Spec)

| Commit | Gruppe | Kern |
|---|---|---|
| `5e8f5a5`+`ec8f033` | Audit | docs/archive/audits/AUDIT.md (Phase 1) + P43-Provider-Liste |
| `8b6482b` | Shell | Rail-Label 7.5px (`--rail-label-fs`), inaktiv `--muted`, Banner „· Mid vs Yasuo"-Muted-Text (`#champ-vs`) |
| `8727f05` | Live | Kaskaden-Fix Runes/Skill (`.rune-page.blitz`-Ebene), klickbare Runen-Seiten-Tabs (`runePageTab`), Baum-Farbton-Ringe (`--tree-*`, Prototyp-Tints), Pfad-Leiste je Spalte, `--ability-*` auf Handoff-Hex, Matchup-Gap 14/Tag „Mid · Emerald+", Itemname 17px, Komponenten-Kopf `COMPONENTS · … g held`, Runen-Hinweistext statt Karten-Hiding (i18n ×4) |
| `cb86d40` | Modi | A1: Mode-Chip treibt Scope in beide Richtungen (auch ohne Champion, Rift-Rückweg lädt neu), Augments nur Arena, Tier-Badges modusabhängig (`--tier-s..d` ↔ `--tier-m*`), Map-Label chip-getrieben außerhalb des Spiels |
| `168ecde` | Builds | Suche exakt 184px (Wrapper trägt Breite), `.champ-ac` auf Spec (top 36/z 20/`--bg2`/Schatten wörtlich), Zeilen-Typo/Icon, **Quick-Pick lädt die Empfehlung des Build-Champions** (eigener Cache, kein `lastRec`-Desync) |
| `d2d5c0e` | Collection | Rarity-Reihenfolge rare→prestige, Splash-Art in Karten, Lightbox-Klick überall, `.profile-state` |
| `0b26c5b` | Settings/Overlay | Provider-Neutralisierung (10 Stellen; `neutralSourceLabel` „Meta"/„Pro"), **Inline-Overlay-Preview** (`#overlay-inline-preview`, füllt Karte, Komponenten-Gold, Fußnote `★ Build · 55% · hold Tab`), **`LolData.componentGoldRows()`** als EINE Geldbeutel-Logik für Live/Overlay/Preview, Overlay `−X g` + grüner Ring, Preflight (Warn-Zustand + Change, WILL SHOW IN GAME, Buttons in Box, dynamisches Hotkey-Diagramm), Appearance-Subkarte, §8-Reihenfolge |
| `ba651d4` | Customize + P53 | drop-target-Cleanup nach Drop, `scale(1.02)` raus; **Fenster-Skalierung** `zoom=clamp(1, Breite/1440, 1.5)` nur Hauptfenster (ui/window-chrome.js) |
| `21e3f74` | Tests | preview.spec auf Spec-Verträge (#phase = Map-Label, `−X g`), Manifest `preflight-change`, Snapshots regeneriert, endDrag jsdom-kompatibel |

## Gates / Nachweise

- `npm test` **172/0** · `npm run test:hmr` grün · Playwright-Live-Suite **40/40 zweimal in Folge** (`VITE_PORT=5177` gegen den Worktree-Vite — Achtung: :5173 lief während der Arbeit mit einem anderen Checkout, `reuseExistingServer` würde ihn sonst wiederverwenden).
- Laufzeit-Messläufe (eigener Headless-Chromium, Skripte `*-verify.mjs` untracked im Worktree, Screenshots `audit-shots/`): Kartenbreiten 7×662.0, Ring `#e0503a 1.5px`, Tabs/Popover/Preflight/Preview/Skalierung — Zahlen in AUDIT.md.
- Ein einmaliger Axe-Flake (profile-v2, nur unter voller Parallellast, danach 2× grün) — Watch-Item, vermutlich Splash-Art-Ladezeiten.
- Rust unberührt; `cargo`-Gates nicht nötig/nicht gelaufen. CI deckt Merge ab.

## Offen / Entscheidungen für den Integrator

1. **D1:** Tiers-Rail-Eintrag, Mayhem-Hub-Tab, Trends-Subtab behalten oder gemäß Spec in Champs›Overview konsolidieren (P4/P26 bleiben bis dahin TEILWEISE).
2. **D3:** Titlebar 34→44px (vorbestehend, nicht Teil der 52 Punkte).
3. P23-Detail: ARAM-Rollenfilter-Labels (All/Poke/Engage/Sustain) bräuchten eine Datenquelle.
4. P44-Detail: Settings-Obergliederung (vier Top-Level-Gruppen) wäre ein eigener IA-Pass.

## Nachtrag: D1 umgesetzt (2026-08-30, ultracode)

Auf User-Anweisung („ultracode D1") wurde die offene D1-Entscheidung umgesetzt (Commit `b9aa99d`):
Rail spec-exakt (5 Einträge), Tier-Liste + Mayhem-Hub leben jetzt modusabhängig im neuen
**Champions › Overview**-Subtab (echtes drittes Panel neben Build/Trends; ohne Champion erreichbar,
Default beim frischen Öffnen; Queue der Tier-Liste folgt dem Modus rift/aram/arena; Mayhem zeigt den Hub).
Champion-Auswahl springt zur Build-Ansicht. **P4 + P26 damit OK** — verbleibende dokumentierte Reste:
Trends als 5. Subtab (App-Zusatz), D3 Titlebar.
Vorgehen: Inventur-Workflow (5 parallele Leser, 191 Fundstellen) → Implementierung → adversarialer
3-Linsen-Verify-Workflow + eigener Laufzeit-Smoke (Overview-Default, Modus-Switch, Queue-Sync, 0 Fehler).
Gates danach: npm 172/0 · Playwright 40/40 (Doppellauf) · HMR grün.
Watch-Item: die Live-Suite zeigt unter voller Parallellast gelegentlich EINEN Einzeltest-Flake
(bisher je einmal axe bzw. Settings-Screenshot; isoliert und im Wiederholungslauf sofort grün) —
ggf. CI-retries erwägen.

## Reproduzieren / Revert

- Branch: `agent/fable-audit-redesign-2026` (gepusht). Verify: `npm test && npm run test:hmr && VITE_PORT=<frei> npx playwright test`.
- Revert gruppenweise pro Commit möglich (jede Gruppe in sich geschlossen); docs/archive/audits/AUDIT.md dokumentiert je Punkt Datei:Zeile.
