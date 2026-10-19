# Companion-Ist — Feature 8: `wards`

Stand: 2026-10-16. Reine Bestandsaufnahme und Ticket-Schnittskizze; keine Codeänderungen, keine ausgeführten Tests. Auftrag: Wardcounter wie OP.GG, im Companion bislang nicht vorhanden. Pflichtquellen/Template gelesen: `docs/research/overlays/2026-10-16/BRIEF-IST.md:1-23`, `docs/research/overlays/2026-10-16/README.md:72-83`.

„Beobachtung“ = gelesener Bestand, „Vorschlag“ = noch nicht implementierter Ticketvertrag, „offen“ = nicht durch die vorhandenen Quellen entschieden. Relative Pfade beziehen sich auf dieses Repo; RE-Pfade sind gesondert absolut angegeben.

## 1. Ist-Stand bestätigt

- **Beobachtung:** Es gibt keinen Wardcounter-DOMknoten und keinen registrierten Wardpanel-Eintrag. Der aktuelle Satz ist `panel`, `skills`, `itemdiff`, `timers`, `jungler`; Zusatzlayer sind Minimap-/Junglerheatmap-/Augmentlayer (`ui/shared.js:947-954`; `ui/overlay.html:329-342`).
- **Beobachtung:** `live` liefert nur die IDs und Counts des **eigenen** Inventars, nicht die Inventare aller Spieler. Rosterobjekte enthalten nur Champion/Team/Position/Level/Respawn/Itemgold (`src-tauri/src/live_client.rs:109-129,166-168,567-583`). Kein `wardScore`, keine Wardplatzierungen/-zerstörungen, keine `scores` und keine Spieleridentität im Roster (`:567-583`; `ui/tauri-types.d.ts:270-275`).
- **Beobachtung:** Die Eventliste wurde auf Dragon-/Baron-/Inhibitorereignisse reduziert; Wardevents oder Inventartransaktionen werden nicht transportiert (`src-tauri/src/live_client.rs:286-306`).
- **Abgrenzung:** `ward_meta` und `wards` im Collectioninventar sind **kosmetische Ward-Skins**, keine Partiecounts (`src-tauri/src/game_watcher.rs:1326-1334,1662-1665,1713-1718`). Statische Ward-Tipps in `LolData.WARD_TIPS`/`wardTips` sind Draftempfehlungen, keine Sichtungen/Counts (`ui/shared.js:1471-1491`). `visionScore` in der Matchhistorie wird aus Matchstats gelesen und gespeichert, kein Live-Wardcounter (`src-tauri/src/match_history.rs:207-208,647-648`).
- **Per flash-scout bestätigt:** `FindItemWardTests` hat `wardScore/ward_score/ward-counter/wardcounter/WardCounter/renderWards` in `ui/overlay.html`, `overlay.js`, `shared.js`, `ui/tests/*`, `tests/preview/*`, `tools/preview/*`, `tools/standalone/*` und `src-tauri/src/live_client.rs` gesucht: kein Live-Wardcounter; Treffer stattdessen Drafttipps (`ui/tests/draft-intel.test.mjs:276-317`) und Collection-Wardskins (`tools/preview/fixtures.js:1057-1060`). Kein Wardcounter-DOM/-Registry-/Rosterfeld ist in den direkt gelesenen Stellen aus Abschnitt 1 vorhanden. Negativbefund ist auf diesen Suchumfang begrenzt und keine Laufzeitprüfung. Der ebenfalls abgeschlossene Scout `FindWardCounter` bestätigt für `ui/*.js`, `ui/*.html`, `src-tauri/src/*.rs` die fehlenden Livefelder `wardScore`/`wardsPlaced` und die fehlende aktive Counterimplementierung; seine zusätzlich gefundenen Altfragmente sind in Abschnitt 5 getrennt ausgewiesen.
- Graphify wurde zur Architektur-Navigation konsultiert; die heutigen Zeilen wurden in Quelldateien geprüft. Graphdatum ist 2026-10-10, nicht der aktuelle Arbeitsbaum (`graphify-out/GRAPH_REPORT.md:1-10`).

## 2. Datenpfad, Panel-Infrastruktur, Commands und Settings

### 2.1 Zuerst Semantik klären: OP.GG zählt nicht aktive Wards

Der parallel arbeitende RE-Analyst hat die Legacy-Control-Ward-Komponente identifiziert; die folgenden Codebereiche wurden für diese Ist-Analyse direkt gelesen:

`C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/react/LoL.c4a25cd8.bundle.js:4431-4557` und `:4630-4699`.

**Beobachtung in dieser Fremdquelle:**

