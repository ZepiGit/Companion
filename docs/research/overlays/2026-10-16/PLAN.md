# Plan — Overlay-Auftrag 2026-10-16 (Synthese, Orchestrator)

Grundlage: `spec-*.md` (re-analyst), `ist-*.md` (plan-analyst), `DECISION-LOG.md` (Judge + Orchestrator).
Gemeinsame Regeln: `CLAUDE.md`, `README.md` dieses Ordners.

## Aktuelle Ausführungsgrenze (Michel, 2026-10-16)

Michel hat die vorübergehende Grenze „vor Phase 3 stoppen“ mit „Ok. Du darfst weiterarbeiten.“ wieder aufgehoben. Umsetzung bleibt an vollständige, freigegebene Tickets und Gate A gebunden. Die zuvor abgebrochenen Teiländerungen bleiben erhalten und werden weder zurückgesetzt noch ohne Review als abgenommen behandelt. Sol-/Sol-subagent-Rollen laufen ab der jüngsten Effort-Anweisung mit `xhigh`; der zeitlich begrenzte Claude-Ersatz bleibt davon unabhängig.

## 1. Entscheidungen je Feature (Kurzform, Details DECISION-LOG; Gate-A-Revision 1)

| # | Feature | Darstellung | Daten | Status |
|---|---|---|---|---|
| 1 | ARAM-Heal | Blitz-Legacy (spec-aram-heal.md:188-190, BO `0x180053880`, `0x18003474f`): Zahl zentriert auf Reliktpunkt, Restzeit `ceil`, `<60 s` → `"%.0f"` (nur Sekunden), sonst `m:ss`; Farbe normal `#E2E4E9` (0.886,0.894,0.913), `<30 s` `#F0BD69` (0.94,0.74,0.41); schwarze Kontur = vier diagonale 1-px-Versatzzeichnungen; Schriftgröße 5 % der Minimapbreite; `≤0` → nichts | Sichtbare Minimap (WGC, D-55-Muster): Zustand je Relikt `present`/`absent`/`unknown`. Countdown startet **nur** bei beobachtetem Übergang `present→absent` innerhalb derselben Session; Deadline = Verschwinden + 2,5 s + 90 s; die 2,5 s sind eine gekennzeichnete Annahme (LoL-Wiki „Respawn 90 s ab Beam, Beam 2,5 s nach Pickup“, spec-aram-heal.md:108) und werden im Snapshot als `assumption: 'wiki-beam-2.5s'` geführt; `absent→present` korrigiert sofort. Kein Erstspawn-Countdown (105/150 s sind GEP-Katalog → D-04): vor erster Beobachtung `unknown`, keine Zahl. `absent→present` beendet den Timer sofort (Korrektur) | umsetzen |
| 2 | Augments | Blitz-Vertrag: Tier; Arena zusätzlich echte `pick_rate` (×100, 2 Nachkommastellen, Label „Pick Rate“); Mayhem ohne PR; keine WR/Rang. AUG-01 + AUG-09 (unbewertete Karte: kein Badge statt „–“, wie Blitz-Legacy). AUG-04/05 nur belegte Legacy-Werte: PR-Wertfarbe gebunden an die **numerische** Blitz-Tier-ID aus dem verifizierten Payload (`tier` 1/2 → `#24E8CC`, 3 → `#BCC1C5`, 4/5 → `#FC5C5C`; spec-augments.md:223-225); fehlt die numerische Tier-ID im Companion-Rating, wird die PR neutral `--fg` gezeichnet — keine Buchstaben→Zahl-Abbildung. AUG-02/03/06/07/08/10 bleiben bewusst unverändert (Flutter-Soll unbelegt bzw. Sicherheitsgrenzen) | Bestehende Blitz-Championdaten, WGC+OCR bleibt | angleichen |
| 3 | Item Value | Blitz-Layout: Mitte oben Δ (eigenes Team − Gegner, Pfeil zum führenden Team), links Teamsumme eigenes Team, rechts Gegner, darunter Kills je Team, darunter 5 Zeilen Spielerpaare (Index-Paarung wie OP.GG, eigene Seite links) mit Itemleisten (6 Slots + Trinket) | Frontend: `items[]` aus `live` × `LolData.items[id].gold` (= Data Dragon `gold.total`) × `count`. Sonderfälle: 2419, 2421, 2424 → 0 (Blitz BL `0x180028565`); 2423 → 650. Unbekannte Item-ID (nicht in `LolData.items`) → Spielerwert `unknown`, Teamsumme mit Kennzeichen „unvollständig“, Δ ausgeblendet. Kein `price`-Fallback | ersetzen `#itemdiff` |
| 4 | Loadscreen | Design unverändert | siehe Abschnitt 1.4 (alle Zeilen der Ursachen-Tabelle) | Fix |
| 5 | Ult-Timer | — | Michel (2026-10-16): „Spielspeicher (blitz_league.dll, Spell-Offsets) für Allies“ → **nicht umsetzbar ohne Verstoß gegen D-01/AGENTS.md (kein Memory-Read)**; Rückfrage: Michel hebt die Grenze auf (L-15) → in diesem Auftrag nur Planungsdokument `ult-memory-read-plan.md` (Risikoanalyse + ADR-Entwurf), keine Implementierung | Planungsdokument |
| 6 | Jungle-Route | Blitz-Legacy (spec-jungle-route.md §7): nummerierte gefüllte Kreise; Maße wörtlich aus spec-jungle-route.md:214-216: Maßstab `S = 0.0031 * minimapWidthCss`; Kreisradius `max(7, 13 * S * markerScale)` CSS-px, Schrift `max(10, 16 * S * markerScale)` CSS-px, `markerScale` erster Marker 1.0/weitere 0.9; Pulsradius-Zusatz `5 * S`, Verbindungsbreite `3.5 * S`, Ziffer weiß mit schwarzem Schatten, zentriert), erster Marker 1.0, weitere 0.9 Skalierung, expandierender Ring am ersten Ziel, Verbindungslinien Breite 3.5·S RGBA (255,148,23,120) bzw. (255,255,255,120); keine Pfeilspitzen | Backend-Command (reqwest, keine CSP-Änderung): `GET https://utils.iesdev.com/static/json/lol/junglePaths` → `[championKey][blue|red]` → `[{index,expected_time}]`; nur wenn eigener Spieler Smite trägt (`summonerSpells.*.rawDisplayName` enthält `SummonerSmite`), Map 11, Seite `ORDER→blue`, sonst `red`; Championkey aus `rawChampionName` (`game_character_displayname_<Key>`). Keine Rangkorrektur (Companion hat keine Ranganzeige-Einstellung dafür; Blitz-Heuristik unbelegt). Ausblenden: `gameTime > max(expected_time) + 45`. Camp-ID → Riot-Map11-Locator (Weltkoordinaten spec-jungle-route.md:221-235, ist-jungle-route.md:108): 1→OrderBlueBuff1, 2→OrderWolves1, 3→OrderVultures1, 4→OrderRedBuff1, 5→OrderGolems1, 7→ChaosBlueBuff1, 8→ChaosWolves1, 9→ChaosVultures1, 10→ChaosRedBuff1, 11→ChaosGolems1, 13→OrderOwlBear, 14→ChaosOwlBear; Projektion `u=x/14850, v=1-z/14850`. **Nicht** die Timer-Indizes aus `ui/minimap-timers.js` verwenden; IDs 6/12/15/16/17 (Objectives/Scuttle) werden nicht als Camp gezeichnet. Kein Fortschritt/„erledigt“ | neu |
| 7 | Inhibitor | OP.GG: sechs Anker (280er-Referenz, Tabelle spec-inhib §7.2), Formel `S=(M/6+1/2)·(7/18)·H`, `q=S/280`; Text weiß (fett), acht 1-px-Schatten `#1c1c1f`, Schriftgröße `10·q`, Labelbreite `24·q` zentriert, `m:ss` (Minuten ohne führende Null), bei 0 kein Text | Live Client `InhibKilled` mit `EventTime`; Deadline `EventTime + 300` (SR). **Zwei getrennte Parser**: (a) OP.GG-Präfixe `Inhib_TOrder_L{0,1,2}_P1_*`/`Inhib_TChaos_L{0,1,2}_P1_*` → Team ORDER/CHAOS, Lane L2=top/L1=mid/L0=bot; (b) bestehendes `Barracks_T([12])_([LCR])\d+` → T1=ORDER/T2=CHAOS, L=top/C=mid/R=bot (bestehende Companion-Semantik `ui/minimap-timers.js:56-57`). Unbekannte Form → verwerfen. ARAM (Map 12): bestehende Companion-Map-12-Anker, 300 s unverändert; ARAM-Aliasse `Inhib_TChaos_L1_P1_2432143522`/`Inhib_TOrder_L1_P1_196971597` → mid | ersetzen |
| 8 | Wards | OP.GG-Panel: je eigenem Teamspieler Champion-Icon + Zahl | Inventarrückgang Item **2055**: `used += max(0, prevCount − curCount)` je Spieler-Key, Poll-zu-Poll in derselben Session; Spieler mit Supportitem aus **[3865,3866,3867,3869,3870,3871,3876,3877]** (3868 nicht) → „—“ (dauerhaft für die Session); Beschriftung „Kontrollaugen verbraucht“ / „Control wards used“; neuer `sessionKey` → alle Zähler und Vorwerte löschen (spec-wards.md:72) | neu |
| 9 | Fullscreen | Overlay-Karte „Vollbild“ mit ehrlichem Hinweis + Borderless-Opt-in (bestehende Funktionen D-64), Erklärung warum | Michel (2026-10-16): **nur Fenster + Borderless-Hinweis**; nativer Renderer wird nicht erweitert, kein League-Zugriff | umsetzen (T3.4) |
| D | Overlay-Tab | 2-spaltiges Terminal-Kartengrid (Vorschau-SVG, Titel, Ein-Satz-Erklärung, Schalter, optional „Anpassen“-Disclosure), unter 900 px einspaltig | bestehende Adapter, keine neuen Commands | neu |

