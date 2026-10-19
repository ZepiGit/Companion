# Feature 7 — Inhibitor-Timer auf der Minimap

Stand: 2026-10-16. **Analyse, keine Implementierung und kein Ingame-Test.** Ziel: Countdown unmittelbar über dem jeweiligen Inhibitor, nicht ausschließlich im separaten `#timers`-Panel. Auftrag und Datenquellengrenzen: `BRIEF-RE.md:1-47`, `README.md:20-62` in diesem Ordner.

## 1. Zusammenfassung und Empfehlung

**Empfehlung [INFERENCE]: OP.GG als Layout-/Stilreferenz, Companion-Live-Events als Datenquelle.** OP.GG 3.1.4 enthält einen vollständig lesbaren Inhibitor-Renderer mit sechs festen Labelpositionen, einer Minimap-Skalierungsformel und `InhibKilled` aus der lokalen Live Client Data API. Es ist dafür kein GEP erforderlich. Blitz 3.0.9 bestätigt dagegen Settings, native Minimap-UI-Daten und Flutter-Inhibitor-Modelle; die sechs statischen Positionen und der Flutter-Zeichenstil konnten daraus nicht belastbar zurückgewonnen werden. Deshalb wäre Blitz für dieses konkrete Feature eine schlechter belegte Vorlage. Quellen: O1:4921-5120, O2:12468-12480,12595-12614,13350-13351; B1:281-286; B4/B5 unten.

**Wesentliche Abweichungen vom Companion-Ist:**

1. Companion kennt Map-11-Inhibitoren als sechs Ziele, hat dort aber jeweils `point: null`; ohne gespeicherte Kalibrierung erscheinen keine Labels. OP.GG liefert sechs feste 280er-Referenzpositionen. Quellen: C1:92-103,128-143,173-185; O1:4921.
2. Companion akzeptiert ausschließlich `Barracks_T([12])_([LCR])\d+`; OP.GG akzeptiert dagegen acht `Inhib_TOrder_…`/`Inhib_TChaos_…`-Präfixe, davon sechs SR- und zwei ARAM-Aliasse. Das ist ein **belegter Unterschied der akzeptierten Eingabesprachen**, noch kein Laufzeitnachweis, welche IDs die heutige Riot-Version tatsächlich liefert. Quellen: C1:21-24,55-60; C3:285-302; O1:5006-5020.
3. OP.GG setzt den Endzeitpunkt auf **Empfangs-Wanduhrzeit + Dauer**; Companion benutzt **EventTime + Dauer − gameTime**. Companion ist damit nicht als bloße 1:1-Kopie der OP.GG-Zeitlogik zu beschreiben. Quellen: O1:4998-5003,4882-4898; C1:26-30,55-60.
4. SR: OP.GG 300 s. ARAM/KIWI: OP.GG 250 s, Companion unverändert 300 s. **250 s ist hier zunächst Fremdprogrammverhalten, keine autoritative Riot-Regel für alle aktuellen Modi.** Keine automatische Übernahme für ARAM Mayhem ohne Regelbeleg. Quellen: O1:4998-5001; C1:59.
5. OP.GG: weißer fetter Text mit dunkler Kontur, kein aktiver Hintergrund. Companion: Consolas-Badge mit dunklem Hintergrund, Rahmen und Padding. Quellen: O1:4921; C4:303-306.

## 2. Quellen, Identität und Belegtypen

Alle Kürzel stehen für **absolute, read-only gelesene Snapshotpfade**; Zeilenangaben hinter dem Kürzel beziehen sich auf diese Datei, nicht auf alte Berichte.

