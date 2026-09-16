# Handoff: OpenDesign-Endstand f87cb27d → App (Cluster A–H, Build 194)

**Agent:** Claude Fable · **Datum:** 2026-08-22 · **Basis:** `066b859` (auf b314a48/Build 193)
**Design-SOLL:** `LoLCompanion App.dc.html`, SHA-256 `f87cb27d053f4ba6d457ce5e53cbee1238f660ac012401d6228ccca63ec11111`
(264.600 B, mtime 2026-08-22 18:13:37 — zu Beginn UND vor dem Commit hashgeprüft, unverändert).
**Contract:** `.agents/FABLE_PORT_CONTRACT.md` (15 Vorab-Entscheidungen V1–V15 + Nachträge N1–N5).

## Was gebaut wurde (Delta, §4-Cluster)

| Cluster | Ergebnis |
|---|---|
| **A — Sammlung v2** | Kompletter Neubau von `collectionView` (ui/profile-view.js) nach Design: `col-page/topbar/seg/body/rail` (Bestands-Summen, Raritäts-Zähler mit 6 Gem-Formen inkl. Prestige-Regenbogenring, debouncete Suche, Champion-Rail „Alle"+alle Champions mit dim-Zustand), gruppierter Katalog (Champion/Seltenheit) mit Sticky-Kopf, „Alle Skins anzeigen"-Schalter (Katalog lazy), Chroma-Badges `◈ n` (echte CDragon-Zahlen), Lightbox mit Fokusfalle/ESC/Backdrop/Rückfokus. Karten nutzen Loading-Art (308/508), Lightbox Splash (1215/717). Backend: `get_collection` um optionalen `catalog`-Parameter (Gesamtkatalog aus dem `skin_meta()`-Cache, ohne Basis-Skins), Ward-/Emote-Anreicherung über neue CDragon-Caches (`ward-skins.json`, `summoner-emotes.json`; Bild-URLs auf den CSP-erlaubten raw-Host gemappt) und Chroma-Zählung erweitert — je 4 neue Unit-Tests. |
| **B — Skill-Panel v2** | `appendSkillPanel`: Titel + Untertitel „Max-Priorität · R auf a/b/c" (ECHTE R-Level aus der Timeline), Prio-Kette als `md-abil`-Kacheln (32px, `--ac`-Token + Data-Dragon-Ability-Bild als background-image, 404-fest) mit ›-Pfeilen, 18-Level-Raster mit `md-abil sm`-Zeilenköpfen und `--sk-*`-gefärbten on-Zellen. Priorität = Punkteanzahl desc, Tie = früherer Erstpunkt (Contract V8, keine Provider-Statistik). |
| **C — Detail-Teams** | `renderMatchDetail` von 3 Spalten auf `md-main`/`md-side` (Design-Grid 1.45fr/0.9fr). Runen-Board neu mit Design-Klassen (`md-rune-board/-col/-rowline trees|keys|wells`, `md-tree/md-ks/md-well/md-shard`, `--rune`-Skalenvariable + Container-Query). Teams: `md-player-wrap/-icon-btn/-name-btn`, Ergebnis-Chip nur am eigenen Team; Icon = pd-Toggle, Name = Fremdprofil (Contract V2 — der Auftragstext war hier falsch, das Design galt). Legacy-Klassen (`md-champbtn`, `detail-part`) bleiben für bestehende Scans erhalten. |
| **D — Loadout/pd** | `mdPlayerLoadout` (`lo-key/-rune/-sep/-spell/-item`; Sekundär-Symbol = erste Sekundärrune, Fallback Baum-Icon) und `mdPlayerDetailStrip` (`pd-label/-key/-rune/-shard/-sep/-item`) ersetzen die schweren v1-Minis + das v1-Spieler-Detail (Board+Item-Gold+Timeline) — Contract V6. |
| **E — Overview v2** | `renderOverview` (ui/main.js) neu: `profile-overview-grid` mit Rang-Karten v2 (eigene Embleme aus `ui/assets/ranks/` für 7 Tiers, Contract V10; LP-Sparkline v2 mit Flächenfüllung + tiergebundenem Delta-Chip), Meistgespielt- und Mitspieler-Karte links; rechts bestehende Historie (Queue-Leiste = vorhandene `historyBar` im Design-Look, Filter wirkt wie im Design auf Chart+Recap+Liste). Perf-Chart als eigenes SVG (V15, ersetzt Chart.js im Profil, gilt via `matchesSection` auch für Fremdprofile — N1). Profil-Zustände über `stateCard` in `.profile-state` (Loading role=status, Error role=alert + Retry). Subtabs 4 → 3 (LP-Tab entfallen, V4); Mastery-Karte + v1-Sidebar-Aggregate in der EIGENEN Übersicht entfallen (V5; Fremdprofil unverändert). Season-Stripe rendert jetzt Embleme (nur bei vorhandenem Asset). `get_profile_stats` limit 100 → 50 (V11). |
| **F — Meistgespielt** | Frontend-Aggregation über `d.matches` (50er-Fenster) je Queue-Tab 420/440, UNABHÄNGIG vom globalen Filter (Design Z. 2894). Top 5: games desc, Tie wins desc, dann Name; WR-Schwelle 50 %. Karten-Meta = echtes Fenster (`min(50, n)`). |
| **G — Mitspieler** | `get_profile_stats(limit:50).recentlyPlayedWith` (gleiches Team, ≥2 Spiele, ohne selbst — Backend). Frontend: games desc, Tie WR desc, dann Name, Top 4. Avatar = Monogramm (Payload hat kein Icon/puuid — nichts erfunden). Regeln vollständig im Contract (Zeile G-Regeln). |
| **H — Kleinteile** | `.match-list` als Zweitklasse der Matchliste; `liveBadge` war bereits produziert (`#badge-live.badge.on/off` in index.html — der §4-Scan traf den Binding-Namen, keine fehlende Klasse). Caret trägt jetzt „▾ Details" (i18n). |

## 1:1-Abgleich der übrigen Screens

Live · Tier Lists · ARAM Mayhem · Champions · Builds · Settings + Modus-Umschalter + Customize-Modal +
Toast wurden im Vorfeld (Design-Critique, alle Screens gerendert und durchgeklickt) gegen `github.md`
geprüft: Diese Screens waren zuletzt bei Release 189/190 in BEIDE Richtungen synchronisiert; dieser Task
hat sie nicht angefasst, und die unveränderten Visual-Snapshots der Live-Suite (38/38 ohne Regeneration)
belegen, dass keine Drift eingeführt wurde. Bekannte Design↔App-Unterschiede außerhalb des Profils sind
absichtsvoll dokumentiert: Haupt-Nav-`aria-selected` und Modus-Switch-Semantik sind in der APP stärker als
im Artefakt (Contract V3 „Design als Mindeststandard"), der Profil-Chart nutzt jetzt Token-Farben statt
der alten Chart.js-Hexwerte.

## Gates (Belege, §6)

1. **Testzahlen:** `npm test` 171/0 (Basis gehalten) · `npm run test:ui` **38/38** (Basis 31 → +7 durch
   `tests/preview/profile-v2-contract.spec.js`; KEINE Snapshot-Regeneration nötig) · `test:hmr` grün ·
   `npm run standalone` grün · `grep 'link rel="stylesheet"' lolcompanion_app.html` = **0**.
   Rust: `cargo test` **172/0/10** (168 → 172), `clippy --all-targets --all-features -D warnings` grün,
   `cargo fmt --check` grün.
2. **Overflow 1080×720 und 1568×1029:** als DAUERHAFTE Tests umgesetzt (profile-v2-contract, je Viewport
   `scrollWidth > clientWidth + 2` über Overview/Sidebar/Main/Karten/Detail/Board/Skill-Grid/`col-*` +
   Dokument) — beide grün.
3. **0 Konsolen-/Runtime-Fehler:** der Runtime-Failure-Collector der Live-Suite (`live-suite.fixture.js`)
   überwacht JEDEN Test — 38/38 ohne unerwartete Fehler (er fing während der Arbeit den
   Fixture-ORB-Fehler, der behoben wurde).
4. **Screenshot-Paare Design ↔ App** (Session-Scratchpad `…\fa7167d5…\scratchpad\`):
   `design-overview-top/cards` ↔ `app-overview-top/cards` (E/F/G) · `design-detail` ↔ `app-detail(-pd)`
   (B/C/D) · `design-collection` ↔ `app-collection` (A).
5. **Snapshots:** unverändert (Profil-Subviews sind nicht Teil der Visual-Snapshots; alle bestehenden
   Snapshots blieben stabil — kein `--update-snapshots` nötig).

## Neue A11y-Substanz (über das Artefakt hinaus, Contract V3/N2)

Axe (WCAG A/AA, inkl. 2.2) läuft jetzt auch über Overview+geöffnetes Detail+Sammlung. Zwei echte Funde
behoben: Details-Caret auf getönten Zeilen (neues Token `--accent2-strong`), Zero-Raritätszellen (Label
bleibt lesbar). Lightbox: Fokus auf „Schließen", Tab-Falle, ESC, Backdrop-Klick, Rückfokus.

## Reproduzieren / Rückbau

- Preview: `npm run dev` → `http://127.0.0.1:5173/?preview=dashboard` → Profil-Tab; Detail über Zeile 2
  (gameId 9_000_001); Sammlung über den dritten Subtab. Alle neuen Pfade sind fixture-gedeckt
  (`tools/preview/fixtures.js`: 8 Matches inkl. 2× Flex, Katalog, Ward-Gruppen, Chromas).
- Rückbau: ein Revert dieses Commits stellt v1 (Build 193 + 066b859) vollständig wieder her; die
  Storage-Keys wurden nicht verändert, `get_collection` bleibt ohne `catalog`-Argument abwärtskompatibel.

## Offene Punkte

- Profil-Icons: GEPRÜFT — CDragon `profile-icons.json` führt nur `{id, iconPath}`, Icon-Namen existieren
  in keiner v1-Pfad-Quelle (erst der LCU-Store-Katalog hätte sie) ⇒ bewusst ohne Titel (§9, Contract N6).
  Der iconPath wird seit dem Nachschlag-Commit als robuste Bildquelle genutzt (CDragon-„latest" deckt
  neue Icons, DDragon-Fallback bleibt); Karten zeigen Icon + `#id`-Tooltip.
- Fremdprofil-Ansicht bewusst auf v1-Stand (Design modelliert nur das eigene Profil, Contract V5).
- Proton-Drive-Sync ist weiterhin nur PAUSIERT (Repo liegt im Sync-Scope) — vor dem Fortsetzen Dauerlösung
  klären (siehe Session-Memory `sync-tool-git-corruption`).