### 1.4 Loadscreen-Abnahmekriterien (aus spec-loadscreen.md §5.3 + Ursachen-Tabelle; alle verbindlich)

L1 Sichtbarkeit sofort bei LCU `GameStart`/`InProgress` (Lifecycle `active`), unabhängig von Session-REST/current-summoner/Spielerprofilen; Spielerdaten werden pro erfolgreichem Request inkrementell in derselben Generation/Revision veröffentlicht (`loadscreen_manager.rs:355-378,438-505`).
L2 Draft-Identität (eigene PUUID/Roster aus ChampSelect derselben Partie) wiederverwenden; fehlende Identität → nachladen und neu committen, nicht terminalisieren (`:315-354`).
L3 Ladeende **genau eine** Entscheidungsfunktion: explizites Live-Client-Event `GameStart` derselben Session (aus `allgamedata.events`) **oder** — wenn Companion erst während der Partie startet — erstes Live-Event mit `EventTime > 0` derselben Session. Positive `gameTime` allein beendet nicht. Die zweite `gamestats`-Startwahrheit (`:98-115,307-310`) wird entfernt (Clean Cutover); `live_client.rs:41-54,83` ruft dieselbe Funktion.
L4 Testfall „Uhr > 0 vor `GameStart`-Event“ → Loadscreen bleibt.
L5 `Reconnect` einheitlich in Phasenhandler, Session-Guard und Supervisor: Zustand `Reconnecting` behält offene Ladegeneration; bereits gestartete Partie bleibt terminal (`lcu_client.rs:510-511`; `:259-264,407-413`).
L6 Transport-/API-Fehler (LCU/Live-Timeout) sind kein Partieende; Ende nur bei `PreEndOfGame`/`EndOfGame`/`TerminatedInError`, neuer Partie, Nutzer-Opt-out oder Spielprozessende (Fensterklasse `RiotWindowClass` + PID nicht mehr vorhanden über ≥3 Prüfungen).
L7 Foreground-Verlust → `LoadingSuppressed` (nur Fenster hidden, Generation bleibt), Rückkehr → sofort wieder sichtbar; kein terminales `active:false` für Alt-Tab.
L8 Z-Order: Loadscreen-Fenster bekommt bei Show und bei jedem Foreground-Wechsel zurück zum Spiel `SetWindowPos(HWND_TOPMOST, …, SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE)` auch bei unveränderter Geometrie (Early-Return `:166-170` entfernen) plus zwei Nachpulse +150 ms/+400 ms (OP.GG O-M:54575-54601).
L9 Zustände `Disabled`, `LiveOnly`, `AlreadyStarted`, `UnsupportedLayout` werden im Snapshot als `reason` unterscheidbar gemeldet (kein stilles `null`).
L10 Design/Geometrie/Fonts/CSS in `ui/loadscreen.js`/`.html` unverändert (nur Steuerung/Replay-Logik).
L11 Standalone-Loading-Payload same-shape (Session-Envelope, `slot`, `self`).