| Kürzel | Quelle |
|---|---|
| O1 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/react/LoL.c4a25cd8.bundle.js` |
| O2 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/main/main.js` |
| O3 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/react/overlay.e6ae753e.js` |
| O4 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/react/OverlayLoLSettings.1938cf44.bundle.js` |
| B1 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/readable/src/gameHandlers/lol/overlaySettings.js` |
| B2 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/readable/src/gameHandlers/lol/constants.js` |
| B3 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/readable/src/gameHandlers/flatbuffers/index.js` |
| B4 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/native-reports/beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3/strings.json`, JSON-Pfad `.strings[]`, einzelne Records über `paddr` identifiziert |
| B5 | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/native-reports/60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1/strings.json`, JSON-Pfad `.strings[]`, `paddr` |
| BN | `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/original/resources/binaries/blitz_league.dll`, SHA-256 `beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3` |
| C1 | `ui/minimap-timers.js` im aktuellen Companion-Arbeitsbaum |
| C2 | `ui/overlay.js` im aktuellen Companion-Arbeitsbaum |
| C3 | `src-tauri/src/live_client.rs` im aktuellen Companion-Arbeitsbaum |
| C4 | `ui/overlay.html` im aktuellen Companion-Arbeitsbaum |

Versionen sind in `…/2026-10-10/OP.GG/reports/summary.json:1-20` mit 3.1.4 und `…/2026-10-16/Blitz/reports/summary.json:1-25` mit 3.0.9 dokumentiert. Die BN-/Flutter-Dateizuordnung stammt aus `…/2026-10-16/Blitz/reports/native-inventory.json:333-336,693-696`; Flutter-SHA-256: `60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1`.

### REA und Grenzen

- REA analysierte die vorhandene OP.GG-`decoded`-Struktur statisch: Parent-Evidence **`ev_06cc3cd891a040d82795dcdf9cfbd8e5aa7efc85f762aeaece35ce78aa9297c4`**, Verzeichnisdigest `55ddb5ad539cc4c921f029c07c00c952bc060a326fdfa5006533e252b2f39272`. Der erste MCP-Aufruf hatte einen 30-s-Transporttimeout; das später vorhandene Ergebnis wurde aus dem Ledger wiederverwendet, nicht erneut produziert. Die Summary-/Modulansichten sind groß und melden Ressourcen-/Semantikgrenzen. **Die konkreten Formeln und Eventzweige unten sind deshalb direkt an O1/O2-Zeilen belegt; aus dem unvollständigen Graphen wird keine Abwesenheit eines weiteren Pfads abgeleitet.** View-Evidence: `ev_ae124aa6f39e6a2984e5bf1c76859af35e422c9552d81328be299ad6da375d80`, Modulansicht `ev_6a366500f2606a34bbb7e571bb7924f75ef54208ce09e7538870f84937ef1dc0`.
- Vorhandene Blitz-REA-Evidence für `extracted/src/gameHandlers/lol`: **`ev_7762a639fd8c118ba99498426611a90f24434df80332743233673fbf0faa51cc`**, Summary-View **`ev_d25a19e2cadd180cb9cc736a12a7fb62c770de04234f1f7126a51e851006a41d`**. 14 relevante Dateien, 13 JS-Dateien geparst, keine Parsefehler; Anwendungsscope vollständig, Semantik dennoch `unknown` mit 2185 Unbekannten. Dies ist kein Flutter-/DLL-Verhaltensbeweis.
- Native Ergänzung: isolierter radare2 6.2.4, read-only auf BN; `aaa`, `axtj`, `pdc`. Es wurde kein geteilter REA-Native-Target umgebunden. Pseudocode ist abgeleitet, keine Originalquelle; Register-/Variablennamen sind nicht als verlässliche C++-Typen zu lesen. Reproduktionsanker sind BN-Adresse und Hash, nicht eine erfundene REA-ID. Relocation-Warnung im r2-Lauf; kein Anspruch auf vollständige indirekte Xrefs. Sitzungsoutput: `artifact://140` (nur ergänzend, nicht dauerhafter Repo-Beleg).
- Keine Fremdmodule ausgeführt, keine Installation verändert, keine Extraktion angelegt, kein League-/LCU-/Live-API-Zugriff. Statisch beschriebene Darstellung ist **nicht** live pixelverifiziert.

## 3. OP.GG-Verhalten

### Settings und Sichtbarkeit — Beobachtung

- Einstellungsname **`lol-inhibitor-timer`**, Featuregruppe `map`, Anzeigename `inhibitor-timer`; O1:13243-13245,13287; O4:610-614.
- Bei `InProgress` wird Sichtbarkeit über `!a && !I && !p && h["lol-inhibitor-timer"]` gesetzt. `a` ist der in diesem Zweig ermittelte TFT-Modus; `p` bezeichnet Swarm-Queues 1810/1820/1830/1840. `I` schließt JADE-/KIWI_JADE-Kontexte bzw. Queues 4300/4310/2450 aus. Lobby, EndOfGame und PreEndOfGame setzen `We(false)`. O1:12813,13219-13288,13295-13312.
- `Sn` wird bei `!D` montiert; `visible: Ke` kontrolliert `display: block/none`. Seine SR-Labelzweige verlangen `CLASSIC` oder `PRACTICETOOL`, ARAM-Zweige `ARAM` oder `KIWI`. Der Store-Key heißt `lol:game.mapId`, enthält hier aber diese **Strings**, nicht zwingend die numerische Map-ID 11. Nicht fälschlich `d === 11` in diesen Code hineinlesen. O1:4927-4935,5050-5064,5109-5120,14359-14366.
- Separate Hotkey-/Tab-/Focus-Prüfung findet sich **nicht im lokalen Sn-Renderer**; globale Overlay-Sichtbarkeit bleibt davon unabhängig. Die exakte Bedeutung von Root-`D` und aller nativen Fokuspfade ist hier nicht als vollständig nachgewiesen beansprucht. O1:14359-14366; O2:91841-91880.

### Timerdaten — Beobachtung

O1:4933 bindet `lol:game:live:event_data`. O2 ruft `callAPI("GET", "liveclientdata", "/eventdata")` auf, übernimmt `.data` und broadcastet `game:live:event_data`; Basis ist `https://127.0.0.1:2999/liveclientdata`. Der normale Pollpfad wartet nach Abschluss **2000 ms**, nicht garantiert exakt 2 s Start-zu-Start. Quellen: O2:12468-12480,12595-12614,13350-13351.

