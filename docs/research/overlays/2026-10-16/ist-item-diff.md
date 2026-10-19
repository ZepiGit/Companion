# Companion-Ist — Feature 3: `item-diff`

Stand: 2026-10-16. Read-only-Analyse des aktuellen Arbeitsbaums; keine Implementierung, keine Tests ausgeführt. Auftrag: vorhandenes `#itemdiff` durch die Blitz-artige Teamansicht mit Gold links/rechts, Differenz, Kills und Spieler-Itemleisten ersetzen. Grundlage/Template: `docs/research/overlays/2026-10-16/BRIEF-IST.md:1-23`, `docs/research/overlays/2026-10-16/README.md:72-83`.

**Kennzeichnung:** „Beobachtung“ beschreibt gelesenen Bestand; „Vorschlag“ ist die Ticket-Synthese, kein bereits bestehender Vertrag. Unbewiesenes Fremd-App-Verhalten bleibt offen. Alle Pfade sind relativ zur Repo-Wurzel, außer ausdrücklich genannten RE-Quellen.

## 1. Ist-Stand bestätigt

- **Beobachtung:** `#itemdiff` existiert als verstecktes `.opanel`; es ist kein Spieler-Scoreboard (`ui/overlay.html:329-333`). `renderItemValue()` zeichnet Titel und genau drei Textzeilen: eigenes Team, Gegner, Delta; weder Kills noch Item-Icons/Spielerzeilen (`ui/overlay.js:630-668`).
- **Beobachtung:** Der vorhandene Goldwert entsteht **im Rust-Parser**, nicht in `LolData`: je Spieler `Σ(items[].price * items[].count)`; Preis-Fallback 0, Count-Fallback 1. Nur diese Summe erreicht `players[].itemGold` (`src-tauri/src/live_client.rs:567-583`). Der Renderer summiert `itemGold` nach Vergleich mit dem eigenen Team (`ui/overlay.js:640-645`).
- **Beobachtung:** Die Semantik ist getragenes Itemgold, nicht `activePlayer.currentGold` und nicht verdienter Team-Gesamtgoldwert. `currentGold` wird separat als `gold` emittiert (`src-tauri/src/live_client.rs:102-103,208-219`); der Itemdiff-Renderer liest es nicht (`ui/overlay.js:630-668`).
- **Abweichung von älteren Beschreibungen:** `TIMER_MODES` enthält tatsächlich `CLASSIC`, `ARAM`, **`KIWI`**; `renderItemValue()` benutzt diese Menge. Der Kommentar „Rift + ARAM“ und die Beschreibung in `settings.itemdiffDesc` bilden diese dritte technische Mode nicht ausdrücklich ab (`ui/overlay.js:380-387,634`; `ui/i18n.js:623`).
- **Beobachtung:** Neuer Live-Code liegt in `live_client.rs`. `game_watcher::run()` startet dessen Poller, definiert aber nur den Backoff, nicht die Payload-Serialisierung (`src-tauri/src/game_watcher.rs:28,819-830,1793-1798`; `src-tauri/src/live_client.rs:197-231`).
- **Per flash-scout bestätigt:** `FindItemWardTests` hat die Suche abgeschlossen: keine Tests der DOMausgabe von `renderItemValue/#itemdiff/.ivrow` oder der Gold-Differenzberechnung in `ui/tests/*.test.mjs`/`tests/preview/*.spec.js`; vorhanden sind Toggle-/SVG-/Holdtests (`ui/tests/settings-previews.test.mjs:9,39-68`; `ui/tests/shared.test.mjs:410-414`; `tests/preview/settings-previews.spec.js:6,93-105`). `livePayload` fehlt `team/players`, daher scheitert dessen normales Itemdiff am Gate (`tools/preview/fixtures.js:51-70`; `ui/overlay.js:634`). Der Scout bestätigte auch fehlende Wardcounter in Overlay/Shared/Liveparser/Test-/Mockpfaden. Fundstellen wurden zusätzlich direkt gelesen; keine Behauptung einer Laufzeitprüfung.
- Der vorhandene Graph nennt `poll_live_client → player_summary` und `renderAllPanels → renderItemValue`; seine älteren Zeilenorte werden **nicht** als heutige Belege verwendet (`graphify-out/GRAPH_REPORT.md:1-10`; heutige Belege `src-tauri/src/live_client.rs:166-168`, `ui/overlay.js:673-677`).