1. Eigener Spieler wird über `riotIdGameName` gesucht, daraus eigenes Team; nur dessen Spieler werden dargestellt (`:4450-4472`). Dies ist OP.GG-Verhalten, keine Empfehlung, gleichnamige Spieler im Companion so zu verbinden.
2. `count = Σ(items[].count)` für `itemID === 2055` (`:4493-4505`).
3. `delta = Math.max(0, previousCount - count)`; `useCount = previousUseCount + delta` (`:4515-4516,4548-4552`). Ein Inventarrückgang kann z. B. Nutzung oder Verkauf sein; diese Quelle beweist nicht die Platzierung und niemals aktive Wardanzahl.
4. Sticky `trackable = previous.trackable !== false && !items.some(id in supportIds)`; Sperrmenge `[3865,3866,3867,3869,3870,3871,3876,3877]` (`:4433,4517-4523`). Bei nicht trackbar zeigt die UI `—`, sonst bei `useCount > 0` das Control-Ward-Icon mit Zahl (`:4654-4698`).

**Wichtig für den Orchestrator:** „Wardcounter wie OP.GG“ bedeutet hier belegt **kumulierte beobachtete Control-Ward-Inventarrückgänge im eigenen Team**, nicht gekaufte Wards, nicht `scores.wardScore`, keine sicheren Platzierungen, keine aktiven Wards und keine Gegnerpositionen. Der finalen `spec-wards.md` obliegt die Wahl, ob genau diese bewusst heuristische Semantik übernommen oder eine ausdrücklich anders benannte Anzeige gewünscht wird. Die Ist-Datei benennt keine beobachteten API-Inventaränderungen als sichere Spielereignisse.

### 2.2 Rust ↔ JS: bestehender Shape und Lücken

Es gibt im Livepfad **keinen dedizierten Rust-LivePlayer-Struct**: `serde_json::Value`, `Vec<Value>` und `json!` erzeugen den Export; `ActiveLiveSnapshot` dokumentiert ihn in TS (`src-tauri/src/live_client.rs:5,29-31,166-168,197-231`; `ui/tauri-types.d.ts:252-278`).

```ts
// Aktueller normalisierter Export: Rust player_summary()/json! ↔ TS.
type ExistingPlayer = {
  champion: string; team: string; position: RiftRole | null;
  level: number; respawn: number; itemGold: number;
};
type ExistingLiveRelevantToWards = {
  inGame: true; sessionKey: string; gameTime: number;
  gameMode: string; mode: string; team: string;
  items: number[];                         // NUR eigenes Inventar, flach
  inventory: Array<{id:number,count:number}>; // NUR eigenes Inventar
  players: ExistingPlayer[];
  events: Array<{id:number|null,name:string,time:number,
    dragon:string,inhib:string,killerTeam:"ORDER"|"CHAOS"|null}>;
  observedAtUnixMs: number | null;
} | {inGame:false};
```

Die Kurzform lässt unveränderte Kontext-/HUD-/Abilityfelder weg. Vollständiger Vertrag: `src-tauri/src/live_client.rs:197-231`; `ui/tauri-types.d.ts:252-278`. Kein zweiter Typvertrag soll aus dieser Kurzform entstehen.

| API-/Kontextfeld | Was heute gelesen/transportiert wird | Was für Wards fehlt |
|---|---|---|
| `activePlayer.{riotId,riotIdGameName,summonerName}` und passende `allPlayers[]` | eigener Spieler via eindeutiger Matchpriorität; Tagkonflikte/Mehrdeutigkeit werden verworfen (`live_client.rs:402-423`) | Identität wird nicht je `players[]` exportiert. Zustandsakkumulator darf nicht nach Champion oder nur taglosem Namen mergen. |
| `allPlayers[].team` | Rosterteam + eigenes `live.team` (`live_client.rs:135,577-578,220-221`) | Eigene Teamfilterung ist möglich; keine erneute LCU-Summonersuche nötig. |
| `allPlayers[].position` | nur Rift normalisiert, sonst null (`live_client.rs:142-150,579`) | Keine belastbare wardbezogene Position/Mapkoordinate. Eine Panelreihenfolge darf nicht fälschlich als Kartenposition gelten. |
| eigener `.items[].itemID/count` | `items:number[]`, `inventory:{id,count}[]`, fehlender Count ⇒ 1 (`live_client.rs:109-129`) | Nur eigenes Inventar; dadurch keine Fünf-Spieler-Control-Ward-Liste. |
| alle `.items[].price/count` | nur Summe `itemGold` (`live_client.rs:568-575`) | Per-Spieleritem-ID/Count geht verloren; `itemGold` kann 2055 nicht identifizieren. |
| `.items[].slot` | weder Roster noch eigenes `inventory` exportieren Slot (`live_client.rs:109-129,567-583`) | Für gemeinsamen Itemdiffvertrag erwünscht; für reine 2055-Summe nicht nötig. Nicht aus Arrayindex erfinden. |
| `.scores.wardScore` | nicht gelesen/serialisiert (`live_client.rs:567-583`) | Nullable separates Scorefeld möglich, aber nicht die OP.GG-Zählquelle. Tatsächliche Verfügbarkeit nicht durch einen hier vorliegenden realen Allgamedata-Dump bewiesen. |
| Wardplaced/wardkilled/Shoptransaktionen | kein Transport; Events auf drei Objectivearten begrenzt (`live_client.rs:286-306`) | Aktive Wards/Platzierungen sind mit jetzigem Vertrag nicht ableitbar. |
| `sessionKey`, `gameTime`, `contextGeneration` | bereits emittiert (`live_client.rs:61-77,197-213`) | Neue Zählung muss Partiewechsel/Clockreset berücksichtigen; sie darf vergangene Partien nicht in Settings persistieren. |