O1:4994-5020 verarbeitet nur Events mit `EventID > p.current`, aktualisiert die höchste gesehene ID, erkennt `InhibKilled` und gleicht das Zielfeld per `startsWith()` gegen die Tabelle in §7 ab. Kein `InhibRespawningSoon`- oder `InhibRespawned`-Fall existiert **in diesem Switch**. Deren Abwesenheit an dieser Stelle bedeutet nicht, dass Riot sie nicht liefert. O1:4994-5030.

**Auffällige Erstladebedingung:** `(Events.length >= 2 && p.current === -1) || (...)` überspringt bei mindestens zwei vorhandenen Events die gesamte Verarbeitung. Weil in diesem übersprungenen Zweig `p.current` nicht vorgerückt wird, kann der Erstladezustand bei weiterhin ≥2 Events bestehen bleiben. **[INFERENCE]: Ein spät gemounteter Renderer kann deshalb ohne Timer bleiben.** Das ist eine statische Codefolge, kein reproduzierter Laufzeitfehler; nicht als gewünschte Companion-Semantik übernehmen. O1:4985-5000.

## 4. Blitz 3.0.9 zum Vergleich

### Direkt beobachtete lokale Schnittstellen

- `JUNGLE.enabledKey = "isSummonersRiftJungleOverlayEnabled"`; zusätzlich `isJunglePathingDisplayOptionsSimpleEnabled` und `isSummonersRiftJungleOverlayAlwaysVisible`. Getter liefert `enable`, `displayOption`, `always_visible`, jeweils `|| false`. B2:7-10; B1:281-286.
- `getSettings()` setzt `overlay.jungle` über diesen Getter. Der Legacy-FlatBuffer serialisiert allerdings nur `FeatureTimer.createFeatureTimer(builder, overlay.jungle.enable, true)`: `displayOption` und der gelesene `always_visible`-Wert werden an dieser Stelle nicht übernommen. Rückparser ordnet `parsed.jungleTimers()` wieder dem Enabled-Key zu. B1:121-123; B3:106-107,265-267.
- B08 im älteren Bericht beschreibt eine Produktkarte „Camp- und Inhibitorrespawns“; das ist **historische Produkt-UI-Evidence**, kein erneuter 3.0.9-Ingame-Nachweis. Quelle: `docs/research/overlays/blitz.md:32-38,80`.
- Frisches Flutter-Inventar enthält `MinimapTimersOverlay` (B5 paddr 6024096), `MinimapTimersDisplay` (5775472), `liveMinimapTimersProvider` (4627520), `MinimapTimerState.inhibitor(position:` (6533536), `LiveInhibitorSnapshot(isAlive:` (6466352), `liveInhibitorsProvider` (6997760), `LiveMinimapPosition(x:` (6976256). Das belegt Modell-/Widgetnamen und eine Positionseigenschaft, **nicht** die aktuelle UI-Freigabe, Sekundenwerte oder Farben.

### Native Minimap-Geometrie statt behaupteter gemeinsamer cfg-Formel

- B4 paddr **1328240**, VA **0x180145070**: `ClientStates/Gameplay/UX/LoL/LoLMinimap/UIBase/Minimap/MinimapContent`; dazu `width`, `height`, `world_scale_x`, `world_scale_y` (B4 paddr 1328176/1328184/1328312/1328328).
- radare2 findet die Referenz auf diesen UI-Pfad in **BN `0x18003af73`**, Funktion **`0x18003aec0`**, aufgerufen aus `blitz_game_ui_manager` bei `0x18003fc48`. Die Funktion lädt für `x` einen Float aus `[rcx+rdi]`, konvertiert ihn nach Double und baut benannte Werte für `x`, `y`, `width`, `height`, `world_scale_x`, `world_scale_y`; dabei werden dynamisch aufgelöste Offsets und `Invalid offset name`-Fehlerpfade verwendet. Quelle: BN-Funktion `0x18003aec0`, insbesondere Blöcke `0x18003b064–0x18003b860`; B4 oben.
- Bridge-Aufbau **BN `0x18005c760`** benutzt Kanal **`league_of_legends/game_data/ui/snapshot`** (String-VA `0x180148bf8`, paddr 1343480) und Feld **`minimap`** (`0x180148c20`, paddr 1343520; Referenz `0x18005c9a2`). B4 an diesen Offsets; BN `0x18005c760`.
- **[INFERENCE]: Blitz übernimmt Minimap-UI-Geometrie aus nativ aufgelösten In-Process-UI-Daten**, statt ausschließlich aus Bildschirmhöhe, `MinimapScale` und `FlipMiniMap` einen Kasten zu schätzen. Dafür sprechen UI-Objektpfad, direkte Speicherfeldzugriffe, Offsetauflösung und UI-Snapshot-Kanal zusammen. Die Rekonstruktion aller Helfer-/Flutter-Transformationsfunktionen ist nicht vollständig; daraus wird keine vollständige Bildschirmprojektionsformel oder garantierte DPI-Einheit abgeleitet.

**Unbekannt:** sechs konkrete Blitz-Inhibitorpositionen, Welt→Minimap-Projektionsgleichung, Flutter-Zentrierung/Labeloffset, Schrift/Farben, genaue Respawn-/Vorwarnlogik und Timerdatenherkunft je Modellfeld. Benachbarte Strings `isAlive`, `deathTime`, `respawnTimer`, `position` (B4 paddr 1324200–1324272) allein schließen diese Lücken nicht. Nicht aus Stringnähe eine bestimmte 300-s-Implementierung oder einen Live-API-Datenfluss erfinden.