## 2. Datenverträge (verbindlich für alle Tickets)

### 2.1 `live`-Event (Erweiterung, Besitzer T2.1) — rückwärtskompatibel

Bestehende Felder bleiben unverändert (`players[].itemGold`, `players[].position`, `events[].inhib`, `inventory`).
Neu:

```ts
mapNumber: number | null;                 // allgamedata.gameData.mapNumber
players: Array<{ /* bestehend: */ champion; team; position; level; respawn; itemGold;
  key: string;                            // stabiler Spielerkey in der Session: riotId, sonst riotIdGameName, sonst summonerName, sonst `${team}:${index}`
  isMe: boolean;                          // gleicher Match wie bestehender me_player
  championKey: string | null;             // rawChampionName ohne Präfix "game_character_displayname_"
  kills: number; deaths: number; assists: number;   // scores.*; fehlend → 0
  wardScore: number | null;               // scores.wardScore
  spells: [string | null, string | null]; // summonerSpells.summonerSpellOne/Two.rawDisplayName
  items: Array<{ id: number; count: number; slot: number }> | null;  // allPlayers[].items[] (itemID,count,slot); null = Quelle fehlt/kein Array (≠ leeres Inventar)
}>;
events: Array<{ /* bestehend */ id; name; time; dragon; inhib; killerTeam;
  inhibTeam: 'ORDER' | 'CHAOS' | null;    // normalisiert, siehe §1 Zeile 7 (zwei Parser)
  inhibLane: 'top' | 'mid' | 'bot' | null }>;
```