**Takt/Fehler:** `game_watcher::run` startet einen Livepoller (`src-tauri/src/game_watcher.rs:1793-1798`); HTTP-URL steht in `live_client.rs:262`. Erfolgsfall Sleep 1 s nach Verarbeitung, Idlebackoff 1–5 s (`game_watcher.rs:819-830`, `live_client.rs:258-259`). Bei Spielzeit ≤0 kein aktiver Payload, 250 ms Pause; nach API-Fehler in aktiver Partie `{inGame:false}` (`live_client.rs:35-48,234-254`). Ein 1-s-Snapshot kann Kauf und Verbrauch zwischen zwei Polls verpassen; die Zählung ist daher keine vollständige Partiehistorie [INFERENCE aus Snapshotverfahren und Takt].

**Vorschlag für gemeinsamen neuen Export:** Derselbe Payload-Owner wie Feature 3 ergänzt `players[].items:[{id,count,slot,price}]`, belegte volle `riotId`, getrennte Anzeigenamen und `kills`; nullable `wardScore` nur falls wirklich benötigt. Vorhandene Felder bleiben erhalten. Für den Wardalgorithmus unverzichtbar sind **belegter Spielerkey + Team + Item-ID + Count + Sessionkontext**; Slot/Preis/Kills sind gemeinsame Itemdiffanforderungen. Unbekanntes Inventar darf nicht als leere Liste mit Count 0 den Akkumulator künstlich erhöhen. Konkrete Null-/Verfügbarkeitssemantik vor Ticketfreigabe festlegen.

### 2.3 Welche Item-IDs / Itemdaten sind bereits vorhanden?

- Die Produkt-Itemdatenbank wird dynamisch aus Data Dragon geladen; normalisiert `name`, `gold.total`, `image`, `from`, Tags/Verfügbarkeit, Locale und Assetversion (`ui/shared.js:293-335,365-380`). Es gibt damit vorhandene Item-Icon-/Namensinfrastruktur, keine in dieser Analyse bewiesene lokale vollständige Ward-ID-Taxonomie. **Nicht den Build-Importfilter als Warddatenquelle verwenden:** `parseItemSet` entfernt Verbrauchsgüter/Gratis-Trinkets/kleine finale Items absichtlich (`ui/shared.js:1212-1218`). Für den Counter Rohinventardaten verwenden, keine gefilterte Kaufzielliste.
- Icons: `LolData.iconUrl(id)` aus Itemmetadaten; `itemIconUrl(id)` aus positiver ID + bekannter Version (`ui/shared.js:404-435`). Ein Icon-URLresolver beweist nicht, dass eine Wardplatzierung stattgefunden hat.
- Die OP.GG-Quellmenge 2055 und acht Support-IDs ist **Fremdquellen-Evidenz**, nicht Companion-Ist. Insbesondere 2055 darf nicht mit allen Trinkets gleichgesetzt werden (OP.GG filtert exakt auf diese ID, RE-Quelle oben `:4493-4505`).
- Standalone kennt u. a. 3869 als „Celestial Opposition“, aber als allgemeines Item im Demo-Katalog, nicht als Trackingregel (`tools/standalone/backend.js:101`); Matchfixtures enthalten Trinket 3340 und Supportitem 3869 (`:185-208`). Daraus folgt kein bestehender Counter.
- `scores.wardScore` wäre ein anderes Signal. Es ist im aktuellen Liveparser und TS-Shape gerade **nicht** vorhanden (`live_client.rs:567-583`; `ui/tauri-types.d.ts:273-275`).

### 2.4 Wo das Panel leben kann — vorhandene Infrastruktur

**Vorschlag:** ein neues DOMpanel `#wards` im vorhandenen Overlayfenster plus eigenes klassisches Modul `ui/ward-counter.js`. Kein zusätzlicher WebView, kein zweiter Livepoller. Bestehendes Fenster lädt `overlay.html`, ist transparent/topmost/ohne Fokus (`src-tauri/tauri.conf.json:26-40`); `overlay_window::set_overlay_interactive` schaltet Fokus-/Cursordurchleitung zentral (`src-tauri/src/overlay_window.rs:152-159`).