## 5. Datenquellen und Einstufung

| Quelle / Verwendung | Vorschlag | Begründung und Beleg |
|---|---|---|
| Live Client Data `/eventdata`, `InhibKilled`, `EventTime`, `EventID` | **erlaubt** | Lokale Riot-API; konkreter OP.GG-Transport belegt, Companion nutzt ebenfalls Eventzeit. O2:12468-12480,12595-12614,13350-13351; C3:285-302; `docs/DECISIONS.md:14-17`. |
| `InhibRespawningSoon` / `InhibRespawned` aus derselben API, sofern tatsächlich geliefert | **erlaubt**, konkrete Verwendung offen | Keine verborgene Quelle nötig. Der untersuchte OP.GG-Inhibitor-Switch nutzt sie nicht, aktueller Companion filtert sie aus. O1:5005-5030; C3:291-294. Verfügbarkeit/Payload nicht live geprüft. |
| `PersistedSettings.json → Game.cfg/HUD`, `MinimapScale`, `FlipMiniMap`; Bildschirm-/Fenstermaße | **erlaubt** für read-only Geometrie | O2:91938-92010; keine Auskunft über verborgene Spielzustände. Strikte Trennung zwischen Datei lesen und Datei ändern. |
| GEP / Overwolf Game Events Provider | **für Feature nicht erforderlich; pauschale Freigabe nicht belegt** | Positiver Datenfluss führt hier zur Riot-Live-API. Ein Anbieterpräfix/GEP-Paket allein wäre keine Quellenfreigabe. O1:4933; O2:12469,12600. Anbieter-Event nur übernehmen, wenn der konkrete Ursprung innerhalb D-01/D-04 belegbar ist; andernfalls nicht verwenden. |
| Blitz-native UI-/Objektoffset-Leser | **verboten zur Datengewinnung** [INFERENCE] | Obige BN-Analyse deutet auf In-Process-Zustand und Offsetzugriffe; D-65 erlaubt nur Ausgabe begrenzter Snapshots, keine verborgenen Spielzustände. `docs/DECISIONS.md:499-509`; BN `0x18003aec0`. |
| Eigener nativer DX11-Renderer mit fertigen erlaubten Label-Snapshots | **erlaubt-mit-D-65** | Renderer-Ausgabe getrennt von Spielzustandsbeschaffung; zuerst eigener Testprozess, dann autorisiertes Custom Game, keine Umgehung. `docs/DECISIONS.md:499-509`. |
| Sichtbare Minimapaufnahme / Kalibrierung | **erlaubt** | Alternative für tatsächliches Bildrechteck ohne native Spielfeldleser; erlaubter Beobachtungsweg im Auftrags-README:23-26. Aktuelles Companion-Kalibrierungsmodell: C1:128-143,241-251. |

## 6. Zustandsautomat und Respawn-Regeln

### Beobachteter OP.GG-Automat pro Inhibitor

| Zustand | Übergang | Ergebnis / Quelle |
|---|---|---|
| Initial `futureTimestamp=-1` | Mount | Kein Text, weil berechnete Restzeit 0 ist; höchste EventID zunächst −1. O1:4936,4944-4960,4882-4911. |
| Beliebig | Neuer passender `InhibKilled` mit höherer EventID und erfüllter Erstladebedingung | `deadline = Date.now() + duration*1000`; separater Slot je Inhibitor. O1:4985-5020. |
| Laufend | 1-s-Intervall | `max(0, round((deadline-now)/1000))`, Ausgabe `m:ss`. O1:4882-4911. |
| Laufend | Restzeit ≤0 | Interval stoppen, Text leer; Timer-DIV bleibt vorhanden. O1:4892-4911. |
| Laufend | Erneuter passender Kill mit höherer EventID | Deadline überschreiben, neuer Countdown. O1:4994-5020. |
| Beliebig | Setting/Phasengate aus | Container `display:none`; dadurch wird der interne Zeitstatus nicht ausdrücklich gelöscht. O1:5050-5060,13295-13312. |
| Beliebig | `InhibRespawningSoon` oder `InhibRespawned` | Kein eigener Übergang in diesem Switch. O1:5005-5030. |
| Beliebig | Unmount | Effect-Cleanup setzt EventID-Ref −1; Countdown-Effect räumt sein Intervall auf. O1:4974-4981,4897-4900. |

### Konstanten

| Konstante | Beobachteter Wert | Quelle / Abgrenzung |
|---|---:|---|
| SR-Inhibitor-Countdown | **300 s** | O1:4998-5000; nicht abhängig von Spielminute, Team oder wiederholtem Kill im gelesenen Zweig. |
| ARAM/KIWI-Inhibitor-Countdown | **250 s** | O1:4999-5000; nicht als heutige allgemeingültige Riot-Regel bestätigt. |
| Nexus-Turret-Countdown | 180 s | O1:5001,5023-5029; **nicht** mit Inhibitoren verwechseln. |
| Anzeigeintervall | 1000 ms | O1:4897. |
| Normale Live-API-Wiederholung | 2000 ms nach Abschluss | O2:12603-12614; dazu Request-/IPC-Latenz. |
| Vorwarnschwelle / Farbwechsel | **nicht vorhanden im Sn/Cn-Code** | O1:4874-5120. Kein belegtes „30 s rot“ von OP.GG. |

