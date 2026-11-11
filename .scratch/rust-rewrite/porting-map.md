# Porting-Map — was wo liegt

Stand der Inventur: 2026-11-11, Commit `826fe93`. Zeilennummern sind Einstiegspunkte; prüfe sie
mit `grep -n`, bevor du dich darauf verlässt.

## 1. JS-Module (`ui/*.js`)

Ladereihenfolge: `ENTRYPOINTS` in `ui/storage.js:9-13`. Fenster: M = main, O = overlay, L = loadscreen.

| Datei | Zeilen | Fenster | Global | Zweck |
|---|---:|---|---|---|
| `storage.js` | 305 | M O L | `AppStorage` | Storage-Spiegel, Bootloader |
| `shared.js` | 1517 | M O L | `LolData` | Item-DB, Kontext, Gold-, Build-, Draft-Logik |
| `i18n.js` | 1253 | M O L | `I18N` | 1.020 Keys, 5 Sprachen |
| `theme.js` | 64 | M O | `Theme` | Animationen, Autoscale |
| `dom.js` | 263 | M O L | `el`, `imgEl`, `svgEl`, `stateCard` | DOM-Helfer, Formatierer |
| `overlay-control.js` | 57 | M O L | `OverlayControl` | Master-Schalter mit Revision |
| `overlay-cards.js` | 1179 | M | `OverlayCards` | Einstellungen › Overlay: 12 Karten, Hold-Keys |
| `augment-selection.js` | 299 | M O | `AugmentSelection` | Augment-Badges, Platten-Geometrie |
| `loading-view.js` | 359 | M | `LoadingView` | Ladephase im Live-Tab |
| `probuilds.js` | 211 | M | `renderProBuilds` | ProBuilds-Liste |
| `window-chrome.js` | 50 | M | `setupWindowChrome` | Titelleiste |
| `tab-router.js` | 265 | M | `switchTab`, `setMode` | Tabs, Modus, Routing |
| `live-matchup.js` | 160 | M | `LiveMatchup` | Lane-Matchup-Banner |
| `profile-view.js` | 2983 | M | Top-Level-Helfer | Profil, Match-Details, Pool, Collection |
| `minimap-geometry.js` | 211 | M O | `MinimapGeometry` | Welt → Minimap |
| `minimap-timers.js` | 326 | M O | `MinimapTimers` | Objektiv-Timer, Kalibrierung |
| `jungle-tracker.js` | 997 | M O | `JungleTracker` | Jungler-Status, Heatmap, Callouts |
| `main.js` | 6692 | M | viele | Controller des Hauptfensters |
| `trends.js` | 496 | M | `ChampionTrends` | Trends mit Chart.js |
| `onboarding.js` | 164 | M | – | Erststart-Dialog |
| `pet.js` | 1030 | M | `LoLPet` | Scuttler: Raster, A*, Füttern |
| `item-diff.js` | 294 | O | `ItemDiff` | Inventarwert 5v5 |
| `ward-counter.js` | 264 | O | `WardCounter` | Control-Ward-Zähler |
| `inhibitor-timers.js` | 145 | O | `InhibitorTimers` | Inhibitor-Respawn |
| `aram-heal-timers.js` | 210 | O | `AramHealTimers` | ARAM-Heilrelikte |
| `jungle-route.js` | 463 | O | `JungleRoute` | statische Jungle-Route |
| `overlay.js` | 1199 | O | `render…` | Overlay-Controller |
| `loadscreen.js` | 183 | L | – | Loadscreen-Spuren |
| `chart.umd.js` | 13 | M | `Chart` | vendored Chart.js |

Autoscale: Inline-Skript `ui/index.html:18-46`; `z = (w/1080)*0.4 + (h/720)*0.6`, `zoom = max(1, round(min(2, w/1080, z)*100)/100)`.

## 2. Pure Funktionen → `companion-core`