| Baustein | Bestand und erforderlicher Integrationspunkt |
|---|---|
| Modulscript | `ui/storage.js:9-13` lädt klassische Scripts nach AppStorageinit, bereits inklusive dom/minimap/jungle vor overlay.js. Neues Modul dort vor overlay.js registrieren. Konvention: kein ES-Modulsystem (`CLAUDE.md:141-146`). |
| Modulvorbild | `window.MinimapTimers.create/createView` mit injizierten Callbacks (`ui/minimap-timers.js:135,185,331`); Junglerview wird aus overlay.js erzeugt/disposed (`ui/overlay.js:937-965`). Damit lässt sich ein isolierter Counter ohne globale Listenerduplikate integrieren. |
| Panelregister | Neuen Eintrag `{id:"wards",nameKey:"overlay.panel.wards"}` gemeinsam in `LolData.OVERLAY_PANELS` aufnehmen (`ui/shared.js:947-954`). `#timers/#panel` haben keine separate Backendregistrierung pro Panel; der Registerarray versorgt Drag/Hold/Settings. |
| DOM/CSS | Container bei `ui/overlay.html:329-333`; explizite absolute Positionsregel `:44`, Move-CSS `:78-85` um wards ergänzen. Klasse `.opanel` übernimmt gemeinsame Platte (`:60-72`); neue featureeigene Klassen/Styles nicht mit Timerrenderern vermischen. |
| Position | AppStoragekey `overlayPanelPos_v1:{[id]:{x,y}}`, CSS-Pixel; `readPanelPos/savePanelPos`, Viewportclamp, Dragend (`ui/overlay.js:45-141`). Vorschlag neuer `PANEL_ANCHOR.wards`; exakte Defaultgeometrie noch nicht entschieden. Ohne Anker existiert der Stapelfallback (`:77-100`). |
| Move | `move-mode:{on}` aktiviert alle registrierten Panels/benannte Placeholder; `ui/overlay.js:186-215`. Counterrendering darf die Placeholder im Move-Modus nicht überschreiben. |
| Hold | `overlayHold_v1`, Default hold/Tab (`ui/shared.js:968-1007`); zwei Settingscontrols pro registriertem Panel (`ui/main.js:6657-6710`); vorhandene Holdsichtbarkeit `ui/overlay.js:150-179`, CSS `[data-holdhidden]` `ui/overlay.html:26-29`. Nicht eigenständigen Tastaturlistener entwickeln. |
| Modultoggle | Noch nicht vorhanden. **Vorgeschlagen:** `wards_v1`, Getter/Setter in shared, Checkbox/Label/Vorschau über Overlay-Settings-Owner. Produktdefault und erlaubte Modes offen; kein Istdefault erfinden. |
| i18n | Noch keine Wardcounter-Keys im Registry-/Markupstand (`ui/shared.js:947-954`, `ui/overlay.html:329-342`). Vorschlag `overlay.panel.wards`, `settings.wards`, `settings.wardsDesc`, `settings.preview.wards`, `overlay.wards.unknown`, `overlay.wards.estimated`; **alle en/de/es/ko**, fr nach bestehendem Verhalten (`CLAUDE.md:172-174`). Endgültige Wörter nach Semantikentscheidung. |
| Live/Lifecycle | Ein zentraler Listener `ui/overlay.js:682-702`; renderAllPanels `:673-680`; visibilitychange `:706-708`; Storagehandler `:710-716`; i18ncallback derzeit nur Augments `:841-844`; Master `:879-895`; pagehide-Disposalvorbild `:964`. Neue Counterbeobachtung muss bei jedem Liveevent **vor** `document.hidden` erfolgen, Rendering getrennt davon. |

**Wichtig:** Inventarakkumulation nicht nur in `render()` betreiben: `document.hidden` verhindert Rendern; Move/Tab/Master können Anzeige sperren, ohne dass sich die Partiegeschichte ändern soll. Der tatsächliche Stand dieser Gates ist in `ui/overlay.js:150-152,186-215,682-707,879-895` belegt. Vorschlag `observe(live)` als zustandsführende Funktion, `render()` als reine Darstellung; so geht während hidden/moving kein Tick verloren. Ob Master AUS die Datenerfassung absichtlich pausiert, muss ausdrücklich entschieden werden — kein unbemerkter Reset oder behauptete Vollständigkeit.

### 2.5 AppState / OverlayPos / Commands