## 2. Betroffene Dateien, Datenpfad und Verträge

### 2.1 Quelle → Rust → JS: tatsächlicher Payload-Shape

**Kein Rust-`LiveSnapshot`-/`LivePlayer`-Struct im aktuellen Pfad:** HTTP wird als `serde_json::Value` gelesen, `players` ist `Vec<Value>`, und `app.emit("live", json!(...))` baut den Vertrag dynamisch. Die benannte Gegenstelle ist das dokumentierende TS-Interface `ActiveLiveSnapshot` (`src-tauri/src/live_client.rs:5,29-31,166-168,197-231`; `ui/tauri-types.d.ts:252-278`).

```text
GET https://127.0.0.1:2999/liveclientdata/allgamedata
  activePlayer.currentGold                      → live.gold
  activePlayer.{riotId,riotIdGameName,summonerName}
    + passende allPlayers-Identität             → eigener Spieler (nur intern)
  eigener allPlayers[].items[].itemID           → live.items: number[]
  eigener allPlayers[].items[].{itemID,count}   → live.inventory: {id,count}[]
  eigener allPlayers[].team                    → live.team: string
  eigener allPlayers[].position                → live.position / live.role, Rift-normalisiert
  allPlayers[]                                 → live.players[] (siehe unten)
  events.Events[]                              → eingeschränkte live.events[]
```

Belege: URL `src-tauri/src/live_client.rs:262`; aktive Identität `:402-423`; Inventar `:109-129`; Team/Rolle `:135-150`; Emission `:197-231`.

| Eingabefeld | Rust-Verarbeitung | Aktuelles JS-/TS-Feld | Verlust / fehlendes Feld für Feature 3 |
|---|---|---|---|
| `allPlayers[].championName` | String oder `""` | `players[].champion: string` | Keine numerische Champion-ID je Spieler; Championname allein ist keine eindeutige Spieleridentität. |
| `.team` | String oder `""` | `players[].team: string` | Eigener Teamstring am Payload vorhanden; Renderer behandelt derzeit jedes andere Team als Gegner. |
| `.position` | nur `mode == "RIFT"`, via `game_context::role` | `position: RiftRole | null` | Kein Beleg einer gewünschten Blitz-Sortierung; in ARAM/Mayhem keine Lane. |
| `.level`, `.respawnTimer` | integer/float, Default 0 | `level`, `respawn` | Muss wegen Timer-/Compare-Konsumenten erhalten bleiben. |
| `.items[].price`, `.count` | `as_i64`, Summe; Default 0 / 1 | `itemGold: number` | Einzelpreise/Counts je Mitspieler verschwinden nach Summierung. |
| `.items[].itemID`, `.slot` | **nicht** in `player_summary` übernommen | kein Spielerinventar | Itemleisten unmöglich; Slotfeld geht auch im eigenen Inventar verloren. |
| `.scores.kills` | nicht übernommen | kein `players[].kills` | Teamkills/Spielerkills fehlen. Kein Killwert aus `live.gold` oder Fixtures ableiten. |
| `.riotId`, `.riotIdGameName`, `.summonerName` | nur Auswahl des eigenen Spielers / Event-Killerauflösung | keine Namen/ID je `players[]` | Stabile Zuordnung, Name/Tooltip und Zustand pro Spieler fehlen. |
| `.scores.wardScore` | nicht übernommen | keines | Auch für das parallel geplante Wardfeature fehlt dieses Feld; es ist nicht automatisch eine Ward-Anzahl. |

Belege für sämtliche aktuellen Spielerfelder und ihre Defaults: `src-tauri/src/live_client.rs:567-583`; TS-Gegenstück `ui/tauri-types.d.ts:270-275`. Die Identitätsnutzung erfolgt in `src-tauri/src/live_client.rs:267-284,402-423`, nicht im exportierten Spielerobjekt. Die Tabelle behauptet **nicht**, dass jeder Client fehlende Kandidatenfelder tatsächlich liefert; dafür fehlt hier ein reales vollständiges API-Sample.

Aktuelle emittierte Form, schematisch (Typen, keine angeblich beobachteten Spielwerte):

