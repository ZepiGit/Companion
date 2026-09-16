# Handoff: Claude-Design-Endstand → App (Topbar-Merge, Loadout-Split, Match-Row v2)

**Datum:** 2026-08-26 · **Branch:** `agent/claude-design-port` (auf `release-195-integration`) · **Autor:** Claude Fable 5

Rücktransfer der Override-Ebene aus dem Claude-Design-Projekt **LoLCompanionPreview**
(`2f35bfec-4e05-489c-81fb-bd58b4961e2a`, Datei `LoLCompanion App.dc.html`, 266,8 KB) in
`ui/`. Quelle war der inline `<style>`-Block der `.dc.html` (473 Zeilen Override über
den Repo-Regeln) plus das zugehörige Markup.

## Vorgehen

Die Override-Ebene wurde maschinell gegen die sechs Repo-Stylesheets gediffed
(Mini-CSS-Parser, Ergebnis: 92 fehlende Selektoren, 102 Selektoren mit Wert-Diff)
statt per Augenmaß. Jeder Treffer wurde einzeln entschieden — Design gewinnt bei
Geometrie und Struktur, Repo gewinnt bei A11y, Token-Disziplin und getesteten Zusagen.

## Was portiert wurde

| Bereich | Änderung |
|---|---|
| **Topbar** | `<header>` + `.champ-banner` zu einem `<header class="app-topbar">` verschmolzen. Gemessen: **40px statt 42+66=108px** — 68px vertikales Budget zurück, auf dem 720px-Pflichtmaß ein knappes Zehntel. Das ◆-Markenlogo entfällt (einziger Produzent war `index.html`), Champion-Icon 42→26px. |
| **Tab-Leisten** | `.tabs` fest 34px (war ~42), `.tab` inline-flex mit `height:34px`; Champion-Untertabs Padding verdichtet. |
| **Loadout-Split** | Neuer `.loadout-split` in Live **und** Champions: Runen groß links über zwei Zeilen, Spells + Items rechts, Skill-Raster volle Breite unten. `.rec-grid2.setup` wird per `display:contents` aufgelöst. Belegter Effekt: Champion-Select **1389 → 941px Seitenhöhe (−448px)**. |
| **Runen-Kopf** | `comboChip` → `.loadout-keychip`: Pfad-Icon + WR + Spielzahl, zwei Chips (Primär/Sekundär), wandern über den neuen Slot `#live-rune-head` / `#rec-rune-head` neben die Überschrift. |
| **Skill-Order** | Neues 18×4-Raster mit Ability-Icon als Zeilenkopf (war Nummernkopf über vier Zeilen). Zellklassen `.rsm-cell.on.rsk-*` bewusst beibehalten, damit die bestehende Färbung greift. |
| **Items** | Gruppenlabel über der Icon-Reihe, Stat wandert bei Ein-Zeilen-Gruppen ins Label, keine Pfeile mehr im Loadout. |
| **Match-Row** | flex → Grid mit fünf Spuren (`champbox meta build stats kdabox`), `min-height:64px`. |
| **Sonstiges** | Icon-Größen eine Stufe hoch (9 Regeln), `a`/`a:hover`-Basisregeln, Runen-Board-Spaltenabstand fest 20px, Season-Stripe-Feinwerte, `.md-skill-arrow:empty`. |

## Zwei echte Bugfixes, die dabei herausfielen

1. **`--sk-q/w/e/r` waren im `.rec-skillorder`-Scope gefangen.** `profile.css`
   (`.md-skill-cell.on.sk-*`) konsumiert sie global — das Skill-Grid im Match-Detail
   blieb dadurch **ungefärbt**. Jetzt im `:root` bei `--ability-*`.
2. **Item-Icons rendern mit leerem `src`.** `itemIconRow` nutzt `LolData.iconUrl(id)`,
   das `items[id].image` aus `item.json` braucht; fehlt das Feld (Preview-Mock, oder
   `item.json` noch nicht geladen), gab es kein Bild — nur Alt-Text. Direkt daneben
   liegt `itemIconUrl(id)`, laut eigenem Kommentar genau als Rückfall gedacht, wurde
   aber nie verwendet. Jetzt `iconUrl(id) || itemIconUrl(id)`. Verifiziert: vorher
   3/3 Items ohne `src`, nachher 3/3 mit ladender URL.

## ⚠️ Bewusste Abweichungen vom Design (Repo gewinnt)