`minimap_events` reicht zusätzlich `InhibRespawned` durch, **nur** wenn `inhibTeam` und `inhibLane` nach denselben zwei Parsern belegt sind; dann beendet es einen laufenden Timer derselben Team+Lane. Nicht parsebar → ignorieren (Verwendung live unbestätigt, spec-inhib.md:87).
Kills je Team = Summe `players[].kills` je `team` (Frontend).

**Verbindliches Map-Konsistenzgate für neue Inhibitor-/Relikt-/Routenpfade:** Die fachliche Zulassung erfolgt ausschließlich über numerisches Live-Client-`mapNumber` (11 oder 12 je Feature). Zusätzlich muss das unverändert erhaltene, aufgelöste `mapId` exakt gleich sein; bei fehlendem, anders typisiertem oder abweichendem Wert keine neue Darstellung, kein Timerstart und keine Reliktaufnahme. `mapId` ersetzt niemals fehlendes `mapNumber`. Erst nach diesem Gate wird T1.2 mit seinem bestehenden `mapId`-basierten Geometrie-/Kalibrierkey aufgerufen; dessen API und persistierte Keys bleiben unverändert. Tests enthalten fehlendes `mapNumber`, Stringwerte und beide Abweichungsrichtungen.

### 2.2 `relic-timers`-Event (neu, Backend T2.5, Registrierung T2.9)

```ts
interface RelicTimersSnapshot {
  schemaVersion: 1; sessionKey: string | null; revision: number;
  status: 'off' | 'waiting' | 'needs_calibration' | 'tracking' | 'unavailable';
  reason: string | null;
  relics: Array<{ id: 'heal:1' | 'heal:2' | 'heal:3' | 'heal:4';
    state: 'present' | 'absent' | 'unknown';
    pickupGameTime: number | null;        // beobachteter Übergang present→absent (Spielzeit)
    nextSpawnGameTime: number | null;     // pickupGameTime + 2.5 + 90, sonst null
    assumption: 'wiki-beam-2.5s' | null }>;
  observedAtUnixMs: number | null;
}
```

Commands: `get_relic_timers_snapshot() -> RelicTimersSnapshot`, `set_relic_tracker_enabled({enabled}) -> RelicTimersSnapshot`.
Persistenz: `Storage` backend-owned Key `relicTracker_v1 = {enabled:boolean}` (Muster `jungleTracker_v1`), Default aus.

### 2.3 Jungle-Route (T3.1 Backend, T3.2 Frontend)

`get_jungle_route({championKey: string, side: 'blue'|'red'}) -> {status:'ok'|'unavailable', source:'blitz-junglePaths', fetchedAtUnixMs:number|null, steps:Array<{campId:number, expectedTime:number}>}`.
Backend-Fetch per bestehendem reqwest-Client (kein CSP-Eintrag nötig), Cache 30 min im Prozess; Fehler → letzter Cache, sonst `unavailable`.
Gating im Frontend: numerisches Map 11 (`mapNumber===11`) und strikt `mapId===mapNumber` gemäß §2.1 (fehlend/String/Widerspruch → keine Darstellung), eigener Spieler (`isMe`) hat `SummonerSmite` in `spells`, Seite aus `team`.