- `AppState` hält `in_game`, Queuegeneration, Master und Hold-/Move-/Previewstate, **keinen Live-Roster-/Wardakkumulator** (`src-tauri/src/state.rs:158-181,226-243`). `RuntimeSnapshot` replayt Status/Gameflow/Locale/Summoner/Champselect, nicht `live` (`:89-95`). Für einen JS-Modulcounter ist keine neue AppStatekopie notwendig; bei geforderter Wiederherstellung über WebViewreload wäre ein eigener autoritativer Backendzustand eine neue Entscheidung, keine vorhandene Fähigkeit.
- `OverlayPos.x_px/y_px` sind Legacy, Panelpositionen ausdrücklich Frontend; bestehende Persistenzflags betreffen Master/Loadscreen (`src-tauri/src/settings.rs:11-32`). Wards gehört nicht in diese x/y-Felder.
- Reuse Commands: `set_overlay_move_mode({enable})`, `preview_overlay({show})`, `set_monitored_keys({keys})`; Definition/Emission `src-tauri/src/main.rs:48-88`, `src-tauri/src/hold_keys.rs:109-123,151-174`; Registrierung `main.rs:436-438`. Kein neuer Wardcommand/Event für das reine Snapshotpanel nötig.
- `global-key:{key,down}` wird per read-only `GetAsyncKeyState` erzeugt (30/250 ms; `hold_keys.rs:19-24,84-101,151-174`), nicht durch Spielinput.
- Speicherung neuer UIkeys über AppStorage/SQLite: `ui/storage.js:179-199,213-221`; `storage_set`/`app-storage-changed` `src-tauri/src/storage.rs:690-706`, Registrierung `main.rs:485-487`. Für einfache neue Stringkeys keine neue DBmigration nötig [INFERENCE aus bestehendem generischen Key/Valuecommand].

## 3. Tests, Fixtures, Preview und Manifest

### Bestand und Lücken

- Rusttests prüfen nur vorhandenes `itemGold` und Rolle, nicht Warditems (`src-tauri/src/live_client.rs:628-651`). Die Eventtests zeigen, dass nicht unterstützte Ereignisse verworfen werden (`:590-624`). Neue Rosteritems/-identität braucht Parserabdeckung; für Wardscore keine erfundenen Defaults testen.
- `ui/tests/overlay-skills.test.mjs:6-38` lädt overlay.js direkt mit deaktiviertem Itemdiff/Timer, `ui/tests/overlay-control.test.mjs:14-42` prüft Masterzustand. Ein Wardpanel-/Countertest ist im vorhandenen Register/DOM/Testergebnisumfang nicht vorhanden. Neue isolierte `ward-counter.test.mjs` ist der passende Testbesitz, nicht das Umbenennen des Skilltests.
- Wirkliche Route: `/overlay.html?preview=overlay-visible` / `overlay-hidden`, dokumentiert im Previewkatalog (`tools/preview/dev-preview.html:58-67`; `tools/preview/fixtures.js:587-591`). Kein vorhandenes benanntes `overlay`-Szenario aus `/?preview=overlay` ableiten.
- `livePayload()` hat Preview-Top-Level-Kills, aber **kein** `players/team/inventory/events` (`tools/preview/fixtures.js:51-70`). Ein sichtbares `#panel` in `tests/preview/preview.spec.js:414-429` ist kein Ward- oder Itemdiffbeleg. Für Wardtracking muss eine **Sequenz** gleicher Session/Identität mit wiederholtem Inventar und Änderungen eingeführt werden.
- Preview-Holdseed hat bekannte Panels auf always (`tools/preview/mock-bootstrap.js:225-238`). Für `wards` explizit ergänzen, sonst verschwindet die neue Demo standardmäßig hinter Tab. Produktdefault dabei nicht verändern.
- Standalone `roster` hat Namen, numerische Teams 100/200 und Itemgold, aber keine Inventare (`tools/standalone/backend.js:483-495`); eigener Livepayload ist ebenfalls nicht same-shape zum Rust-Roster (`:505-523`). Mit Itemdiff gemeinsam auf ORDER/CHAOS + belegten vollständigen Contract migrieren.
- Manifest `overlay-settings` hat count 24 und generische `select.hold-mode,select.hold-key` (`tests/preview/interaction-manifest.js:29`). **Vorschlag für minimalen reinen Zusatz:** zwei neue Holdcontrols erhöhen diesen bestehenden Eintrag um 2; Wardtoggle wird entweder in denselben Eintrag aufgenommen (dann insgesamt +3, also 27) oder gesondert klassifiziert. Tatsächliche Gesamtnummer bei Integration nach Settings-Tab-Redesign bestimmen; kein doppeltes Matching. Dashboardscanner prüft exakte Counts/Überlappungen (`tests/preview/interaction-contract.spec.js:21-49`).
- Settingspreviewtests rechnen bisher mit sechs Figuren und fünf Modultoggles (`tests/preview/settings-previews.spec.js:4-15`); Nodepreviewtestmodule sind fest auf sechs Namen gesetzt (`ui/tests/settings-previews.test.mjs:9,38-69`). Bei neuer Karte diese Arrays/Zahlen und i18n-Abdeckung en/de/es/ko + fr-Verhalten erweitern.
- Direkte Overlay-JSDOM-Harnesses müssen das neue Modul vor overlay.js laden (`ui/tests/overlay-skills.test.mjs:24-26`, `ui/tests/augment-selection.test.mjs:155-176,208-229,248-269`); Produktionsbootloader führt das nicht automatisch für Tests aus.