```ts
// Rust-Gegenstelle: json! in poll_live_client, keine dedizierte Rust-Struct.
type ExistingLive = {
  inGame: true;
  gameTime: number; gameMode: string; mode: string;
  queueId: number | null; mapId: number | null; gameId: number | null;
  gamePatch: string | null; modeVariant: string | null; contextGeneration: number;
  sessionKey: string; championId: number | null;
  role: string | null; position: string | null;
  gold: number; champion: string; items: number[];
  inventory: Array<{ id: number; count: number }>;
  team: string;
  players: Array<{ champion: string; team: string; position: string | null;
    level: number; respawn: number; itemGold: number }>;
  events: Array<{ id: number | null; name: string; time: number;
    dragon: string; inhib: string; killerTeam: "ORDER" | "CHAOS" | null }>;
  abilities: { Q: number; W: number; E: number; R: number; level: number };
  timerHistoryComplete: boolean; observedAtUnixMs: number | null;
  mapTerrain: string | null; hud: object | null; evidenceBinding: object | null;
} | { inGame: false };
```

Quelle und Detailtypen: `src-tauri/src/live_client.rs:197-231,254`; `ui/tauri-types.d.ts:252-278`. Das TS-Interface erbt Kontextfelder; für Implementierung dessen `RuntimeGameContext` weiterverwenden, nicht obige Kurzform als neue parallele Definition einführen.

**Events:** `minimap_events()` akzeptiert ausschließlich `DragonKill`, `BaronKill`, `InhibKilled`, maximal 10.000 Eingabeeinträge und gültige Startzeiten. `GameStart` wird nur für Vollständigkeit geprüft. Kein Ward-/ChampionKill-/Itemkaufevent erreicht diesen Stream (`src-tauri/src/live_client.rs:286-330`). Für Teamkills ist eine ausdrücklich geparste Scorequelle nötig, nicht ein Zählen der gefilterten Events.

**Takt / Grenzen:** Erfolgreiche Partie: nach Antwort/Verarbeitung 1 s Sleep, daher kein präziser 1-Hz-Echtzeitvertrag; Leerlauf 1–5 s Backoff. Nichtpositive Spielzeit: 250 ms Sleep und kein aktiver Live-Payload. Fehler nach bereits aktivem Spiel: `{inGame:false}` (`src-tauri/src/game_watcher.rs:819-830`; `src-tauri/src/live_client.rs:35-48,234-259`).

### 2.2 Rendering, Datenbank, Lifecycle

- `fmtGold`, `ivRow`, `lastItemValueSig`, `renderItemValue`: `ui/overlay.js:614-668`. Signatur derzeit nur `ally|enemy`; gleiche Summen verhindern Neubau. Ein neuer Scoreboardrenderer muss Kills, Items, Identität und Sprache berücksichtigen, auch wenn Teamgold unverändert bleibt.
- Gates: Masterfreigabe, `inGame`, `getItemDiffEnabled`, technische Mode und `team`; bei beiden Teamsumme 0 wird komplett ausgeblendet. Kein gesondertes Timeout im Itemdiff-Renderer (`ui/overlay.js:630-654`). „0“ und „unbekannter Preis“ sind aktuell nicht unterscheidbar (`src-tauri/src/live_client.rs:568-575`).
- Dispatcher/Listener: `renderAllPanels` `ui/overlay.js:673-680`; `live` speichert `lastLive`, rendert bei verborgenem Dokument nicht `:682-702`; `visibilitychange` holt nach `:706-708`; Storage `itemdiff_v1` rendert sofort `:710-716`; Masterwechsel `:879-895`.
- Sprache: `onI18nApply()` invalidiert/rendert derzeit **nur Augmentbadges**, nicht Itemdiff (`ui/overlay.js:841-844`). Die derzeit hartcodierte Zeile `"Team"` steht in `:664`; neue Darstellung muss vollständig über i18n gehen (`CLAUDE.md:172-174`).
- `LolData.normalizeItemData()` speichert Data-Dragon-`gold.total`, Name, `image`, `from`, Tags, Locale und Assetversion; Item-Download in `load()`, Icons via `iconUrl` / `itemIconUrl` (`ui/shared.js:293-335,337-398,404-435`). Das ist vorhandene Infrastruktur für Icon-/Namensauflösung, **nicht** die bisherige Itemdiff-Preisquelle. `netCost()` ist Shop-Komponentenrabatt, kein Teamgoldalgorithmus (`ui/shared.js:1312-1329`).
- Startup/Retry ruft aktuell nach geladenen Items nur `render(lastLive)` des Itemfortschrittspanels auf (`ui/overlay.js:26,687-695`). Für neue Itemicons muss derselbe Datenabschluss auch das neue Modul aktualisieren, ohne einen zweiten CDN-Poller einzuführen.