### 2.4 Overlay-Karten-Registry (T1.1)

`window.OverlayCards` (klassisches Skript, IIFE): `define(cardDef)`, `mount(hostEl)`, `bind(ctx)`, `refresh()`, `list()`.
`cardDef = {id, titleKey, descriptionKey, toggleId, renderPreview(host, helpers), readEnabled() -> boolean|null, writeEnabled(bool) -> Promise<boolean>, subscribe?(cb) -> dispose, renderDetails?(host)}`.

## 3. Wellen und Dateibesitz (Gate-A-Revision 1)

Regel: Jede gemeinsame Datei hat zu jedem Zeitpunkt genau einen Besitzer. Wellen laufen strikt nacheinander; innerhalb einer Welle
laufen Tickets mit Vorbedingung erst nach ihrem Vorgänger (Spalte „nach“). Neue Rust-Module deklarieren sich NICHT selbst in
`main.rs`/`lib.rs`; das macht das Integrations-Ticket der Welle. Neue Module werden bis dahin über `#[cfg(test)]`-Tests im Modul
selbst geprüft (`cargo test` kompiliert nur deklarierte Module → Integrations-Ticket deklariert, Orchestrator prüft danach).

### Welle 1 — Grundlagen
| Ticket | nach | Inhalt | Besitz (exklusiv) |
|---|---|---|---|
| T1.1 | — | Overlay-Karten-Modul + Terminal-Vorschauen der bestehenden 7 Module | `ui/overlay-cards.js`, `ui/overlay-cards.css`, `ui/tests/overlay-cards.test.mjs` |
| T1.2 | — | Gemeinsame Minimap-Geometrie (OP.GG-Formel, Anker-Projektion u/v, DPI, Flip, Map-11/12-Profile, Kalibrier-Vorrang) | `ui/minimap-geometry.js`, `ui/tests/minimap-geometry.test.mjs` |
| T1.3 | — | Loadscreen-Steuerung L1–L11 | `src-tauri/src/loadscreen_manager.rs`, `lcu_client.rs`, `live_client.rs` (nur Start-/Endentscheid-Pfad), `win_overlay.rs`, `state.rs`, `ui/tauri-types.d.ts` (nur `LoadingScreenSnapshot`), `ui/loadscreen.js` (nur Steuerung), `ui/tests/loadscreen.test.mjs`, `tools/standalone/backend.js` (nur Loading-Payload) |
| T1.5 | T1.1 | Overlay-Tab-Cutover | `ui/index.html`, `ui/main.js`, `ui/storage.js`, `scripts/build-standalone.mjs`, `ui/settings.css`, `ui/style.css`, `ui/i18n.js`, `ui/tests/settings-previews.test.mjs`, `ui/tests/feature-regressions.test.mjs`, `tests/preview/settings-previews.spec.js` (+Snapshots nur durch Orchestrator), `tests/preview/interaction-manifest.js`, `tests/preview/preview.spec.js` |

### Welle 2 — Features

Besitzreihenfolge über Wellen (Gate-A R16): T1.3 → T2.1 für `live_client.rs`, `tools/standalone/backend.js`; T1.3 → T2.9 für `state.rs`, `ui/tauri-types.d.ts`; T2.1 → T2.9 für `live_client.rs`, `ui/tauri-types.d.ts`, `tools/preview/*`, `tools/standalone/backend.js`; T1.5 → T2.9 für `ui/main.js`, `ui/index.html`, `ui/storage.js`, `scripts/build-standalone.mjs`, `ui/i18n.js`, `tests/preview/*`. Ein Ticket startet erst, wenn alle Vorbesitzer PASS haben.