### Vorgeschlagene Abnahmematrix (noch keine ausgeführten Checks)

1. Erste vollständige Beobachtung setzt Basisbestand, produziert keine rückwirkenden Verbräuche; später 2→1 erzeugt genau +1.
2. 1→2 Kauf erzeugt keinen Verbrauch; wiederholter identischer Tick erzeugt kein weiteres +1.
3. Fehlende/ungültige Inventardaten erhöhen keinen Count und werden nicht als echte 0 interpretiert.
4. Identische Champions/gleiche Anzeigenamen mit unterschiedlichen vollen Riot-IDs bleiben getrennt; fehlende Mehrdeutigkeitsauflösung bleibt unbekannt.
5. Teamfilter zählt nur das gewählte eigene Team; fremde/fehlende Teams nicht stillschweigend einbeziehen.
6. Sessionwechsel/Clockreset, API-Unterbruch/Reconnect und WebViewreload haben ausdrücklich getestete Baseline-/Resetregeln; keine erfundene Vorgeschichte.
7. Falls OP.GG-Regel übernommen: jedes der acht Supportitems setzt trackable=false; spätere Entfernung reaktiviert im selben Sessionstate nicht; `—` statt Verbrauchszahl.
8. Kein automatisches Gleichsetzen von `wardScore`, aktiven Wards, gekauften oder platzierten Wards. Sichtbare Beschriftung benennt Beobachtung/Schätzung entsprechend finaler Semantik.
9. Beobachtung funktioniert auch bei verborgenem Dokument/Tabgate/Move; Rendering respektiert hidden/Hold/Master und greift keine Spielinputs ab.
10. Move/Drag/Clamp/Positionpersistenz, Modewechsel, Sprachwechsel und verzögerte Item-/Championicons korrekt; keine zusätzlichen Timerloops pro Spieler.

**Gezielte spätere Checks:** neuer `node --test ui/tests/ward-counter.test.mjs` (erst nach Anlegen), vorhandene `node --test ui/tests/shared.test.mjs ui/tests/overlay-skills.test.mjs ui/tests/settings-previews.test.mjs ui/tests/overlay-control.test.mjs`; `npm run check:js`; `npm run test:ui -- tests/preview/settings-previews.spec.js tests/preview/interaction-contract.spec.js tests/preview/overlay-control.spec.js tests/preview/runtime-contract.spec.js`; Rust `cargo test player_summary`, gezielte neue Parsertests. Nach gesamter Integration zentral `npm run verify` und Rust check/test/clippy/fmt nach `CLAUDE.md:64-78`. Diese Recherche hat keinen dieser Checks ausgeführt und keine Leagueinstanz gestartet.

## 4. Konfliktliste / Dateibesitz