### 2.3 Settings, Panelposition, Hotkeys und Commands

| Bereich | Bestehender Vertrag / Fundstelle |
|---|---|
| Modultoggle | `itemdiff_v1`, Default AN; `getItemDiffEnabled` / `setItemDiffEnabled`, `ui/shared.js:1034-1040`; Checkboxhandler `ui/main.js:6597-6604`. |
| UI-Schalter/Vorschau | `#itemdiff-toggle` + Inline-SVG/Caption, `ui/index.html:854-879`. Vorschau zeigt noch drei Textzeilen. |
| i18n | `overlay.panel.itemdiff`, `settings.itemdiff`, `settings.itemdiffDesc`, `settings.preview.itemdiff`, `settings.preview.team`, `banner.enemy`; `ui/i18n.js:589,622-623,646`, Markup `ui/index.html:868-877`. Vorhandene Einträge führen en/de/es/ko; neue sichtbare Labels in allen vier Sprachen, fr bleibt Repo-Easter-Egg (`CLAUDE.md:172-174`). |
| Registrierung | `LolData.OVERLAY_PANELS`, Eintrag `itemdiff` in `ui/shared.js:947-954`; ID entspricht DOM-ID. |
| Position | **Nicht `OverlayPos`!** `overlayPanelPos_v1: {[panelId]:{x:number,y:number}}` in SQLite/AppStorage; lesen/sichern/Clamp/Drag `ui/overlay.js:45-141`. Defaultanker itemdiff `{fx:62/1920,fy:168/1080}` `:69-75`. |
| Historisches `OverlayPos` | `x_px/y_px` nur Legacy-Deserialisierung, keine aktuellen Panelkoordinaten. Master-/Loadscreenflags bleiben dort; `src-tauri/src/settings.rs:11-32`. |
| Hold | `overlayHold_v1: {[panelId]:{mode:"always"|"hold",key:string}}`; fehlend ⇒ hold/Tab. `ui/shared.js:968-1007`. `data-holdhidden` ist zusätzliche Ebene neben Renderer-`hidden`; `ui/overlay.js:145-179`, `ui/overlay.html:21-29`. |
| Move | Alle registrierten Panels erhalten Drag/Placeholder; `ui/overlay.js:108-141,186-215`. CSS explizit `#itemdiff` einbezogen (`ui/overlay.html:44,78-85`). |
| Globale Keys | `set_monitored_keys({keys:string[]})`, `global-key:{key,down}`; 30 ms bei Partie+Tasten, sonst 250 ms. Read-only `GetAsyncKeyState`; `src-tauri/src/hold_keys.rs:19-24,84-90,109-123,151-174`. Hauptfenster vereinigt Hold-/Buildhotkeys `ui/main.js:6633-6642,6657-6710`. |
| Move-/Previewcommand | `set_overlay_move_mode({enable})` → `move-mode:{on}`, `preview_overlay({show})`; Definition `src-tauri/src/main.rs:48-88`, Registrierung `:436-438`. Für den Austausch des Panels kein neuer Tauri-Command nötig. |
| Master | `overlay-control:{enabled,revision}`, Runtime `AppState.overlay_control`; `src-tauri/src/state.rs:32-44,158-161`; bestehender Overlaykonsument `ui/overlay.js:879-895`. |
| AppStorage-Fanout | `storage_set` → `app-storage-changed`; `src-tauri/src/storage.rs:690-706`, Registrierung `src-tauri/src/main.rs:485-487`; Frontend synchronisiert und dispatcht Changes (`ui/storage.js:179-199,213-221`). |

CSS des alten Panels: `.ivrow/.iv-val/.ally/.enemy/.diff` in `ui/overlay.html:186-211`; gemeinsame Platte `.opanel` `:60-72`. Eine Erweiterung muss diese alten drei-Zeilen-Regeln sauber ersetzen statt weitere CSS-Overrides anzuhängen.