**[INFERENCE] für Companion:** EventTime-basierte Deadlines und Spieluhr beibehalten, statt OP.GGs Empfangszeitverschiebung oder Erstlade-Guard zu kopieren. Dadurch lassen sich vorhandene Eventhistorien ohne Neustart eines vollen 5-Minuten-Timers auswerten. Grundlage: C1:18-30 versus O1:4985-5003. Keine Daueranpassung aus unbekannten Modi ableiten; Map-/Modusvertrag gesondert festlegen.

## 7. Geometrie: sechs Labels und gemeinsame Minimapbasis

### 7.1 Was exakt belegt ist

OP.GG zeichnet keine neue Karte, sondern einen **280×280-Referenzcontainer** am unteren linken oder rechten Fensterrand. Die Koordinaten sind **Textlabel-Boxen über der bestehenden Minimap**, keine belegten Weltkoordinaten und keine automatisch exakt vermessenen Gebäudezentren. `.timer` ist 24 Referenzpixel breit und horizontal zentriert. `top` bezeichnet die obere Textboxkante; eine feste Textboxhöhe/Baseline definiert der lokale Stil nicht. Quelle: O1:4921-4924.

### 7.2 Map-11-Koordinatentabelle

Alle sechs Label-DIVs erscheinen bei `CLASSIC`/`PRACTICETOOL`. Quellen aller Rohpositionen: **O1:4921**; Ereigniszuordnung **O1:5006-5016**; JSX-Reihenfolge **O1:5061-5105**. Normierte Werte sind **[INFERENCE], reine Division der belegten CSS-Werte durch 280**, auf sechs Stellen gerundet.

| Team / Lane | akzeptiertes `InhibKilled`-Präfix | CSS-Klasse | left, top | Textmitte-X = left+12 | normierter Boxstart (u,v) | normierter Textanker (Mitte-X, obere Kante) |
|---|---|---|---:|---:|---|---|
| Blau / Top | `Inhib_TOrder_L2_P1_2669080337` | `blue-top` | 21, 202 | 33 | 0.075000, 0.721429 | **0.117857, 0.721429** |
| Blau / Mid | `Inhib_TOrder_L1_P1_2786523670` | `blue-middle` | 56, 207 | 68 | 0.200000, 0.739286 | **0.242857, 0.739286** |
| Blau / Bot | `Inhib_TOrder_L0_P1_2971077479` | `blue-bottom` | 61, 240 | 73 | 0.217857, 0.857143 | **0.260714, 0.857143** |
| Rot / Top | `Inhib_TChaos_L2_P1_2351107073` | `red-top` | 196, 26 | 208 | 0.700000, 0.092857 | **0.742857, 0.092857** |
| Rot / Mid | `Inhib_TChaos_L1_P1_1931666598` | `red-middle` | 202, 61 | 214 | 0.721429, 0.217857 | **0.764286, 0.217857** |
| Rot / Bot | `Inhib_TChaos_L0_P1_2116220407` | `red-bottom` | 236, 66 | 248 | 0.842857, 0.235714 | **0.885714, 0.235714** |

ARAM-Aliasse: `Inhib_TChaos_L1_P1_2432143522` geht auf denselben roten Mid-Timer; `Inhib_TOrder_L1_P1_196971597` auf den blauen Mid-Timer. Die **ARAM-Labelkoordinaten sind aber andere**: `aram-blue left63 top198`, `aram-red left195 top71` in derselben 280er-Basis. Deshalb nicht die Mid-SR-Koordinaten für Map 12 wiederverwenden. O1:4921,5017-5018,5109-5120.

### 7.3 Exakte OP.GG-Formel und Einheitentrennung

**Beobachteter Quellcode:**

```js
u((((1 / 6) * t + 0.5) * (0.3888888888888889 * r)) / 280 / a);
```

`t = minimapScale`, `r = height`, `a = scaleFactor`; Ergebnis wird als CSS-`zoom` verwendet. `flipMiniMap === "1"` setzt `left:0`, sonst `right:0`; Container immer `bottom:0`, `zIndex:-1`. Quellen: O1:4927-4932,5033-5060.

Der Root-Container verwendet **Breite `dn/yn`, Höhe `mn/yn`**. Die `lol-overlay-skill-size`-Nachricht liefert `width`/`height` aus den erkannten Gamewindowmaßen und `scaleFactor` separat; die Nachricht trägt auch `GlobalScale`, dieser Wert wird aber **nicht an Sn übergeben**. Quellen: O1:13484-13508,13977-13988,14359-14366; O2:91938-92010.

**[INFERENCE] algebraisch äquivalente Referenzrechteck-Formel** unter genau diesem Koordinatenvertrag:

```text
W = gemeldete rohe Gamewindowbreite
H = gemeldete rohe Gamewindowhöhe
D = scaleFactor
M = numerischer HUD/MinimapScale-Wert
F = (FlipMiniMap ist der String "1")
S = (M/6 + 1/2) * (7/18) * H
q = S / 280                    // physische Referenzpixel-Skalierung
zoomCSS = q / D

Rphys.width  = S
Rphys.height = S
Rphys.left   = F ? 0 : W-S
Rphys.top    = H-S

Rcss = Rphys / D                // komponentenweise im Overlayroot
labelBoxLeftPx = Rphys.left + left280*q
labelBoxTopPx  = Rphys.top  + top280*q
labelCenterXPx = Rphys.left + (left280+12)*q
```

Alle Positionen zunächst **fensterlokal**; für Desktopkoordinaten den tatsächlichen Gameclient-Ursprung addieren. Die Formel setzt voraus, dass `W/H` und Ursprung denselben Client-/Pixelraum beschreiben. Fensterrahmen-/Borderless-/Multi-Monitor-Offsets sind damit nicht automatisch gelöst. Die physische Form ergibt sich aus der gezeigten Root-/DPI-Aufteilung; sie ist keine separat live gemessene Riot-Minimapfläche.

**Rechenbeispiel [INFERENCE]:** `H=1080, M=1, D=1` ergibt `S=280`; bei `W=1920` also rechts `R=(1640,800,280,280)`, links `R=(0,800,280,280)`. `M=0` ergibt bei 1080 Zeilen 210 px, `M=3` 420 px. Das sind Auswertungen der OP.GG-Formel, **keine Behauptung über zulässige Slidergrenzen**. Quellen der Konstanten: O1:4921,5035.

### 7.4 HUD-Scale, Flip, Auflösung und gemeinsame Nutzung mit Feature 1

- **GlobalScale:** kein Faktor in Sn und nicht als Prop vorhanden. Eine zusätzliche HUD-Skalierung hier hineinzumultiplizieren wäre nicht OP.GG-Parität. O1:5033-5038,14359-14366. Andere HUD-Widgets verwenden GlobalScale, das überträgt sich nicht auf dieses Feature.
- **Flip:** ändert linkes/rechtes Docking, nicht die sechs internen u/v-Koordinaten. Es gibt keine Spiegelung `u→1-u` und keine Teamrotation in Sn. O1:5040-5060 und unveränderte Label-DIVs 5061-5120.
- **Auflösung:** Höhe bestimmt Größe; Breite nur rechtes Docking über den Root-Rand. Kein lokales Seitenverhältnis-/Ultrawide-Extra in Sn. O1:5035,5054-5058; Root13977-13988.
- **DPI:** vorhandener Divisor ist `scaleFactor`, kein zweites pauschales `devicePixelRatio`. Nicht beide unbesehen anwenden. O1:5035,13982-13983.
- **Einstellungsquelle:** OP.GG liest `config/PersistedSettings.json`, sucht darin `files[name="Game.cfg"].sections[name="HUD"]`, und übernimmt `GlobalScale`, `FlipMiniMap`, `MinimapScale`. Es ist **kein direkter ini-read von game.cfg in diesem Pfad**. O2:91938-91979; separater Settingsreader55020-55119.
- **Feature 1:** OP.GGs Heilrelikt-Renderer verwendet ebenfalls eine 280×280-Basis (O1:5596) und dieselbe Zoomgleichung mit Höhe/MinimapScale/DPI (O1:6054ff). **[INFERENCE]: gemeinsamer Geometrievertrag ist sinnvoll**, aber Reliktkoordinaten und Map-12-Labeloffsets bleiben feature-/mapspezifisch. Keine gemeinsame Blitz-cfg-Formel behaupten: dessen nativ gelesene UI-Snapshotbasis ist anders (§4).

**Grenze der Genauigkeit:** Ein am Fensterrand liegender OP.GG-Referenzcontainer ist nicht automatisch der innere Kartentexturbereich, den Companion bisher kalibriert. Bestehende Kalibrierungsanker dürfen deshalb nicht ohne Umrechnung gegen obige 280er-Labelanker ausgetauscht werden. C1:136-142 enthält z. B. ein gemessenes Map-12-Rechteck mit Rändern `(2164,1042,381,383)`, nicht einen bündigen `S×S`-Kasten. Die unterschiedliche Definition erklärt mögliche systematische Pixelversätze, sie darf nicht mit „ungenauem Gebäudezentrum“ verwechselt werden.

## 8. Stilwerte, Assets und Interaktion

### OP.GG — Beobachtung