| Design will | Beibehalten | Grund |
|---|---|---|
| Spell-Zeile ohne Namenslabel | `.spell-label` bleibt sichtbar | `feature-regressions.test.mjs` sichert es ausdrücklich ab („UI-Politur hält Spell-Labels stabil"). Ein abgesichertes Feature still zu streichen wäre schlechter als eine dokumentierte Abweichung. Die WR-/Games-Chips kamen zusätzlich dazu. |
| Untertabs `min-height:28px` | **32px** | Bewusstes Touch-Ziel, von `trends.test.mjs:335` abgesichert. A11y schlägt Verdichtung (Port-Contract V3). Die Höhe spart das Design ohnehin übers Padding. |
| `.col-grid minmax(134px)` | **128px** | Auf 5 Karten bei 1080px und 8 bei 1568px kalibriert, mit dieser Begründung in `feature-regressions.test.mjs` festgehalten. Der 6px-Nudge trägt keine solche Zusage. |
| `.match-entry[data-open="true"]` | `.match-row.open` | `data-open` wird von `profile-view.js` **nie gesetzt** (verifiziert per grep) — der Design-Selektor wäre tot. |
| Rohe `0.15s ease` | `var(--dur-micro)`/`var(--ease-*)` | Motion-Tokens sind Repo-Konvention. |
| Roh-Hex für Raritäten | `var(--rarity-*)` | Tokenisierung ist dokumentierte Konvention (V9). |

**Nicht portiert (tot auf beiden Seiten):** `.season-list/-row/-icon/-copy/-label/-meta`,
`.md-stats`, `.md-stat`, `.md-rune-head`, `.col-empty`, `.profile-name-search`,
`.match-list`. Verifiziert: existieren weder in `profile.css` noch als Produzent in
`profile-view.js`. Die Override-Ebene kommentiert die Saison-Historie selbst als
„Reserve, aktuell ohne Einsatz".

## Fallstricke, die beim Umbau auffielen

- **`.match-build` ist bedingt** (`profile-view.js:493` — nur mit Runen/Spells/Items).
  Ohne Gegenmaßnahme rutschten `stats` und `kdabox` je eine Grid-Spalte nach links.
  Gelöst per fester `grid-column`-Zuweisung auf die beiden rechten Blöcke — rein CSS,
  kein JS-Eingriff.
- **`profile.css` trug bereits eine 4-Spalten-Definition** für `.match-row` im
  760er-Block. Sie war wirkungslos, solange `.match-row` `display:flex` hatte, und
  wird durch den Grid-Umbau erst lebendig. Die responsiven Spalten leben deshalb
  bewusst dort (eine Quelle), nicht doppelt in `style.css`.
- **Spezifitätsfalle:** `.mode-control` und `.banner-right` stehen weiter unten in
  `style.css` als der neue Topbar-Block und hätten einklassige Regeln überschrieben.
  Die Topbar-Regeln für Modus/Matchup sind deshalb zweistufig (`.app-topbar .topbar-*`).
- **`champs[id]` trägt kein `id`-Feld** (nur `slug`, `name`, …). Ein erster Entwurf
  mit `LolData.champIconUrl(champ.id)` hätte still einen leeren Kopf gerendert; die
  URL wird jetzt wie in `abilityIconUrl` aus dem Slug gebaut.
- **`.champion-inner-tabs` ist doppelt definiert** (`style.css` ~3305 und ~3434).
  Die zweite gewinnt; nur sie wurde geändert. Aufräumen wäre eine eigene Aufgabe.
- **Der Testblock „UI-Politur hält Spell-Labels…" existiert zweimal wortgleich**
  in `feature-regressions.test.mjs` (Z. 131-142 und 167-178) — beide laufen. Copy-Paste
  aus `cdeb77e`, nicht von mir angefasst.

## Nachgelagerte Selbstprüfung (2026-08-26, nach dem ersten Push)

Der Review-Schwarm lieferte keine Berichte (Agenten gingen idle, ohne auszugeben),
deshalb wurden die drei Prüffragen selbst und messend beantwortet:

- **Design-Treue:** derselbe Diff-Parser erneut gegen den portierten Stand gefahren.
  Von 92 fehlenden Selektoren und 102 Wert-Diffs bleiben 27 und 74 — **jeder davon
  klassifiziert**: 17 dokumentiert tot, 2 deklarierte Abweichungen, 5 gleiche Werte in
  anderer Schreibweise (`rgba(0,0,0,0.5)` ↔ `#0008`), 9 `.sr-only`-`!important`
  (Repo gewinnt), 47 reine Tokenisierung, 22 wo das Repo bereits sauberer ist als das
  Design, Rest Parser-Artefakte (Leerzeichen in `@media`, bewusste Höherskopung).
  **Null unerklärte Lücken.**
- **Topbar-Attribute nachgezählt:** `id` 209 → 213 (nur die 4 neuen Slots, **keine
  verloren**), `data-i18n*` 187 → 187, `aria-*`/`role` 105 → 104. Das eine fehlende
  `aria-hidden` saß auf dem absichtlich entfernten `<span class="logo">`.
- **Kontrast am gerenderten Zustand gemessen** (nicht gerechnet — `color-mix` und
  Alpha lassen sich von Hand nicht seriös auflösen): alle 11 neuen Text/Hintergrund-
  Paare bestehen, niedrigster Wert **5.01:1** bei geforderten 4.5.

### ⚠️ Dabei gefundener eigener Fehler (behoben)

`.adopt-primary` („★ Save as build", die Primäraktion der Zeile) maß nach meiner
Verdichtungsregel nur **101×19px** — unter dem WCAG-2.5.8-Minimum von 24×24.
`.mini` kam über seine Basisregeln gerade auf 24. Behoben mit `min-height: 24px`
in derselben Regel; nachgemessen: **101×24px**. Die doppelte
`.loadout-split .adopt-primary`-Definition wurde dabei auf eine Quelle reduziert.
Lehre: Verdichtungsregeln, die `padding` und `font-size` gleichzeitig senken, brauchen
eine gemessene Untergrenze — die Rechnung im Kopf (3+3+13.2 ≈ 19) fällt sonst auf.

### Korrektheit — ebenfalls selbst gemessen

- **Overlay und Loadscreen sind nicht betroffen.** `overlay.html` lädt nur
  `tokens.css` + `themes.css`, `loadscreen.html` gar kein externes CSS; beide
  Dateien wurden nicht angefasst. Die gewachsenen Icon-Größen (u. a. `.spell-icon`
  26→40px) erreichen die engen Fenster also gar nicht.
- **`nth-child`-Zuweisungen am lebenden DOM belegt**, inklusive des Falls
  „Sektion per `data-elem`-Schalter ausgeblendet": runes col1/row1, spells
  col2/row1, items col2/row2, skills col1/row3 — und mit ausgeblendeter
  Spells-Sektion **behält jede andere Zelle ihre Position**, die versteckte
  kollabiert nur auf Höhe 0. Kein Verrutschen.
- **`lineFor`-Signaturwechsel** (`withArrow, primary` → `primary, statInLabel`):
  alle vier Aufrufstellen geprüft, alle korrekt nachgezogen.
- **`recSkillMatrix` entfernt** — durch den Umbau ohne Aufrufer geblieben
  (verifiziert per grep über `ui/` und `tests/`). Die Zellklassen `.rsm-cell`/
  `.rsk-*` bleiben, das neue Raster nutzt sie weiter.
- **Jede neue Klasse hat einen Produzenten** (`loadout-*`, `g-head`,
  `g-head-fallback`, `topbar-*`, `app-topbar`, die beiden Kopf-Slots) — kein
  toter Selektor eingeschleppt.

## Gates

- `npm run verify` vollständig grün: `check:js` 44 Dateien · **Node 172/172** ·
  HMR bestanden (isolierter Port) · **Playwright 40/40** · `standalone` gebaut.
- Sicht-Gates eigenes Skript, beide Pflichtviewports: Topbar **40px**, Tabs **34px**,
  Split-Grid aktiv, **kein horizontaler Überlauf** (1080/1080, 1568/1568),
  keine Konsolenfehler, `.brand` entfernt, Champion + Badges in der Topbar.
- Snapshots `champ-select-ahri` und `dashboard-disconnected` **bewusst regeneriert**
  nach visueller Abnahme; Stabilität durch zweiten Lauf ohne `--update` belegt (40/40).

## Reproduzieren / Rückbau

```bash
npm ci          # im Worktree nötig: node_modules ist dort leer, hmr-smoke.mjs
                # baut den Vite-Pfad fest auf <repoRoot>/node_modules
npm run verify
```

Rückbau: die fünf `ui/`-Dateien revertieren und die zwei Snapshots zurücksetzen.
Die beiden Bugfixes (`--sk-*` global, Item-Icon-Fallback) sind unabhängig vom
Design-Port und sollten einen Revert überleben.

## Offene Punkte

- `templates/redesign-2026` im Design-System-Projekt (`6055a835`) ist ein **anderer**
  Entwurf als der hier portierte Preview-Endstand. Vor der nächsten Runde klären,
  welcher der beiden der Zielzustand ist.
- Die reinen Tokenisierungen aus dem Diff (`12px`→`var(--s-3)` usw., ~60 Stellen in
  `profile.css`) wurden **nicht** übernommen: identischer Rechenwert, null visuelle
  Wirkung, für „1:1" irrelevant. Wäre eine eigene Aufräum-Aufgabe.
- Der Overlay- und der Loadscreen-Pfad wurden nicht angefasst.