| Ziel-Modul | Funktionen (Datei:Zeile) |
|---|---|
| `context` | `normalize` shared.js:19 · `normalizeRole` :25 · `normalizeContext` :34 (Gegenstück: `src-tauri/src/game_context.rs`, Fixture `src-tauri/src/fixtures/mode-context.json`) |
| `items` | `normalizeItemData` :287 · `champById` :633 · `itemAvailability` :689 · `canPriceItem` :727 · `searchItems` :734 · `parseItemSet` :1166 · `matchItem` :1197 |
| `build` | `effectiveBuild` :853 · `remainingBuildTargets` :1090 · `cycleBuildTarget` :1112 · `componentDiscount` :1220 · `creditTree` :1235 · `nextTargets` :1248 · `netCost` :1273 · `componentGoldRows` :1286 |
| `draft` | `deriveBotDuo` :64 · `scopeMatchups` :79 · `matchupWinRates` :101 · `laneOpponents` :118 · `normalizeDraftIntel` :1357 · `trinketAdvice` :1396 · `wardTips` :1420 · `generateLevelPlan` :1442 · `gamePrediction` :1503 · `LiveMatchup.resolve` live-matchup.js:29 |
| `minimap` | `minimapRect` minimap-geometry.js:101 · `projectWorld` :131 · `resolveGeometry` :181 |
| `overlay::item_diff` | `ItemDiff.compute` item-diff.js:121 |
| `overlay::wards` | `WardCounter.update` ward-counter.js:108 |
| `overlay::inhibitors` | `model` inhibitor-timers.js:40 · `placement` :89 |
| `overlay::relics` | `model` aram-heal-timers.js:79 · `drawables` :146 |
| `overlay::timers` | `timerRowsData` minimap-timers.js:16 |
| `overlay::jungle_route` | `admitLive` jungle-route.js:82 · `validateResponse` :119 · `computePoints` :303 |
| `overlay::jungler` | `validateSnapshot` jungle-tracker.js:147 · `deriveJunglerStatus` :179 · `unseenFactor` :206 · `spreadFactor` :211 · `blobSpecs` :250 · `heatmapPlan` :377 |
| `overlay::augments` | `badgeLayout`, `cardAnchor` augment-selection.js |
| `overlay::panels` | `clampPanelPos` shared.js:917 · `holdConfigFor` :928 |
| `profile` | `fmtCompact` profile-view.js:335 · `statsWinrate` :1663 · `championSummaryFromMatches` :1796 · `seedRankHistoryFromRanked` :2216 · `matchBadges` :2288 · `profileRecap` main.js:874 |
| `trends` | `normalizeContext` trends.js:95 · `sameContext` :115 |
| `pet` | `buildGrid` pet.js:236 · `astar` :264 · `offDuration` :683 |

## 3. Netzaufrufe aus dem JS

Einziger `fetch(`: `LolData.fetchJson` in `ui/shared.js:181` (10 s Timeout, 3 Versuche, `Retry-After`).

- `https://ddragon.leagueoflegends.com/api/versions.json` (shared.js:222)
- `…/cdn/<version>/data/<locale>/item.json` (:360), `championFull.json`, `runesReforged.json`, `summoner.json` (:506-508)
- `https://raw.communitydragon.org/<patch>/plugins/rcp-be-lol-game-data/global/default/v1/items.json` und `…/game/items.cdtb.bin.json` (:266-267)

Bilder laufen als `<img src>` gegen ddragon, raw.communitydragon und blitz-cdn (URL-Bauer: shared.js:403-683, profile-view.js:294-325, 2378).

## 4. Tests

### Node (`ui/tests/*.test.mjs`) — Art: P = pur, D = DOM (jsdom), C = Vertrag über Quelltext