| Ticket | nach | Inhalt | Besitz |
|---|---|---|---|
| T2.1 | T1.3 | `live`-Payload §2.1 | `live_client.rs`, `ui/tauri-types.d.ts`, `tools/preview/fixtures.js`, `tools/preview/mock-bootstrap.js`, `tools/standalone/backend.js` |
| T2.5 | — | Relikt-Erkennung Backend (`relic_vision.rs`, `relic_tracker.rs`), konsumiert `jungle_capture`-Aufnahme read-only | `src-tauri/src/relic_vision.rs`, `src-tauri/src/relic_tracker.rs` (neu); Ausnahme: genau die Deklarationszeilen `mod relic_tracker;` in `main.rs` und `pub mod relic_vision;` in `lib.rs` (sonst ist `cargo test relic` nicht ausführbar) |
| T2.7 | — | Augments Arena-PR Daten (AUG-01) | `augment_provider.rs`, `augment_overlay.rs`, `augment_selection.rs`, `src/fixtures/blitz-json-regressions.json` |
| T2.2 | T2.1 | Item-Value-Modul | `ui/item-diff.js`, `ui/item-diff.css`, `ui/tests/item-diff.test.mjs` |
| T2.3 | T2.1 | Wardcounter-Modul | `ui/ward-counter.js`, `ui/tests/ward-counter.test.mjs` |
| T2.4 | T2.1 | Inhibitor-Minimap-Modul | `ui/inhibitor-timers.js`, `ui/tests/inhibitor-timers.test.mjs` |
| T2.6 | T2.5 | ARAM-Heal-Modul Frontend | `ui/aram-heal-timers.js`, `ui/tests/aram-heal-timers.test.mjs` |
| T2.8 | T2.7 | Augments Darstellung (AUG-01/04/05/09) | `ui/augment-selection.js`, `ui/tests/augment-*.test.mjs`, `tests/preview/augment-source.spec.js` |
| T2.9 | alle | Integration Welle 2: Verdrahtung in Overlay, alte Inhib-/Heal-Pfade in `minimap-timers.js` entfernen, `mod`-Deklarationen, Commands/Event registrieren, Relikt-Worker-Start im Live-Poll, Bootloader/Standalone-Ketten, i18n, Settings-Karten der neuen Features, Mocks, Manifest, Preview-Szenarien | `ui/overlay.js`, `ui/overlay.html`, `ui/minimap-timers.js`, `ui/storage.js`, `scripts/build-standalone.mjs`, `ui/i18n.js`, `ui/main.js`, `ui/index.html`, `src-tauri/src/main.rs`, `lib.rs`, `live_client.rs`, `state.rs`, `tools/preview/*`, `tools/standalone/backend.js`, `tests/preview/*`, `ui/tauri-types.d.ts` |

T2.9-Besitzpräzisierung (Orchestrator, nach Abgleich T2.3 und `ui/shared.js:947-954`): zusätzlich `ui/shared.js` ausschließlich für den `wards`-Eintrag in `OVERLAY_PANELS` und die `wards_v1`-Präferenzadapter; konkrete Integrations-/Minimap-Node-Testdateien werden im Ticket benannt. Keine zweite Panelregistry und keine pauschale Testdatei-Übernahme. Nach T1.1/T1.5-PASS gehen `ui/overlay-cards.js` und `ui/tests/overlay-cards.test.mjs` sequenziell an T2.9 für Ward-/Heal-Karten und deren gemeinsame Adapter über; kein paralleler Kartenbesitzer.

### Welle 3
T3.1 Jungle-Route Backend (`src-tauri/src/jungle_route.rs`) ‖ T3.2 Jungle-Route Frontend (`ui/jungle-route.js`) ‖ T3.3 Ult-Planungsdokument (L-15, re-analyst, keine Codeänderung) ‖ T3.4 Fullscreen-Karte (Fenster + Borderless-Hinweis) → T3.5 Integration Welle 3 (gleiche Besitzliste wie T2.9).

### Welle 4
T4.1 Abschluss: README Commands/Events, i18n-Vollständigkeit, Preview-Szenarien je Feature, Manifest — Besitz wie T2.9.

### Akzeptanz, die jedes Integrations-Ticket zusätzlich erfüllt
- Neue UI-Skripte in `ui/storage.js` `ENTRYPOINTS` **und** `scripts/build-standalone.mjs` (`JS_FILES` + `chain([...])`) in korrekter Reihenfolge (Abhängigkeiten vor `overlay.js`/`main.js`).
- Jedes neue interaktive Element in `tests/preview/interaction-manifest.js` klassifiziert; `MAIN_TABS` unverändert.
- Mocks `tools/preview/mock-bootstrap.js` und `tools/standalone/backend.js` same-shape für jeden neuen Command/Event.
- i18n-Keys en/de/es/ko vollständig.
- Neue Commands im `invoke_handler!` und in `ui/tauri-types.d.ts`.

## 4. Verifikationsgrenzen

Ohne laufende Partie nicht endgültig prüfbar: Relikt-Erkennung (Pixel), Inhibitor-/Relikt-Anker-Pixelparität,
Loadscreen-Timing, Augment-Reroll-Latenz, Fullscreen. Diese werden mit synthetischen Fixtures und Preview
geprüft und im Abschlussbericht als „live offen“ ausgewiesen.