| Gemeinsam genutzte Datei + Zeilen/Funktion | Geplanter Eingriff / Owner |
|---|---|
| `src-tauri/src/live_client.rs:109-129,166-168,197-231,567-583,628-651` | **Ein gemeinsamer Live-Payload-Owner** für Itemdiff/Wards/weitere Scores: Spieleridentität+Rosterinventar+Counts; eigene Inventorysemantik erhalten. Wardcounterfeature darf keinen zweiten Livepoller/abweichenden Rostercontract einführen. |
| `ui/tauri-types.d.ts:252-278`; `README.md:262` | Derselbe Owner erweitert Typ-/Eventdokumentation, Nullsemantik und Tests. Typalias `key-edge`/`storage-change` ist bereits abweichend zu `global-key`/`app-storage-changed` (`tauri-types.d.ts:627-634`, `hold_keys.rs:167-170`, `storage.rs:704`); bestehende Eventnamen nicht wegen des Docsfehlers ändern. |
| `ui/overlay.js:45-215,673-721,841-844,879-895,937-970` | **Ein Overlayintegrations-Owner für beide Panels:** `wards`-Anker, beobachten vor document.hidden, zentral rendern, Storage/i18n/Master/Move/Disposal. Gemeinsame Bereiche nicht auf zwei Modulimplementer verteilen. |
| `ui/overlay.html:44,60-85,329-342` | Derselbe Owner ergänzt Container, Position-/Move-CSS und ggf. Featurestylesheet; IDs bestehender Panels bleiben. |
| `ui/storage.js:9-13`; `scripts/build-standalone.mjs:27-33,147-159,188-192` | Beide neuen Module in Boot-/Standalonekette vor overlay.js, Styles/Hashinventar nachziehen. Die Standalonekette ist ausdrücklich handgepflegt; Änderung nur an storage.js reicht nicht. |
| `ui/shared.js:947-1007,1009-1037` | Gemeinsamer Registry-/Preferenceowner ergänzt `wards` und getter/setter, keine neue Persistenzkonvention. |
| `ui/main.js:6597-6604,6633-6710`; `ui/index.html:854-879`; `ui/i18n.js:589,622-646` | Settings-/Overlay-Tabowner integriert Wardtoggle/-karte neben Itemdiff; Holdzeilen entstehen dynamisch. Neue Keys en/de/es/ko; keine konkurrierende Kartengridänderung. |
| `tools/preview/fixtures.js:51-70,587-591`; `tools/preview/mock-bootstrap.js:225-238`; `tools/standalone/backend.js:50-61,483-523` | Gemeinsamer Fixtureowner stellt gleichförmigen Rostercontract/Sequenzen/Seeds sicher; statische Demozahlen nicht zu Produktionsdaten erklären. |
| `tests/preview/interaction-manifest.js:29`; `tests/preview/settings-previews.spec.js:4-15,87-104`; `ui/tests/settings-previews.test.mjs:9` | Control-/Figurcounts, neue Karte/Sprachen, Holdregistrierung erweitern; separates isoliertes Modultestfile kann featureowned sein. |
| `state.rs:158-181,226-243`; `settings.rs:11-32`; `main.rs:436-438`; `game_watcher.rs:819-830,1793-1798` | Für das reine JS-Snapshotpanel bewusst **unverändert**. Neuer Backendakkumulator wäre zusätzliche Replay-/Persistenzentscheidung, die vor Vergabe ein eigenes Eigentumsticket braucht. |

## 5. Clean Cutover / Erhalten

Es gibt keinen alten Wardcounter zu löschen (Register/DOM/Parser siehe Abschnitt 1). **Alte Fragmente sind kein fertiger Counter:** flash-scout `FindWardCounter` bestätigte und die direkte Suche fand `.consum-*`-CSS unter „Live-Käufe: Control Wards & Tränke“ (`ui/style.css:2744-2762`, weiteres Monospacebinding `:3415`) sowie den vorhandenen vier-sprachigen Key `live.controlWards` (`ui/i18n.js:670`). In `ui/index.html`/`overlay.html` und main/shared-JS fand die gezielte Suche dagegen kein `#live-consumables`/`#consum-toggle`; letzterer steht noch im Manifest (`tests/preview/interaction-manifest.js:29`). Das ist ein Bestandsfragment, keine wiederverwendbare aktive Zähllogik. Nicht auf Verdacht im Wardmodulticket löschen; falls die Settingsintegration diese Altoberfläche bereinigt, den tatsächlichen Manifestcount nach DOM bestimmen. Den existierenden Key kann sie bei identischer sichtbarer Bedeutung wiederverwenden.

**Nicht** kosmetische Collection-Wards, Draft-Wardtipps oder Matchhistory-`visionScore` entfernen: andere Features/Datenquellen (`game_watcher.rs:1326-1334,1713-1718`; `ui/shared.js:1471-1491`; `match_history.rs:207-208,647-648`).

Bestehende ID-/Preference-/Position-/Holdkeys der anderen Panels bleiben stabil (`ui/shared.js:947-1040`; `ui/overlay.js:45-179`). Itemdiff ersetzt seinen alten Renderer separat; Wards wird eigener, einziger neuer Renderer und kein verkapptes Zusatzfeld in `#itemdiff`.

Neue Module bleiben klassische Scripts, DOM über `el/imgEl/svgEl`, gemeinsame i18n und Zustandsfarben (`CLAUDE.md:141-146,165-178`). Kein neues `innerHTML` mit Spielerdaten, kein eigener Tastaturhook, keine verborgenen Datenquellen (`CLAUDE.md:9-24`; `hold_keys.rs:1-11`).

## 6. Risiken / offene Fragen an den Orchestrator