| Datei | Fälle | Art | Modul |
|---|---:|---|---|
| `shared.test.mjs` | 87 | P | shared.js |
| `draft-intel.test.mjs` | 36 | P | shared.js (Draft) |
| `level-plan.test.mjs` | 13 | P | shared.js |
| `live-matchup.test.mjs` | 11 | P | live-matchup.js |
| `minimap-geometry.test.mjs` | 18 | P | minimap-geometry.js |
| `augment-badge-layout.test.mjs` | 7 | P | augment-selection.js |
| `overlay-control.test.mjs` | 9 | P | overlay-control.js |
| `storage.test.mjs` | 11 | P | storage.js |
| `lp-history.test.mjs` | 13 | P | profile-view.js |
| `trends.test.mjs` | 11 | P | trends.js |
| `live-suite-fixture.test.mjs` | 3 | P | tests/preview/live-suite.fixture.js |
| `item-diff.test.mjs` | 38 | P+D | item-diff.js |
| `ward-counter.test.mjs` | 45 | P+D | ward-counter.js |
| `inhibitor-timers.test.mjs` | 21 | P+D | inhibitor-timers.js |
| `aram-heal-timers.test.mjs` | 12 | P+D | aram-heal-timers.js |
| `jungle-tracker.test.mjs` | 46 | P+D | jungle-tracker.js |
| `jungle-route.test.mjs` | 48 | D+P | jungle-route.js |
| `minimap-timers.test.mjs` | 12 | D | minimap-timers.js |
| `augment-selection.test.mjs` | 36 | D | augment-selection.js, overlay-control.js |
| `augment-source.test.mjs` | 8 | D | augment-selection.js, main.js |
| `overlay-cards.test.mjs` | 34 | D | overlay-cards.js |
| `overlay-skills.test.mjs` | 1 | D | overlay.js |
| `overlay-w2-integration.test.mjs` | 16 | D | overlay.html + W2-Module |
| `overlay-w3-integration.test.mjs` | 15 | D | overlay.html + W3-Module |
| `overlay-w2-contracts.test.mjs` | 9 | C+D | overlay.html, shared.js, i18n.js |
| `loadscreen.test.mjs` | 9 | D | loadscreen.js |
| `dom.test.mjs` | 4 | D | dom.js |
| `game-config.test.mjs` | 7 | D | main.js |
| `onboarding.test.mjs` | 8 | D | onboarding.js |
| `pet-bond.test.mjs` | 25 | D | pet.js |
| `pet-curiosity.test.mjs` | 6 | D | pet.js |
| `profile-data.test.mjs` | 13 | D | profile-view.js |
| `settings-previews.test.mjs` | 10 | D+C | overlay-cards.js |
| `released-interactions.test.mjs` | 6 | D+C | index.html, alle main-Skripte |
| `customize.test.mjs` | 2 | P/C | main.js |
| `feature-regressions.test.mjs` | 34 | C | index.html, main.js, i18n.js, tokens.css |
| `theme-tokens.test.mjs` | 6 | C | tokens.css, themes.css, style.css |

Fixtures: `ui/tests/fixtures/items-16.18.1.json`, `src-tauri/src/fixtures/mode-context.json`.

### Playwright (`tests/preview/*.spec.js`)

| Spec | Deckt | Screenshots | axe |
|---|---|:---:|:---:|
| `preview.spec.js` (925 Z.) | Kern: Tabs, Settings, Builds, Fixtures, Augment-Badges | ja | – |
| `champ-detail.spec.js` | Champs-Seite, Runen, Auto-Import, ProBuilds, Draft-Board | ja | ja |
| `settings-previews.spec.js` | Settings-Grafiken, Disclosures, Suche, Hold | ja | ja |
| `interaction-contract.spec.js` | jedes interaktive Element gegen `interaction-manifest.js` | – | ja |
| `profile-v2-contract.spec.js` | Profil v2, 100-Spiele-Fenster, Collection | – | ja |
| `pet-bond.spec.js` | Scuttler füttern, Bond | – | ja |
| `profile-repair.spec.js` | Profilkarten, Scrollen | – | – |
| `context-repair.spec.js` | Race-Guards bei Champion-/Modus-Wechsel | – | – |
| `augment-source.spec.js` | Augment-Herkunft, Farben | – | – |
| `fullscreen-card.spec.js` | Vollbild-Karte, 3 Config-Buttons | – | – |
| `responsive.spec.js` | Viewports für Hauptfenster, Overlay, Loadscreen | – | – |
| `runtime-contract.spec.js` | jeder `invoke`/`listen` ist im Mock abgedeckt | – | – |
| `versions.spec.js` | Versionsanzeige | – | – |
| `tauri-config.spec.js` | CSP, HMR | – | – |
| `boundaries.spec.js` | `ui/` referenziert keine Preview-Dateien | – | – |
| `overlay-control.spec.js` | Master-Schalter über alle Flächen | – | – |
| `overlay-w2.spec.js` | Item-Diff, Wards, Inhibitoren, Relikte | – | – |
| `jungle-route.spec.js` | Route, TTL, Persistenz | – | – |
| `jungle-pulse.spec.js` | MIA-Puls, reduced motion | – | – |
| `minimap-timers.spec.js` | manuelle Timer, Kalibrierung | – | – |