| Eigenschaft | Wert | Quelle |
|---|---|---|
| Basisschriftgröße | **10 px vor `zoom`** | O1:4921 |
| Gewicht / Farbe | **bold, #fff** | O1:4921 |
| Schriftfamilie | lokal nicht überschrieben; globaler Overlay-Body **Roboto, sans-serif** | O1:4921; O3:2221 |
| Textkontur | acht Schatten, `rgb(28,28,31)` = #1c1c1f, Richtungen (−1,−1),(0,−1),(1,−1),(1,0),(1,1),(0,1),(−1,1),(−1,0), Blur0 | O1:4921 |
| Hintergrund | kein aktiver Background; `rgba(0,0,0,.5)` ist nur auskommentiert | O1:4921 |
| Rahmen / Padding / Radius | nicht im lokalen Stil gesetzt | O1:4921 |
| Labelbreite | 24 Referenzpx, flex justify-content:center | O1:4921 |
| Format | **m:ss**, Sekunden zweistellig, Minuten ohne erzwungene Zweistelligkeit, z. B. `5:00`, nicht `05:00` | O1:4904-4911 |
| Ende | bei0 kein Text, kein „0:00“ | O1:4904-4905 |
| Eigene Animation / Klickhandler | keine im Inhibitor-Renderer | O1:4921-5120 |

**[INFERENCE]:** Schriftgröße in physischen Pixeln ist `10*q`; Schattenoffsets skalieren mit q. Roboto ist die globale Defaultfamilie, aber der tatsächlich auf dem Rechner gerenderte Font ist ohne Fontload-/Runtime-Evidence nicht garantiert. Es ist kein spezielles Inhibitor-SVG oder Icon für diese Labels nötig: JSX rendert Text. Quellen: O1:5061-5120; O3:2221.

**Übernehmbar gemäß Auftrag:** Geometriekonstanten, Formatierungslogik und CSS-Struktur mit Herkunft. Nicht nötig: fremde DLLs, Flutter-Snapshots oder Spielobjektoffsettabellen übernehmen. Für identischen Font kann eine eigenständig korrekt lizenzierte Roboto-Datei eingebunden werden; hier wurde kein Font kopiert oder dessen Dateiliste als vollständig auditiert. Grenze: `README.md:27-28`; O1:4921-5120.

## 9. Companion-Ist: präziser Abgleich

| Aspekt | Aktuell im Arbeitsbaum | Abweichung / Quelle |
|---|---|---|
| Gemeinsame Timerquelle | `overlay.js.timerRowsData()` delegiert an `MinimapTimers.timerRowsData()` | `#timers` und Minimap teilen inzwischen die Logik; nicht mehr zwei isolierte 300-s-Implementierungen. C2:394-395,452-462; C1:12-65. |
| Eingabefilter | `InhibKilled`, plausibles EventTime, Barracks-Regex | Native Backend reicht `InhibKilled`-String unverändert weiter; OP.GG-Aliasnamen fehlen. C3:285-302; C1:18-24,55-60. |
| Zeit | letzte Killzeit pro Inhibitor; `e.time+300-now`, ceil auf Sekunden | Kein Respawn-Soon-/Respawned-Clear; OPGG nutzt round und Wanduhr ab Empfang. C1:26-30,55-60; C3:291-294. |
| SR-Ziele | sechs IDs `inhib:T1:L/C/R`, `inhib:T2:L/C/R`, alle `point:null` | Kein automatisches SR-Ankerlayout. C1:92-103. |
| Defaultkalibrierung | ausschließlich `12:Default:2560:1440:1470:550:0`, zwei Inhibitor-Centeranker | Andere Auflösung/GlobalScale/MinimapScale/Seite verlangen eigenen Datensatz. C1:113-143. |
| Koordinaten | `client.x + rect.x + anchor.x*rect.width`, analog y | Kalibrierung und Ursprung, keine OP.GG-Größenformel. C1:128-143,180-185. |
| Sichtbarkeit | enabled/hold/visible, frische Live-Payload <1200ms; Geometrie muss gültig sein | Bewusst strenger als lokaler OP.GG-Sn-Countdown. C1:4,146-172; C2:901-907. |
| Modusfilter Minimap | Map11 CLASSIC, Queues400/420/430/440/490/700; Map12 ARAM/KIWI,450/720/2400/3270; Terrain Default | Nicht pauschal alle Maps/Swiftplay freigeben. C1:15-17,170-172. |
| Badge | translate(−50%,−50%), #050607,1px #8c8c8c,600 12px/1.4 Consolas,padding1px4px | OP.GG-Textanker hat obere Kante statt vertikale Mitte; blindes Wiederverwenden erzeugt Höhenversatz. C4:303-306; O1:4921. |
| Native Ausgabe | `publish_native_overlay_minimap` erhält Darstellungssnapshot | Eigenständige Ausgabe, keine Freigabe neuer Spieldatenquellen. C2:909-919; D-65. |

## 10. Übernehmbare Originalstellen

**Geometrie / Wortlaut**, O1:5033-5038:

```js
(0, i.useEffect)(
  function () {
    u((((1 / 6) * t + 0.5) * (0.3888888888888889 * r)) / 280 / a);
  },
  [t, r],
),
```

**Flip / Wortlaut**, O1:5040-5045:

```js
(0, i.useEffect)(
  function () {
    f("1" === o);
  },
  [o],
),
```

**CSS-Ausschnitt aus dem Literal**, O1:4921 (Escape-Newlines für Lesbarkeit aufgelöst; Inhalt unverändert):

```css
.timer {
  width: 24px;
  display: flex;
  justify-content: center;
  position: absolute;
}
.blue-top {
  left: 21px;
  top: 202px;
}
```

**Original-Minuten-/Sekundenformatierung**, O1:4908-4911:

```js
Math.floor(a / 60).toFixed(0),
":",
(e = a % 60) < 10 ? "0" + e.toString() : e.toString(),
```

**Nicht blind übernehmen [INFERENCE]:** `[t,r]` enthält nicht `a`, obwohl die Formel `a` liest; eine alleinige DPI-Änderung wäre im lokalen Effect kein Neuberechnungsauslöser. Empfangs-Wanduhrdeadline und Erstlade-Guard sind ebenfalls nicht als robuste Zielsemantik empfohlen. Quellen: O1:5033-5038,4985-5003.

## 11. Erlaubte Alternative und Umsetzungskontrakt

**Vorschlag [INFERENCE], keine bereits implementierte Funktion:**

1. Bestehende Live-Client-Events, Sessionbindung und EventTime beibehalten; die acht belegten OP.GG-Präfixe explizit auf Team/Lane abbilden, die bisherigen Barracks-IDs nicht durch mutmaßliche IDs ersetzen. Grundlage: O1:5006-5020; C1:18-30; C3:285-302.
2. Eine gemeinsame Minimap-Geometrie für Feature1/7 berechnen, mit klarer Unterscheidung zwischen **OP.GG-Referenzcontainer** und **verifiziertem inneren Kartenrechteck**. Oberflächliche Formelparität ist noch keine Pixelabnahme. Grundlage: O1:4921,5035,5596,6054ff; C1:136-142.
3. Für Map11 die sechs **Labelanker** aus §7 verwenden; Ziel-Stil mit `translateX(-50%)` bzw. äquivalenter Linksberechnung, nicht Companions bisheriges vertikales Zentrieren ungeprüft weiterverwenden. Grundlage: O1:4921; C4:304.
4. PersistedSettings/game.cfg nur read-only lesen; bei ungesicherter Geometrie weiter Kalibrierung bzw. sichtbare WGC-Minimapvermessung statt native Spielobjektleser benutzen. Grundlage: O2:91938-91979; C1:128-143; Auftrags-README23-28.
5. Native Fullscreen-Ausgabe nur mit erlaubten fertigen Markern und unter D-65; keine Blitz-Offsetzugriffe, kein fremder Injektor. Grundlage: `docs/DECISIONS.md:499-509`; BN0x18003aec0.

## 12. Offene Fragen und Abdeckungsstatus

| Analysefrage | Status | Konkrete Grenze / nächster zulässiger Beleg |
|---|---|---|
| OP.GG Settings, Renderer, erlaubter Live-Event-Pfad | **beantwortet, statisch** | O1/O2 oben; kein GEP erforderlich. |
| Sechs OP.GG-SR-Koordinaten, Normierung, Größe, Seite, HUD-Faktor | **beantwortet, statisch** | §7; Textlabelanker, keine angeblichen Weltzentren. |
| OP.GG Stil und Respawnregeln | **beantwortet, statisch** | §6/8;250ARAM ist Fremdimplementierung, nicht Riot-Regelbestätigung. |
| Blitz Settings, native Geometriepfad, Inhibitor-Modelle | **teilweise beantwortet** | §4; native UI-Auflösung belegt, vollständiger Flutter-Endpfad offen. |
| Blitz sechs Koordinaten, Zeichenstil, exakte Timerberechnung | **unbekannt** | Benötigt gezielte Flutter-AOT-Dekomposition bzw. autorisierte sichtbare Ingame-Evidence; nicht aus Stringinventar ableitbar. |
| Tatsächlich maßhaltiges Minimap-Innenrechteck bei jedem HUD/DPI/Windowmode | **nicht runtime-verifiziert** | Eigener Rendering-/Geometrietest; später ausschließlich autorisiertes Custom Game, kein League-Start in diesem Auftrag. |
| Riot-aktuelle250/300s-Regel aller ARAM/KIWI-Terrains | **offen** | Autoritative modusspezifische Daten/Regel oder zulässige Eventzeitmessung; vor Änderung an Companion abstimmen. |
| Aktuell gelieferte Riot-ID-Varianten und Respawn-Event-Payloads | **offen** | Redigiertes autorisiertes Live-API-Eventfixture; keine beliebigen Namen aus anderen Anbieterformaten postulieren. |

**Fragen an den Orchestrator:** Soll ARAMs abweichende250-s-Regel erst nach separatem Riot-Beleg übernommen werden (empfohlen)? Soll die gemeinsame Geometrie intern ausdrücklich `referenceRect` statt `mapContentRect` heißen, um den belegten Bezugraum nicht mit bisherigen Kalibrierungen zu vermischen? Diese Entscheidungen blockieren die vorliegende Map-11-Analyse nicht; sie verhindern ungesicherte Folgeschritte.

**Lieferumfang:** ausschließlich diese Spec. Verwendete Arbeitsquellen: vorhandener OP.GG-Snapshot2026-10-10, Blitz-Snapshot2026-10-16 und aktueller Companion-Arbeitsbaum; kein neuer Extraktionsordner. Keine Builds/Tests/Linter ausgeführt, da reine Untersuchung. Keine offenen Behauptungen als bestätigt verkauft; verbleibende Lücken sind oben einzeln benannt.