**i18n-Ticketvorschlag (noch keine Istkeys):** Für neue sichtbare/Screenreaderlabels nach Semantikentscheidung `overlay.itemdiff.kills`, `overlay.itemdiff.itemValue`, `overlay.itemdiff.difference`, `overlay.itemdiff.unknown` sowie ein eindeutiges eigenes Teamlabel vorsehen oder passende existierende Keys nach erneuter Suche wiederverwenden. Jedes neue Label en/de/es/ko; Titel/Settings-/Vorschaubezeichnungen oben bleiben stabil. Exakte Texte für Gold und unbekannte Werte erst nach der Goldquellenentscheidung fixieren (`CLAUDE.md:172-178`).

### 2.4 Gemeinsamer Erweiterungsvertrag mit Feature 8 — Vorschlag, noch kein Ist

Ein **gemeinsames Payload-Ticket** sollte die Spielerzusammenfassung erweitern, nicht zwei konkurrierende Parser:

- Vorhandene Felder `champion/team/position/level/respawn/itemGold` erhalten (Timer/Compare lesen sie: `ui/minimap-timers.js:60-63`, `ui/live-matchup.js:33-79`).
- Pro Spieler eine eindeutige belegte Identität (bevorzugt volle `riotId`) und getrennte Anzeigenamen; Namen ohne Tag nicht blind als eindeutigen Schlüssel behandeln (bisheriger eigener Identitätsabgleich: `src-tauri/src/live_client.rs:402-423`). Fehlende/mehrdeutige Identität darf keine falsche Zusammenführung auslösen.
- Pro Spieler `items` mit mindestens ID, Count, Slot und API-Preis sowie `kills` aus der tatsächlich belegten Scorequelle. **Vorgeschlagene normalisierte Namen:** `items:[{id,count,slot,price}]`, `riotId`, `riotIdGameName`, `summonerName`, `kills`. Verfügbarkeit/Nullsemantik muss der Orchestrator vor Ticketfreigabe festlegen; 0 nicht als erfundener Beweis verwenden.
- Nullable `wardScore` höchstens als separates Scorefeld, nicht als Ersatz der Control-Ward-Inventardaten. Siehe Schwesteranalyse `ist-wards.md`, Abschnitt 2.
- Top-Level-`items`/`inventory` behalten; sie sind das eigene Kaufzielinventar (`src-tauri/src/live_client.rs:109-129,217-219`), keine Rosterliste.

## 3. Tests, Fixtures, Preview und Manifest