Bekannt rot auf `main` (CHANGELOG.md:10,19): `profile-repair.spec.js:46`, `jungle-pulse.spec.js:57`,
`preview.spec.js:621`, `pet-bond.spec.js:92`. Maßgeblich für diese VM ist `baseline.md`.

### Mock-Schicht

| Datei | Inhalt |
|---|---|
| `tools/preview/fixtures.js` (1571 Z.) | `window.__LOLCOMPANION_PREVIEW_FIXTURES__`: rund 33 Szenarien mit Events, Storage-Seeds, Profil-, Match-, Tracker-Payloads |
| `tools/preview/mock-bootstrap.js` (778 Z.) | `window.__TAURI__` + `window.previewRuntime`; rund 54 Commands (`:368-695`); fängt `fetch` für DDragon ab (`/tests/fixtures/items-preview-16.18.1.json`); `?preview=<szenario>` |
| `tools/standalone/backend.js` (656 Z.) | Mock für die Single-File-HTML; rund 37 Commands; 1-s-Simulation |

## 5. CSS und i18n

CSS (6.634 Zeilen): `style.css` 3948 · `terminal.css` 735 · `profile.css` 655 · `draft.css` 293 ·
`tokens.css` 229 · `item-diff.css` 219 · `overlay-cards.css` 168 · `settings.css` 163 ·
`jungle-route.css` 127 · `variants.css` 89 · `jungle-tracker.css` 71 · `loading-view.css` 39 · `themes.css` 28.

Token-Gruppen in `tokens.css`: Flächen (`--bg`, `--card`), Linien (`--line`), Text (`--text`, `--muted`),
Akzent (`--accent`), Semantik (`--ok`, `--warn`, `--danger`, `--gold`), Tier-Skala (`--tier-s`…),
Radien (`--r-sm`…), Abstände (`--s-1`…`--s-6`), Schrift (`--font-sans`, `--font-mono`, `--fs-xs`…),
Bewegung (`--dur-micro`, `--ease-out`), Zustände (`--state-success`, `--state-warning`, `--state-danger`, `--state-stale`, `--state-heuristic`).