1. **Semantikfreigabe:** OP.GG-Inventorydelta ist heuristisch und kann Verkäufe/Veränderungen mitzählen. Soll genau diese Anzeige mit ehrlicher Beschriftung übernommen werden? „Aktive Wards“/„platzierte Wards“ sind nicht vom vorhandenen Datenpfad gedeckt (Abschnitt 2.1).
2. **Zeitliche Vollständigkeit:** Später Appstart, WebViewreload und 1-s-API-Snapshots haben keine rekonstruierbare Vorgeschichte (`live_client.rs:197-231,258-259`; `state.rs:89-95`). Gewünschtes „seit Beobachtung“-/Session-Replayverhalten festlegen. Inventardeltas dürfen nicht über eine unbelegte Unterbrechung fortgeschrieben werden, als wäre die Beobachtung lückenlos.
3. **Null statt 0:** Fehlender Inventarcount/-array ist derzeit Defaultpfad beim eigenen Inventar; neuer Rostervertrag muss bekannte 0 von nicht beobachtbar unterscheiden (`live_client.rs:117-129,568-575`). Sonst entstehen Phantomverbräuche.
4. **Identität:** Eigener OP.GG-Name-match ist nicht robust genug für den neuen Companioncontract; vorhandener Companionmatch priorisiert volle Riot-ID und verweigert Mehrdeutigkeit (`live_client.rs:402-423`). Fehlende vollständige IDs nicht durch Championname ersetzen.
5. **Mode/Defaults/Geometrie:** Wards ist nicht registriert; kein Produktdefault/Anker/Modegate existiert (`ui/shared.js:947-954`; `ui/overlay.js:69-75`). Endgültig entscheiden: Rift-only oder weitere belegte Modi; Default AN/AUS; Panelanker/Größe; nur Team oder beide Teams. Diese Punkte sind bewusst keine erfundene Istangabe.
6. **Sticky-Supportregel:** Acht OP.GG-IDs sind versionsbezogene Fremdkonstanten. Übernahme/Begründung und Patchgültigkeit vom RE-Spec entscheiden, nicht aus der Itempreis-DB ableiten.
7. **State/Locks:** Vorzugsweise ein JS-Sitzungsakkumulator ohne Persistenz; falls Backend gewünscht, pro Feld separates Primitiv/kurze Locks, kein await/emit unter Lock (`src-tauri/src/state.rs:8-14`; `CLAUDE.md:100-111`). Keine Doppelquelle AppState/Settings/AppStorage.
8. **Fullscreen-Schnitt:** Der vorhandene native Publishcall überträgt nur Minimapmarker (`ui/overlay.js:914-923`). Neues DOMpanel ist keine automatische Feature-9-Integration. Kein natives Wardwidget behaupten, bevor Fullscreenrendervertrag definiert ist.
9. **Vorliegende Fremd-App-Spec:** Beim bisherigen Verzeichnisstand war `spec-wards.md` noch nicht geschrieben; Legacykomponente und ihre Grenzen wurden direkt in RE-Quelle geprüft. Endgültige Empfehlung/gleichzeitige neuere OP.GG-Komponenten nicht aus diesem Legacybefund vorwegnehmen.

## 7. Ticketentwurf-Skizze (Synthese, keine finalen Tickets)

1. **Gemeinsamer Livevertrag (mit Feature 3):** ein Besitzer für Liveparser/TS/README/Parsertests; Spieleridentität, vorhandene Rosterfelder und nullable/known Inventare sauber festlegen. Bestehender Eventname `live`, Takt und aktive eigene Inventoryfelder bleiben.
2. **Eigenes Countermodul:** `ui/ward-counter.js` + `ui/tests/ward-counter.test.mjs`, ggf. eigene CSSdatei. Modulowner ändert nur diese neuen Dateien. Vorschlag API: `create({now})` → `observe(live)`, `get()`, `reset()`; `createView({node,controller,isEnabled,isMoving,iconUrl})` → `render/invalidate/dispose`. Keine selbständig duplizierten Tauri-/Storage-/Keyboardlistener. Kein Persistieren vermeintlicher kompletter Spielhistorie. Pure reducer/Modelltests für Abschnitt 3.
3. **Ein Integrations-Ticket für beide Panels:** einziger Owner von overlay.js/html/storage/shared und Standalonekette; `observe` unabhängig vom Rendergate, Master/Hold/Move/Position aus bestehender Infrastruktur, Cutover von altem Itemdiff dabei koordiniert.
4. **Settings-/Preview-/Manifestintegration mit Feature `overlay-tab`:** eigener Integrationsowner ergänzt echte Karte/Vorschau, vier Sprachen, neues Toggle, deterministische Änderungssequenzen/Seeds, passt Manifestcounts an. Akzeptanz: ehrliche Zählsemantik, kein Fremdteam-/Sessionbleed, kein Erhöhen durch fehlende Daten, vorhandene Module und Gates unverändert.

Nicht-Ziele: aktive Wardstandorte/Fog-of-War-Daten, Memoryread oder Clientinjection zur Datengewinnung, Inputautomation, neue Netzwerk-/Tastaturpoller, als Messung ausgegebene Schätzungen, kosmetische Inventaränderungen (`CLAUDE.md:9-24,188`).