| Bestand | Tatsächliche Abdeckung / notwendige Ergänzung |
|---|---|
| Rust | `player_summary_carries_position_and_sums_item_gold` beweist `300*1+400*2=1100`; Non-Rift-Lanes bleiben null (`src-tauri/src/live_client.rs:628-651`). Erweitern um Spielerinventar/Identität/Kills, fehlende Felder und unveränderte Alt-Summen. Backofftest `src-tauri/src/game_watcher.rs:2508-2519`. |
| Node Overlay | `ui/tests/overlay-skills.test.mjs:6-38` lädt overlay.js direkt und stützt Skill-/Storage-Rendering ab; `ui/tests/overlay-control.test.mjs:14-42` Masterzustand. Kein eigener Itemdiff-Test in der Suche nach `renderItemValue/itemGold/itemdiff` in `ui/tests` gefunden; Itemdiff kommt dort nur als deaktivierter Stub/Settings-/Holdkonfiguration vor (`ui/tests/overlay-skills.test.mjs:16`, `ui/tests/shared.test.mjs:409-414`). Neue reine Berechnungs- und DOMtests nötig. |
| Settings | `ui/tests/settings-previews.test.mjs:9,38-69` und `tests/preview/settings-previews.spec.js:4-6,9-38,87-104`: Toggle, Bildunterschrift, vier echte Sprachen + fr-Verhalten, Holdzeilen. |
| Previewrouten | Tatsächlich `/overlay.html?preview=overlay-visible` und `overlay-hidden`, nicht ein definiertes `/?preview=overlay`; Katalog `tools/preview/dev-preview.html:58-67`, Szenarien `tools/preview/fixtures.js:587-591`. |
| Fixture-Lücke | `livePayload()` liefert eigene `kills/deaths/assists` als Previewextras, **aber kein `team`, `players`, `inventory` oder `events`** (`tools/preview/fixtures.js:51-70`). Diese Top-Level-Kills sind kein Rust-Feature. `overlay-visible` testet nur `#panel`, nicht das derzeit datenlose Itemdiff (`tests/preview/preview.spec.js:414-429`). |
| Mock-Seed | `overlayHold_v1` setzt itemdiff explizit auf always; Produktdefault bleibt Tab (`tools/preview/mock-bootstrap.js:225-238`; `ui/shared.js:968-976`). Für neue Spielerzeilen Iconkatalog/Fixturewerte ergänzen, keine Produktionssimulation. |
| Standalone | `roster` mit `itemGold`, aber numerischen Teams 100/200 und zusätzlichem `name`; Payload ohne Rosteritems/Kills (`tools/standalone/backend.js:483-523`). Weicht vom Rust-Teamstring ORDER/CHAOS ab; gemeinsame Shape-Migration nötig. |
| Manifest | `overlay-settings`, `count:24`, enthält `#itemdiff-toggle` und **alle** `select.hold-*` (`tests/preview/interaction-manifest.js:29`). Reines Ersetzen ohne neue Controls ändert die Anzahl nicht; Wards fügt später mindestens zwei Hold-Controls hinzu. Nicht blind einen zweiten Manifest-Eintrag über die bestehenden generischen Selektoren legen. Dashboardscanner `tests/preview/interaction-contract.spec.js:21-49`. |
| Laufzeit-/A11y-/Regressionen | Alle shipped JS werden auf Commands/Events geprüft (`tests/preview/runtime-contract.spec.js:25-56`); Mastertest `tests/preview/overlay-control.spec.js:9-54`; Overlayresponsive `tests/preview/responsive.spec.js:29-36`. Neue Modulscriptladung auch in direkten jsdom-Harnesses, z. B. `ui/tests/augment-selection.test.mjs:155-176,208-229,248-269`, berücksichtigen. |

**Spätere gezielte Checks für Implementer (hier nicht ausgeführt):** `node --test ui/tests/shared.test.mjs ui/tests/overlay-skills.test.mjs ui/tests/overlay-control.test.mjs ui/tests/settings-previews.test.mjs` plus der neue Itemdiff-Test; `npm run check:js`; `npm run test:ui -- tests/preview/settings-previews.spec.js tests/preview/overlay-control.spec.js tests/preview/interaction-contract.spec.js tests/preview/runtime-contract.spec.js`; Rust aus `src-tauri`: `cargo test player_summary`, `cargo test non_rift_scoreboard`. Nach Integration zentrale vollständige Gates nach `CLAUDE.md:64-78`: `npm run verify`, Rust check/test/clippy/fmt; kein League-Start und keine Fremdbinary-Ausführung.

## 4. Konfliktliste / gemeinsames Eigentum