i18n (`ui/i18n.js`): Sprachen `en`, `de`, `es`, `ko`, dazu `fr` als Easter-Egg. `I18N.t(key)` (:38-44):
fehlender Key → der Key selbst; `fr` → `baguettify(en)` (jedes Wort wird „Baguette"); sonst `lang` → `en` → Key.

## 6. Hauptfenster-Baum (`ui/index.html`)

```text
body
├─ #window-titlebar (#patch-pill, #window-minimize, #window-maximize, #window-close)
├─ #app-loading-screen
├─ .app-shell
│  ├─ nav#tabs-nav [role=tablist]: live | recs | builds | profile | settings
│  └─ .app-content
│     ├─ header.app-topbar: #champ, #champ-vs, #banner-matchup, #phase, #mode-control (#mode-alt-toggle, #mode-alt-options),
│     │    #customize-btn, #badge-lcu, #badge-live, #update-badge, #overlay-hint-badge
│     └─ main#main
│        ├─ #tab-live
│        │  ├─ #live-loading · #jungle-live-card (#jungle-live-chip, #jungle-live-body)
│        │  ├─ #live-draft: #draft-pick-card, #draft-their-team, #draft-my-team, #draft-bans, #draft-spells,
│        │  │    #sec-pick-advisor (#pick-advisor-list), #draft-lane, #draft-enemies, #draft-comp
│        │  │    (#draft-comp-warnings, #draft-prediction, #draft-traits), #draft-trinket, #draft-level-plan, #sec-lobby-scout
│        │  ├─ #live-rec: #live-runes-card, #live-skills-card, #live-matchups, #live-card (#next-row, #next-components, #next-then),
│        │  │    #live-spells-card, #live-power-card, #live-mayhem
│        │  └─ #live-empty
│        ├─ #tab-recs
│        │  ├─ .champs-left: #rec-champ, #rec-tier, #pos-tabs, #quick-pick, #champion-overview-panel (#ov-tiers-host, #ov-mayhem-host)
│        │  └─ .champs-right: #rec-champion-head, nav#champion-detail-tabs, #rec-content
│        │       (#champion-build-panel: #rec-variants-sec, #rec-spells, #rec-starter, #rec-completed, #sec-runes, #rec-skills,
│        │        #rec-probuilds, #sec-matchups · #champion-trends-panel)
│        ├─ #tab-builds: .builds-head, #build-empty, #build-manager (#build-list, #build-input, #item-search, #search-results, #builds-probuilds-card)
│        ├─ #tab-settings: #settings-search, nav#settings-subtabs, #subtab-overlay (#overlay-cards-host),
│        │    #subtab-appear (#anim-toggle, #autoscale-toggle), #subtab-app (#rec-region, #ui-lang, #check-game-config,
│        │    #apply-borderless, #restore-config, #settings-export, #settings-import, #about-version, #log, #layout-reset)
│        └─ #tab-profile: #profile-body (Sub-Tabs overview | pool | collection, gebaut in profile-view.js:2246-2250)
├─ #dashboard-toast · #customize-drawer (#drawer-widgets) · aside#deep-dive-drawer · #fullscreen-warning-modal
```

## 7. Overlay-Panels (`ui/overlay.html:321-339`)

| Panel | Art | Inhalt | Modell (Abschnitt 2) |
|---|---|---|---|
| `#panel` | DOM | Gold bis Ziel-Item, Komponenten | `build` |
| `#skills` | DOM | Skill-Reihenfolge | – |
| `#itemdiff` | DOM | Inventarwert 5v5 | `overlay::item_diff` |
| `#wards` | DOM | Control-Ward-Rückgänge | `overlay::wards` |
| `#timers` | DOM | Objektive, Tode, Inhibitoren | `overlay::timers` |
| `#jungler` | DOM | Jungler-Status | `overlay::jungler` |
| `#jungle-route` | DOM | Camp-Reihenfolge | `overlay::jungle_route` |
| `#jungle-route-minimap` | SVG | Pfad und Schritte auf der Minimap | `overlay::jungle_route` |
| `#minimap-timers` | DOM | manuelle Camp-Timer | `overlay::timers` |
| `#inhibitor-timers` | DOM | Inhibitor-Countdowns auf der Minimap | `overlay::inhibitors` |
| `#aram-heal-timers` | DOM | Relikt-Countdowns | `overlay::relics` |
| `#jungler-heatmap` | Canvas | Wahrscheinlichkeits-Heatmap, 350 ms Fade, 30 Hz | `overlay::jungler` |
| `#minimap-tool` | DOM | Kalibrierwerkzeug | `minimap` |
| `#augment-badges` | DOM | Tier-Platten über den Augment-Karten | `overlay::augments` |

## 8. Overlay-Fenstermechanik (heute, in Tauri)

- **Overlay** deckt den ganzen Monitor, auf dem League läuft (`overlay_window.rs:48-102`,
  `win_overlay::league_monitor_rect` win_overlay.rs:572). **Loadscreen** deckt nur das Client-Rect
  des Spiels und folgt ihm (`loadscreen_manager.rs:1635-1660`, `win_overlay.rs:196-229, 541-562`).
- Ex-Styles: `WS_EX_TOOLWINDOW` von Hand, nach jeder Fensteränderung neu (`win_overlay.rs:315-339`);
  `WS_EX_NOACTIVATE` über `focusable: false`; `WS_EX_TRANSPARENT` + `WS_EX_LAYERED` über
  `set_ignore_cursor_events(true)`; Topmost über `SetWindowPos(HWND_TOPMOST, …NOACTIVATE)` (`win_overlay.rs:125-131`).
- Move-Mode (`main.rs:168-185`, `overlay_window.rs:147-155`): focusable an, Click-through aus, danach Hardening neu.
- Sichtbarkeit: `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` (`win_overlay.rs:625-638`); League im
  Vordergrund und `in_game` → zeigen (`:410-435`); sonst verstecken, außer Move-Mode oder Vorschau
  (`:440-473`). Rückfall: 1-s-Poll `reassert_and_check` (`:582-592`).
- Exklusives Vollbild: Spiel-Rect deckt den Monitor (2 px Toleranz) und `SHQueryUserNotificationState`
  meldet `QUNS_RUNNING_D3D_FULL_SCREEN`, oder das Overlay liegt in der Z-Order unter League
  (`win_overlay.rs:249-278, 478-514`) → Event `overlay-hint`.
- Tray (`main.rs:741-761`): Linksklick zeigt das Hauptfenster; Menü „Anzeigen", „Beenden".
  Schließen des Hauptfensters beendet die App (`main.rs:765-774`).
- Bridge zum C++-Prototyp (`native_overlay_bridge.rs`): Pipe `\\.\pipe\LoLCompanion.NativeOverlay.<SID>`,
  SDDL `D:P(A;;GRGW;;;<SID>)` (:335), nur ausgehend, JSON Lines, 64 KiB je Frame, 250 ms Takt,
  Client-PID muss der League-Prozess sein (:369-373). Einzige Nachricht `snapshot` mit
  `overlayControl`, `augmentSelection`, `minimapFrame` (bis 32 Marker).

## 9. Backend-Fakten

- Größte Dateien: `recommendations.rs` 5798 · `augment_overlay.rs` 3216 · `match_history.rs` 3039 ·
  `game_watcher.rs` 2774 · `loadscreen_manager.rs` 2461 · `live_client.rs` 2008 · `relic_tracker.rs` 1855 ·
  `jungle_vision.rs` 1830 · `jungle_tracker.rs` 1816 · `storage.rs` 1476 · `lcu_client.rs` 1401.
- Windows-Gating: `main.rs` deklariert alle 34 Module ungegatet; nur `lib.rs:3` gatet `augment_capture`.
  Der Bin-Crate baut deshalb nur für Windows-Targets.
- HTTP-Clients: `local_http.rs:17` (2 s, `danger_accept_invalid_certs`, nur 127.0.0.1) ·
  `recommendations.rs:176` (12 s) · `data_dragon.rs:38` (10 s) · `augment_catalog.rs:165` (10 s, keine Redirects) ·
  `augment_provider.rs:228` (12 s, Redirect nur auf `data.v2.iesdev.com`) · `jungle_tracker.rs:862` (8 s/3 s) ·
  `mayhem.rs:365` (20 s). Zweite Stelle mit `danger_accept_invalid_certs`: LCU-WebSocket `lcu_client.rs:480`.
- Blockierendes Datei-I/O in async: `game_config.rs:381`, `mayhem.rs:149` (über `:213`), `recommendations.rs:144`.
- `partial_cmp().unwrap()`: `recommendations.rs:2955, 2993, 2996, 2998, 3661, 3663, 3666`.
- 19 `#[ignore]`-Tests brauchen Netz zu Live-Providern (`recommendations.rs:4654-5191`, `mayhem.rs:608`,
  `augment_provider.rs:644-654`, `mobalytics_direct.rs:867`, `season_archive.rs:370`).
- Logging: `main.rs:479-551`, Tagesrotation, 5 Dateien, `%LOCALAPPDATA%\dev.miche.lolcompanion\logs`.
- Datenordner: `%APPDATA%\dev.miche.lolcompanion` (`settings.json`, `state.sqlite3`, `rec_cache.json`, `mayhem_tiers.json`).
- Offenes TODO: `local_http.rs:18` (Riot-Root-Zertifikat pinnen). Bleibt offen.