| Datei + exakter Bereich | Erforderliche Arbeit / Owner-Grenze |
|---|---|
| `src-tauri/src/live_client.rs:109-129,166-168,197-231,567-583,628-651` | **Ein Payload-Owner für Itemdiff + Wards + weitere Livefeatures:** Rosterinventar/Identität/Kills exportieren; bisheriges eigenes Inventar/Events erhalten; Parsertests gemeinsam pflegen. Kein zweiter Poller. |
| `ui/tauri-types.d.ts:252-278` + `README.md:262` | Derselbe Owner dokumentiert den erweiterten `live`-Vertrag beidseitig. Nebenbefund: `key-edge`/`storage-change`-Typen stimmen nicht mit nativen `global-key`/`app-storage-changed` überein (`ui/tauri-types.d.ts:627-634`, `hold_keys.rs:167-170`, `storage.rs:704`); kein Anlass, bestehende Events umzubenennen. |
| `ui/overlay.js:614-721,841-844,879-895,967-970` | **Ein Overlay-Integrations-Owner:** Alt-Renderer entfernen, neue Views am zentralen Live-/Storage-/i18n-/Master-/Move-Dispatcher aufrufen. Andere Featuretickets dürfen diese Datei nicht nebenläufig ändern. |
| `ui/overlay.html:44,60-85,186-211,329-333` | Derselbe Integrations-Owner behält ID `itemdiff`, ersetzt innere Darstellung/CSS und zieht neue Modulstyles ein; Wardpanel koordiniert ergänzen. |
| `ui/storage.js:9-13`; `scripts/build-standalone.mjs:27-33,147-159,188-192` | Neue klassische Module **vor** overlay.js in echter und Standalone-Skriptkette aufnehmen; reine HTMLscript-Ergänzung reicht nicht. |
| `ui/shared.js:947-1037` | Bestehende Itemdiff-ID/Toggle/Keys erhalten. Registryänderung gehört zusammen mit Wards demselben Integrations-Owner. Kein Preisalgorithmus in shared ohne vereinbarte Semantik. |
| `ui/index.html:854-879`; `ui/main.js:6597-6604,6633-6710`; `ui/i18n.js:589,622-623,646` | **Settings-/Overlay-Tab-Integrations-Owner:** Illustrationswechsel/Labels; keine konkurrierende Kartengridmigration durch Feature 3. |
| `tools/preview/fixtures.js:51-70,587-591`; `tools/preview/mock-bootstrap.js:225-238`; `tools/standalone/backend.js:50-61,483-523` | Gemeinsamer Fixture-/Shape-Owner ergänzt deterministische Rosteritems/Kills und konsistente Teams; neue Wardsequenzen nicht getrennt an demselben Payload vorbeientwickeln. |
| `tests/preview/interaction-manifest.js:29`; Settings-/Previewtests oben | Integration aktualisiert reale Controlanzahl, Layout-/Screenshotverträge; keine Kürzung vorhandener Abdeckung. |
| `state.rs:158-181,226-243`; `settings.rs:11-32`; `game_watcher.rs:819-830,1793-1798`; `main.rs:436-438` | Für ein reines Roster-Rendering **keine Änderung nötig**. Keine Spielerinventare in Settings/OverlayPos und keine neue Runtimekopie in AppState. |

## 5. Clean Cutover / Erhalten

**Entfällt:** `fmtGold`/`ivRow`/`lastItemValueSig`/alter `renderItemValue` als alte eigenständige Drei-Zeilen-Implementierung sowie `.ivrow`-Regeln, soweit nicht vom neuen Modul bewusst ersetzt (`ui/overlay.js:614-668`; `ui/overlay.html:186-211`). Nicht beide Renderpfade gleichzeitig behalten.

**Bleibt:** DOM-/Registry-ID `itemdiff`; `itemdiff_v1`; gespeicherte Position/Holdkonfiguration; zentrale Masterfreigabe; Itemfortschritt `#panel`; Timer-/Skillmodule und unveränderte bisherige Rosterfelder (`ui/shared.js:947-954,1031-1037`; `ui/overlay.js:45-179,673-680`; `ui/live-matchup.js:33-79`). Neue Darstellung darf das vom Nutzer gemeinte „ersetzt #itemdiff“ nicht als zweites Parallelpanel interpretieren.

## 6. Risiken und offene Fragen

1. **Goldsemantik offen:** Companion-Preisformel ist bewiesen (`live_client.rs:568-575`). OP.GG verwendet dagegen `Σ(metaItems[id].gold.total * count)` und teilt nur ORDER/CHAOS auf; Zeilen werden am jeweiligen eingehenden Teamindex gepaart (direkt gelesen: `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/react/9634.a1adb646.bundle.js:774-824,1065-1078`). Das ist nicht automatisch die Blitz-Semantik. Die RE-Koordination meldete inzwischen native `goldInvested`-Berechnung mit sechs Items und Spezial-ID-Behandlung aus einer Memory-/Resourcequelle; diese Native-Disassembly wurde hier nicht eigenständig ausgeführt oder als API-verfügbare Quelle bestätigt. Genaue Blitz-Offsets und Quellenbewertung aus `spec-item-diff.md` übernehmen, nicht als frei verfügbare APIformel darstellen. Endgültige erlaubte Wahl: API-Itempreis vs. Data-Dragon-`gold.total`, Stack-/Spezialitembehandlung und Nullzustand durch Spec/Orchestrator entscheiden.
2. **Team-/Reihenfolge:** Aktuell „nicht mein Team“ = Gegner (`ui/overlay.js:642-645`). Für neues 2-Team-Layout erlaubte Teams, linke/rechte Orientierung und Reihenfolge explizit festlegen; Lane-Sortierung ist kein belegter Istvertrag. KIWI-Unterstützung nicht versehentlich durch Kommentarannahme entfernen (`ui/overlay.js:387,634`).
3. **Identität:** Championname ist kein Spielerkey, und namenlose/gleiche Anzeigenamen sind möglich; vorhandener aktiver Matchalgorithmus verweigert Mehrdeutigkeit (`src-tauri/src/live_client.rs:402-423`).
4. **Summengleiche Updates/Sprache/CDN:** Alte Signatur beachtet nur Summen; i18n-Callback nur Augments; Itemloadcallback nur `#panel` (`ui/overlay.js:652-655,841-844,26,695`). Neue View muss alle drei Aktualisierungspfade abdecken.
5. **Persistenz/Locks:** Keine neue Doppelquelle; kurze Feldlocks, nie über await/emit (`src-tauri/src/state.rs:8-14`; `CLAUDE.md:100-111`). Neue Panelpositionen bleiben SQLite/AppStorage, nicht Legacy-OverlayPos (`settings.rs:14-18`).
6. **Fullscreen separat:** Der vorhandene native Publishaufruf trägt Minimapmarker, keine Itemdiff-HTMLansicht (`ui/overlay.js:914-923`). Browserpanel allein ist kein Nachweis, dass die Feature-9-Ausgabe es darstellen kann; Rendervertrag mit Fullscreen-Owner abstimmen.
7. **Offen an Orchestrator:** Gewünschte Kills pro Spieler, Teamsumme oder beides? Exakte Blitz-Zeilenreihenfolge/links-rechts-Bindung? Vollständige Itemslots inklusive nicht gelieferter Spezialslots? Gewünschte Null-/unbekannt-Darstellung? Fremd-App-Spec war beim bisherigen Verzeichnisstand noch nicht vorhanden; keine Fremdformel aus Vermutung eingeführt.

## 7. Ticketentwurf-Skizze (keine finalen Implementierungstickets)

1. **Gemeinsames Live-Roster-Ticket (Vorbedingung auch für Wards):** Owner nur `live_client.rs`, `tauri-types.d.ts`, README-Livezeile und zugehörige Parserfixtures/-tests. Obigen Erweiterungsvertrag nach Quellenentscheid finalisieren; keine Änderung der Eventnamen/Pollkadenz.
2. **Isoliertes Itemdiff-Modul:** Neue `ui/item-diff.js` (klassisches IIFE, keine ES-Imports) und eigener Modultest; optional eigenes `ui/item-diff.css`. Vorschlag: reine Modellfunktion + `createView({node,getLive,isEnabled,isMoving,iconUrl})`, `render`, `invalidate`, `dispose`. Der Modulowner besitzt ausschließlich neue Moduldateien/Tests, **nicht** overlay.js/html/shared/main. Machbarkeit aus vorhandenem `window.MinimapTimers.createView`-Muster (`ui/minimap-timers.js:185,331`) und Scriptkonvention (`CLAUDE.md:141-146`).
3. **Ein gemeinsames Overlay-Integrations-Ticket:** besitzt ausschließlich die in Abschnitt 4 aufgeführten Integrationsbereiche für beide Panels; lädt beide Module, zentraler Listener bleibt einmalig, Cutover entfernt alte Funktionen/CSS; Scriptketten/Standalone und direkt ladende Tests migrieren.
4. **Settings-/Fixture-/Abnahmeschnitt:** mit Feature `overlay-tab` bündeln: bestehende Itemdiffpräferenzen weiterverwenden, Vorschau aus echter neuer Darstellungsstruktur ableiten, en/de/es/ko ergänzen; deterministische 10-Spieler-Payloads und Tests für Käufe, Verkäufe, Kills-only-Update, gleiche Summen, fehlende Daten, Mode-, Team-, Master-, Hold-, Move-, Sprache- und Größenwechsel. Akzeptanz einzeln prüfbar machen; alle bestehenden Paneltests erhalten.

Nicht-Ziele: erfundene Gold-/Killwerte, Ward-/Championpositionen im Fog of War, neuer Netzwerkpoller, Spielinput/Memoryzugriff, native Fullscreenimplementierung innerhalb dieses Features (`CLAUDE.md:9-24,188`).
