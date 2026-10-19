# Feature 4 · loadscreen — technische Ladebildschirm-Steuerung

Stand: 2026-10-16. Auftrag: **Design bleibt unverändert**. Diese Spec beschreibt ausschließlich Steuerung, Datenlebensdauer und Ausgabezuverlässigkeit; keine Umsetzung, keine Änderung fremder Installationen, keine gestartete App/Partie, keine Laufzeitverifikation.

## Quellenkonvention und Untersuchungsgrenze

Jede Kurzquelle unten ist ein vollständiger Snapshot-Pfad mit stabilen Zeilen in dessen `readable/`-Fassung; Companion-Pfade sind relativ zur Arbeitskopie `C:\Users\miche\Desktop\Companion - Kopie`. Die alten S1–S12-Zeilen aus der Vorarbeit für Blitz 3.0.7 werden **nicht** als Beleg für 3.0.9 verwendet.

| Kürzel | Vollständiger Pfad |
|---|---|
| B-N | `2026-10-16/Blitz/readable/src/native.js` |
| B-U | `2026-10-16/Blitz/readable/src/native-utils.js` |
| B-C | `2026-10-16/Blitz/readable/src/constants/index.js` |
| B-L | `2026-10-16/Blitz/readable/src/gameHandlers/lol/index.js` |
| B-V | `2026-10-16/Blitz/readable/src/gameHandlers/lol/liveClient.js` |
| B-M | `2026-10-16/Blitz/readable/src/gameHandlers/gameManager.js` |
| B-O | `2026-10-16/Blitz/readable/src/overlay/internal/overlay-manager.js` |
| B-I | `2026-10-16/Blitz/readable/src/injection-manager.js` |
| B-H | `2026-10-16/Blitz/readable/src/gameHandlers/lol/messageHandler.js` |
| O-M | `2026-10-10/OP.GG/readable/assets/main/main.js` |
| O-R | `2026-10-10/OP.GG/readable/assets/react/LoL.c4a25cd8.bundle.js` |
| C-M | `src-tauri/src/loadscreen_manager.rs` |
| C-L | `src-tauri/src/lcu_client.rs` |
| C-V | `src-tauri/src/live_client.rs` |
| C-W | `src-tauri/src/win_overlay.rs` |
| C-G | `src-tauri/src/game_watcher.rs` |
| C-F | `ui/loadscreen.js` |

Native Identitäten: Blitz `original/resources/binaries/blitz-overlay.dll`, SHA-256 `f20f03f72727433d2a8870beb55545c605d39989337f5e81c80ffe6603ae0ddd`; `blitz_league.dll`, SHA-256 `beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3`; `blitz_core.node`, SHA-256 `b44f89d7261f3b1a197d944196f4c0cbdad254a6e7c8ad241d52d8bd71b78c60`. Zuordnung: `2026-10-16/Blitz/reports/native-inventory.json:273-285,333-345` und entsprechende JSON-Einträge für `blitz-overlay.dll`. OP.GG `original/owutility.dll`: SHA-256 `8a209e4a0381171f621166284beb0a726cb44a0c6969cc6cba750134438a891f`, Inventar `2026-10-10/OP.GG/reports/native-inventory.json:123-135`.

**REA:** Analyse des extrahierten LoL-Verzeichnisses endete im MCP-Transport nach 30 s; anschließende Evidence-Summary lieferte keine passenden Records. Eine kleinere Analyse des Electron-Verzeichnisses gelang: Parent `ev_31a5182b58b059ce17049a1a45a030e276aa35b24562e57ce1329afc40fb8cf5`, Summary `ev_cac012ae74bd222ec0a8ca40412cae8bc940d62df224630bd03718fbdb707c6c`. Sie belegt inert geparste Artefakte, **nicht Laufzeit**; semantische Coverage ist `unknown` mit 6965 unbekannten Beziehungen. Die Modulansicht `ev_97ac13f0d32d1c3bbb47b85e7d53ba58045bbbcddfbdced2ec69da579ca5da8f` enthält TFT-Module, deshalb wird sie nicht als LoL-Loadscreen-Verhaltensbeweis missbraucht. Die konkreten Aussagen stützen sich auf die unten gelesenen shipped-JS-Stellen und isolierte, read-only radare2-Disassembly. Deren VA/File-Offsets sind **keine REA-Evidence-IDs**. Keine eigene native REA-Session geöffnet oder umgebunden.

## 1. Zusammenfassung und Empfehlung Blitz vs. OP.GG

**Empfehlung: Blitz' Trennung von Spiel-/Renderbindung und Ladeende übernehmen, OP.GGs API-Event-Ladeende als zusätzlichen Vergleich verwenden; weder Fremd-DLL noch deren Spielzustandsabgriff übernehmen.**

- **Beobachtung:** Blitz startet den Legacy-Web-Loadscreen über native Spielfensterereignisse, Readiness, Injektions-ACK und Offscreen-Rendering. Es ist kein normal über das Spiel gelegtes Electron-TOPMOST-Fenster. B-N:19-49; B-M:644-678,361-417; B-O:151-185,357-360,429-452.
- **Beobachtung:** Auf Map 11 beendet das konkrete Live-Client-Event `GameStart` den Loadscreen; nicht `gameTime > 0`, nicht bloße API-Erreichbarkeit, nicht fertig geladene Spielerstatistiken. B-V:146-176. Zusätzlich ist ein nativer Close-Pfad belegt, siehe §2.4; damit ist die Vorarbeit „S5 186–200“ für 3.0.9 präzisiert, nicht nur umnummeriert.
- **Beobachtung:** OP.GG Legacy signalisiert Ladeende bei `eventdata.Events.length > 0`, nachdem `allgamedata` erreichbar wurde. Es gibt im untersuchten Pfad keinen spezifischen `GameStart`-Namenscheck. O-M:13810-13879.
- **[INFERENCE] Genauigkeit:** Ein explizites Start-Event ist semantisch näher am gewünschten Übergang als eine positive Uhr. Die beobachteten Anwenderfehler lassen sich aber ohne autorisierte zeitkorrelierte Aufnahme nicht abschließend einem einzelnen Trigger zuordnen. Diese Spec nennt deshalb konkrete Codeursachen bzw. reproduzierbare Bedingungen, nicht erfundene Live-Beweise.
- **Aufwand/UX:** Companion hat Generation/Revision, LCU-REST/WS, Foreground-Hook und Clientbereichsgeometrie bereits. Diese Flächen gezielt korrigieren, statt Design/Frontend neu zu bauen. Für exklusives Vollbild ist Ausgabe ein gesondertes D-65-Problem, nicht durch kürzere LCU-Polls lösbar. C-M:23-40,119-181; C-L:436-445,487-528; C-W:20-22,242-288.

## 2. Blitz-Verhalten — 3.0.9, ausdrücklich zwei Rendererpfade

### 2.1 Was den Loadscreen tatsächlich startet

1. `src/index.js` erstellt **nicht selbst** den Loadscreen. Es delegiert an `blitz-entry`; dieser ruft `createWindow(initialURL)` für die Haupt-App. Native Callbacks werden in `createWindow` einmal unter Windows registriert. Quellen: `2026-10-16/Blitz/readable/src/index.js:18-25`, `.../src/blitz-entry.js:321-322`, `.../src/createWindow.js:282-285,433-434`.
2. `registerGameEvtCallbacks()` ruft `getBlitzCore().RegisterGameEvtCallbacks(...)` auf; `onGameWindowEvt`, `onGameLaunched`, `onGameExited` werden zu `GAME_WND_EVT`, `GAME_LAUNCHED`, `GAME_EXIT`. **Wichtige Attribution:** Das ist `blitz_core.node`, nicht direkt `blitz_league.dll`: B-N:19-49; B-U:42-43. Native Stringbelege im Core: `RegisterGameEvtCallbacks` File-Offset 610656, `game_evt_listener::RegisterGameEvtCallbacks` 607240.
3. Registrierung verwendet die Titel-/Prozesslisten: LoL-Titel `League of Legends (TM) Client`, Prozessname `League of Legends.exe`. **Nicht behaupten, dass LoL ausdrücklich als Prozessregex registriert wird:** `GAMES_PROC_REGEX` enthält nur andere Sonderfälle; LoL fällt in B-N auf den leeren String zurück. B-C:20-21,40-64; B-N:9-13. Core importiert `EnumWindows`, `GetClassNameW`, `FindWindowW`, `CreateToolhelp32Snapshot`; reine Imports beweisen keine konkrete Filterkombination (Core `metadata.json`, gleichnamige Import-Einträge).
4. `GAME_WND_EVT` führt initial `isReady()` aus. Bei `false` wird `bJustLaunched` wieder gesetzt; ein späteres Fensterereignis kann erneut versuchen. Danach wird `wndAttributes.win_id` gespeichert und `onGameLaunched` ausgeführt. B-M:644-678. Es existiert **kein expliziter `phase == GameStart || phase == InProgress`-Gate** in diesem Startpfad. LCU ist ein Readiness-/Kontextabruf, kein hier bewiesener WS-Show-Trigger: B-L:230-305; B-M:644-678.
5. Readiness liest `/lol-gameflow/v1/session` und `/lol-gameflow/v1/spectate`, lehnt HTTP-Fehler, Spectate und fehlende Elevationsrechte ab. B-L:238-284. Die Daten werden nicht erst durch Live-API-Erreichbarkeit freigegeben.
6. Vor der Injection prüft Blitz am Ziel **Sichtbarkeit und Responsivität**, aber verlangt keinen Foreground: Fenster sichtbar und Breite/Höhe >1; 2000 ms stabil sichtbar, dann 1000 ms stabil responsiv, Prüfung alle 500 ms. `dllToInject.requireForeground=false`, erforderliche Module `dxgi.dll` und `ws2_32.dll`, Modus `all`. B-M:544-585; B-L:97-102. Unter idealen, dauerhaft stabilen Bedingungen ergibt die Reihenfolge ungefähr drei Sekunden Readiness-Wartezeit; das ist eine **[INFERENCE]**, keine gemessene Anzeige-Latenz.
7. Erst das Ein-Byte-IPC-ACK markiert Injection als erfolgreich, stoppt den Retry und startet bei weiterhin erlaubtem Legacy-Electronoverlay dessen URL. B-M:361-417. `getOverlayURL()` liefert `/lol/overlay/loading-screen?overlay-route=true`. B-L:502-509.

### 2.2 Eligibility und Modi

| Fall | Beobachtung und Quelle |
|---|---|
| Legacy an | `isLoadingScreenOverlayEnabled ?? true`; B-L:218-219. |
| Beta/New Overlay | `optedIntoBeta === true` schaltet **diesen** Electronpfad aus; anderer DLL-/Flutterpfad wird gewählt. B-L:85-105,191-196; B-I:17-20. Keine Schlussfolgerung „Beta hat daher keinen Loadscreen überhaupt“. |
| Replay | Legacy aus, wenn `gameflowResponse.gameClient.running` fehlt/falsch ist; der Code bezeichnet diesen Guard als Replay-Erkennung, keine unabhängige Replayvalidierung. B-L:197-204. |
| Spectate | Bereits `isReady` lehnt `spectateResponse === "true"` ab; zusätzlich Eligibility-Guard. B-L:205-211,270-273. |
| Custom | Nicht-Canary Legacy deaktiviert bei `gameData.isCustomGame`; B-L:213-215. Custom-Testfähigkeit von Companion darf nicht blind dadurch abgeschaltet werden. |
| TFT | Delegation eigener Handler, nicht Gegenstand dieser LoL-Spec. B-L:192-193,287-292. |
| Reconnect | Kein separater LCU-`Reconnect`-Automat in B-L/B-M belegt. Neuer Fenster-/Prozesslauf kann den Initialpfad erneut betreten; Verhalten bei identischem weiterlebendem HWND ist ohne Laufzeit/weiteren nativen Callgraph unbekannt. B-M:644-678,732-777. |

DLL-Pfade nicht verwechseln: Legacy = `blitz-overlay.dll`/`blitz-overlay-old.dll`, Beta = `blitz_league.dll`/`blitz_league_old.dll`. Auswahlgrenze Spielversion `16.17.0`. B-L:85-96; B-I:17-20.

### 2.3 Bindung, Monitor, Geometrie und Z-Order

- **Beobachtung:** Das Electronfenster ist `show:false`, `transparent:true`, `webPreferences.offscreen:true`, isolierte Partition `overlay`; seine `paint`-Bitmaps werden an den Overlay-IPC-Manager gesendet. Das sichtbare Overlay ist damit an die native Ausgabe gebunden, nicht an einen normalen sichtbaren BrowserWindow-Owner. B-O:151-185,357-360,429-452.
- **Beobachtung:** Spiele-HWND `wndAttributes.win_id` und PID werden im GameManager geführt; Dimensionen kommen zunächst vom Fenster, später bevorzugt von `game_graphics_info.size`. B-M:169-188,275-304,675-677,694-722. Das sind Ziel-HWND/Rendermaße, **kein Nachweis eines Win32 Owner-HWND** für das offscreen BrowserWindow.
- **Beobachtung:** Overlay-IPC übermittelt `rect:{x:0,y:0,width,height}`, TopLeft-Anker und Offset `(0,0)`. LoL setzt `block_input:false`. B-M:125-150; B-L:222-227; B-O:494-524.
- **Beobachtung:** Electron-DPI wird aus dem Display nächst `(0,0)` gewählt, nicht aus `MonitorFromWindow(gameHwnd)`. Browsergröße ist `floor(renderWidth/scaleFactor)` × `floor(renderHeight/scaleFactor)`; nach Fenster-/Grafikmaßänderungen neu berechnet. B-O:155-171,546-589. Deshalb keine Behauptung, Blitz' JS wähle hier den Monitor des Spiels korrekt. Die sichtbare Ausgabe folgt dem Game-Renderer; Mehrmonitor-DPI-Parität wurde nicht beobachtet.
- **Beobachtung:** In B-O:1-654 gibt es für diesen OSR-Pfad kein `setAlwaysOnTop` und keinen TOPMOST-Reassert-Timer. Die 2000-ms-IPC-Heartbeats (B-M:342-346; B-C:187) sind **keine Z-Order-Pulse**. TOPMOST ist nicht die richtige Erklärung für dessen Fullscreen-Verlässlichkeit.
- **Unbekannt:** Native Z-Order-/Ownerdetails des separaten Beta-Shims sind damit nicht beantwortet; nicht mit Legacy gleichsetzen. Exakte native Fokus-/Minimierungsbehandlung bleibt offen. `requireForeground:false` belegt nur, dass der Injektionsaufruf nicht auf Vordergrund wartet, nicht dass Darstellung im Hintergrund gewünscht ist.

### 2.4 Ende, frühes Schließen und fehlende Mindestdauer

**Expliziter API-Pfad:** `pollWhileGameIsRunning` tut nichts, wenn bereits ein Poll läuft oder `mapId !== 11`. Die Map wird durch Championdaten initialisiert (`B-H:52-61`, `B-V:63-69`). Der Poll läuft nach `onInject` (`B-L:462-469`), fragt `allgamedata` sofort und danach alle 2000 ms ab. Bei `events.Events[*].EventName === "GameStart"` wird `overlayInstance.close()` ausgeführt. B-V:146-176,244-246,432-440. Der nachfolgend gelesene `gameData.gameTime` steuert Benchmarks und ist hier **kein Hide-Guard** (B-V:181-187). `allPlayers`-Vollständigkeit ist für den Close-Aufruf ebenfalls kein Guard; er steht davor.

**Zweiter, nativer Pfad — read-only radare2 auf exakt obiger Legacy-DLL:**

| Beobachtung | Native Quelle (VA; Datei oben eindeutig gehasht) |
|---|---|
| `game_request_overlay_close` als IPC-Nachricht | String VA `0x180154a50`, File `0x153e50`; Konstruktor `0x180082700`, Stringkopie `0x180082787`. |
| JS empfängt dieselbe Aktion und schließt | B-M:322-324; B-O:375-380 sendet `overlay_close`, anschließend `destroy()`. |
| `request_close` erzeugt die Nachricht | `0x180088300`, Konstruktoraufruf `0x180088335`; Namensstring `blitz::overlays::electron_overlay::request_close` referenziert bei `0x18008849e`. |
| Laufender Callback prüft einmaligen Übergang | Funktionbeginn `0x1800335f0`; Flagtest `0x18003362b`, Aufruf `0x18007ad90` bei `0x180033638`, Flagüberschreibung und Branch `0x18003363d-0x180033645`. Bei Wechsel auf false: Log `game_running start` (`0x1800336e7`), Aufruf mit `dl=0` an `0x180088bc0` (`0x18003371b-0x180033724`), Close-Request bei `0x180033748`. |
| Prädikat verwendet nativen Zustandswert, keine Live-API-Uhr | `0x18007ad90-0x18007adcc`: null Objekt oder DWORD 0/1 → true; sonst false. Objektresolver `0x180047e60`; Getter `0x18007b8e0`, Adressbildung `object + registeredOffset` bei `0x18007b91c-0x18007b920`; Wertdereferenz bei `0x18007adab/0x18007adb8`. Resolver meldet bei fehlender Registrierung `unregistered address`. |

**[INFERENCE]:** Das ist ein direkt aus nativen Spielobjekt-/Offsetadressen abgeleiteter Ladezustandswechsel; er erklärt einen vom Map-11-JS unabhängigen Close-Kandidaten. Die symbolischen Enum-Namen für 0/1 und genaue Registry-Herkunft sind nicht rekonstruiert. Daher nicht als „Loadscreen-Ende exakt bei gameTime X“ oder bereits live verifiziert ausgeben. Das Flag, Vergleichswerte und die Close-Kette sind dagegen statisch belegt. Der Vergleichswert ist keine Sekundenzahl.

**Mindestdauer/Timeout:** In den untersuchten Close-Pfaden kein Mindestanzeigetimer; ein gültiger Close gewinnt sofort. Seitenladen kann bis zum vierten nicht-200-`did-navigate`-Ergebnis scheitern (`attempts > 3`); keine feste Retrypause dort. Hauptframe-`did-fail-load` und Rendererabbruch lösen `false` aus. B-O:218-251,303-317. `did-finish-load` wartet vor erfolgreicher Start-Promise noch 1000 ms; das ist **kein Mindestanzeigevertrag**. B-O:319-349. Live-Fehlerzähler endet nach den ersten 90 Fehlern beim nächsten Fehler; Erfolge setzen diesen Zähler im gelesenen Poll nicht zurück. B-V:230-246. Das ist keine belastbare dreiminütige Gesamtdeadline, weil HTTP-Laufzeiten und Intervallüberlappung nicht begrenzt sind.

## 3. OP.GG-Verhalten — Vergleich, ohne Overwolf-Fehlattribution

### 3.1 Ladephase und Ende

- Initialisiert Gameflow per REST und später `gameFlowChanged`. Bei neuer `InProgress`-Session und nicht-null `gameId` startet `tryOverlay()`. `GameStart`-Case ist hier ein Durchlauf ohne eigene Show-Arbeit; `Reconnect` setzt Injectionmarker und `game.id=0` zurück, sodass der nächste `InProgress` neu initialisieren kann. O-M:12905-12945,13633-13656,14070-14108.
- Der LCU-Roster wird aufgelöst; danach `broadcastStatus("game:live:summoners", S)` und `broadcastStatus("game:phase:loading", true)`. O-M:13880-13990.
- Parallel: `/playerlist`-Poll alle 1000 ms; `/allgamedata`-Poll alle 1000 ms bis erreichbar; anschließend `/eventdata` alle 1000 ms. Erst nichtleere Events setzen `game:phase:loading=false` und starten Live-Tracking. O-M:13765-13879. **Nicht bloße Portverfügbarkeit**, nicht positive Uhr. Die Reihenfolge der asynchronen Roster-/Eventketten ist kein bewiesener Race-freier Automat.
- Spectate hat einen ähnlichen separaten `allgamedata`→`eventdata`-Pollingpfad und denselben false-Status. O-M:12806-12899. Das beweist nicht, dass der normale Spieler-Loadscreen in Spectate sichtbar wird: UI-Guards gelten zusätzlich.
- Der Legacy-Renderer zeigt das Loadingpanel nur bei `!D && Ne && f && !N`: Nicht-TFT, Feature-/Modusfreigabe, Loadingflag, nicht Arena. `Ne` wird für `InProgress` aus `h["lol-loading"]` und den dortigen Ausschlüssen gesetzt; andere Modi/Endphasen schalten es ab. O-R:13245-13315,14367-14388. Kein separates Ingame-„Ladebildschirmfenster“ nötig: Es ist Inhalt des Overlayrenderers.

### 3.2 Renderer, Overwolf und owutility

**Legacy:** `electron-overlay` wird als natives Modul geladen (O-M:10553-10570,95147-95151). `tryOverlay` sucht im 3000-ms-Intervall `getTopWindows()` nach LoL-/TFT-Titeln und ruft `injectProcess(s)`; weitere 3000 ms später `toggleOverlay()`. O-M:13065-13145. Offscreen-Fenster wird bei `addWindow` mit `nativeHandle`, physischer Rendergröße und Paint→`sendFrameBuffer` registriert; Native-Ready wird nach 3000 ms gesetzt. O-M:91330-91380. Diese Werte sind nicht die garantierte Loadscreen-Latenz.

**Stratum:** Separates transparentes BrowserWindow, `alwaysOnTop`, Level `screen-saver`, nicht fokussierbar, Mouse-ignore. Eigenes HWND wird per `setOverlayHwnd` bekanntgegeben; das ist kein bewiesenes `GWLP_HWNDPARENT`-/Owner-Verhältnis. O-M:53814-53870. Target-Tracking reagiert auf `focus`/`move`, berechnet Raw-/DIP-Bounds, zeigt `showInactive`; `blur` führt `blankThenHide()` aus. O-M:55210-55287. Topmost sofort, danach **150 ms und weitere 400 ms** (kumulativ ungefähr 550 ms, keine Dauer-400-ms-Schleife): O-M:53699,54575-54601. Diese abgesicherte Fenstersteuerung ist als Companion-Vorbild nützlich, beweist aber keine identische Loadscreen-Komponente im neuen Stratum-Frontend. Dort wird Loading ebenfalls gelesen (`2026-10-10/OP.GG/readable/assets/react/stratum.ef0c5379.js:21464`); vollständige UI-Parität bleibt unbekannt.

**Overwolf:** `app.overwolf.packages.gep` wird für GEP-Funktionen initialisiert, u. a. `jungle_camps`/`augments`. O-M:28477-28501,28850-28892. Die oben belegten Loading-Ende-Entscheidungen liegen jedoch im LCU/Live-Client-JS-Pfad. Aus „Overwolf installiert“ folgt nicht „Overwolf beendet den Ladebildschirm“.

**owutility.dll:** Inventar/PDB belegen die Utility-Bibliothek (`.../OP.GG/reports/native-inventory.json:123-135`). Der Import `ReadProcessMemory` ist im Report `.../native-reports/8a209e.../metadata.json:458-460` vorhanden; es gibt in den gelesenen Exporten nur `RunSync`/`RunSync2` und zahlreiche Json-/Basissymbole, keinen benannten Loading-Controller (RunSync VAs `0x180159c70`, `0x180159ce0`, dezimale Reportwerte 6443867248/6443867360). **Kein featuregebundener Callgraph vom Loadingflag nach owutility belegt.** Importpräsenz ist weder Nachweis, dass der Loadscreen Spielspeicher liest, noch Freigabe für solche Zugriffe. Native Utility-Z-Order-/Loading-Timings bleiben unbekannt.

## 4. Datenquellen und Auslöser — Einstufungsvorschlag

Maßstab: `docs/DECISIONS.md:14-18` D-01, `:33-36` D-04, `:499-507` D-65. Einstufung ist Produktgrenzenprüfung, keine Riot-/Anti-Cheat-Zertifizierung.

| Quelle/Aktion | Vorschlag | Begründung und Beleg |
|---|---|---|
| LCU `/lol-gameflow/v1/session`, `/gameflow-phase`, WS-Phasen | **erlaubt** | Riot-lokal, existiert bereits in Companion; liefert Vorbereitung/Roster, nicht selbst bewiesenes sichtbares Ladeende. C-L:368-381,436-445,487-528. |
| Live Client `allgamedata.events.Events` / `eventdata.Events` | **erlaubt** | Startsignal ist im shipped-Code konkret ausgewertet; Blitz B-V:168-176, OP.GG O-M:13843-13865. |
| Live `gamestats.gameTime` / `allgamedata.gameData.gameTime` | **erlaubt**, als Uhr-/Livenessbeleg | Quelle zulässig, aber alleinige Interpretation als visuelles Ladeende unbewiesen. C-M:98-115; C-V:41-54,83. |
| Eigene Fenster über Win32 + RiotWindowClass, ClientRect/Foreground/PID | **erlaubt** | Reine Fenstermanager-Abfragen, kein Spielspeicher. C-W:365-419. Prozessname allein ist kein Nachweis einer sichtbaren Ladephase. |
| Öffentliche Profile/LCU-Roster/Statistiken | **erlaubt** im bestehenden Datenumfang | Anreicherung, niemals Show-/Hide-Blocker. C-M:317-359,438-531. |
| Eigener nativer Präsentationsrenderer | **erlaubt-mit-D-65** | Nur Darstellung bereits zulässiger Snapshots; eigener DX11-Testprozess zuerst, League nur autorisierte Custom Games. Keine neue Spielwissenquelle. D-65 oben. |
| Blitz nativer Zustandsresolver/registrierter Offset → DWORD | **verboten** als Companion-Datenquelle | Direkter nativer Objektzugriff ist kein API-/sichtbarer Screenbeleg; §2.4 VAs `0x180047e60`, `0x18007b8e0`, `0x18007ad90`. D-65 erlaubt Darstellung, nicht diese Zustandsquelle. |
| Fremd-DLL ausführen/injizieren oder Schutz umgehen | **verboten** in diesem Auftrag | BRIEF-RE: Grenzen; nicht erforderlich, um die erlaubte Eventsteuerung nachzubauen. |
| Overwolf/GEP oder owutility pauschal als Ladequelle | **nicht freigabefähig ohne Herkunftsbeleg** | Keine Loading-Attribution; gerade deshalb keine „erlaubt“-Behauptung aus Bibliotheksnamen. §3.2. |

## 5. Zustandsautomaten

### 5.1 Blitz Legacy — beobachteter Ablauf, kein idealisierter Sollautomat

Die Zustandsnamen sind analytische Benennungen; die Bedingungen/Aktionen sind statische Beobachtungen.

| Zustand | Ereignis/Bedingung → Folgezustand/Aktion | Quelle |
|---|---|---|
| `AwaitWindow` | Native `GAME_WND_EVT`, initiales `bJustLaunched` → `CheckLCU` | B-N:32-34; B-M:662-678 |
| `CheckLCU` | Readiness false → `AwaitWindow` für nächsten Versuch; true → HWND speichern, `onStart`, IPC vorbereiten | B-L:238-305; B-M:663-678,200-270 |
| `WaitStableWindow` | 2 s sichtbar, dann 1 s responsiv; alle 500 ms prüfen → Injection; verschwunden/Info fehlt → Abbruch | B-M:544-598 |
| `WaitAck` | Injektion, einmal Retry nach 15 s; ACK cancelt Timer → `WebEligibility`; IPC-Erzeugungsfehler → kein Overlaystart | B-M:333-346,361-372,456-459,599-605 |
| `WebEligibility` | Beta/Replay/Spectate/Custom-/Opt-out-Gate falsch → kein Legacy-Weboverlay; sonst URL laden | B-L:190-219; B-M:408-417 |
| `LoadPage` | HTTP 200 + finish → OSR/initiale Nachrichten, nach 1 s Promise true; nicht-200 >3 oder Renderer-/Loadfehler → Fehlschlag/gegebenenfalls Close | B-O:218-251,303-349 |
| `LoadingRendered` | Grafik-/Fenstermaßänderung → Größe/IPC aktualisieren, Zustand bleibt | B-M:275-304,694-722 |
| `LoadingRendered` | Map11 Live `GameStart` **oder** nativer `game_request_overlay_close` → `Closed`, IPC `overlay_close`, OSR zerstören | B-V:146-176; B-M:322-324; native §2.4; B-O:375-380 |
| alle spielgebundenen Zustände | `GAME_EXIT` → Overlay/IPC stoppen, Handler `onExit`, State reset | B-M:732-777; B-L:313-323 |
| `LoadingRendered` | Fokusverlust/Alt-Tab | Kein JS-`phase`-/Foreground-Hide in diesem OSR-Manager; tatsächliches natives Präsentationsverhalten unbekannt. Nicht als „bleibt auf Desktop sichtbar“ interpretieren. |

### 5.2 Companion Ist — Daten und Sichtbarkeit sind schon getrennt, Start-/Ende-Guards nicht vollständig

| Zustand | Beobachteter Übergang | Quelle |
|---|---|---|
| `Inactive` | `GameStart`/`InProgress` bei aktivierter Datenfunktion → `active=true`, neue Generation, Task | C-L:506-508; C-M:195-237 |
| `Preparing` | Gleiches LCU + active → nur `sync_window`, kein zweiter Task; anderes Token/Port → alte Generation terminal, neue starten | C-M:204-226 |
| `Preparing` | LCU-Session nicht `GameStart`/`InProgress` (fehlende phase wird toleriert) → Ende; fehlende Session + fehlendes GameRect 5-mal → Ende; sonst alle 500 ms erneut | C-M:251-281 |
| `Preparing` | `gameId == started_game_id`, oder sticky `game_started`, oder `gamestats.gameTime>0` → terminal `Started` | C-M:292-310 |
| `Preparing` | Current-summoner lesen, Roster aufbauen; leerer Roster → Ende, sonst erster Commit/revision≥1 → `Loading` | C-M:315-354 |
| `Loading` | Datenanreicherung mit vier parallelen Spielerjobs; jeder Job liefert sein gesammeltes Ergebnis nach sequenziellen Profil-/Rang-/Mastery-/History-Requests | C-M:355-378,438-505 |
| `Loading` | Supervisor: sticky started oder positive Uhr → `Started`, Spieler löschen; sonst sync; jeden fünften Tick Phase prüfen | C-M:382-430 |
| `Loading` | Phase nicht `GameStart`/`InProgress` → Ende, also auch `Reconnect`; fehlende Phase + kein Rect 3 Prüfrunden → Ende | C-M:402-420 |
| `Loading` | Foreground weg → **nur Fenster hidden**, `active`/Generation bleiben; Rückkehr → sync/show bei weiteren Gates | C-W:288-323; C-M:119-140 |
| `Started` | positive Uhr im separaten allgamedata-Poll setzt ebenfalls sticky Marker, löscht Loadscreen-Roster | C-V:41-54,83; C-M:80-94 |
| `Started` | Nächste echte ChampSelect setzt `game_started=false`; verschiedene nicht-null gameId kann es ebenfalls zurücksetzen | C-L:493-504; C-M:297-300 |

**Aufrufer präzisiert:** Die Phasenlogik liegt aktuell in `lcu_client.rs`, Live-Ende in `live_client.rs`. `game_watcher.rs:27-28` importiert sie und `:1795-1798` startet Live-Poll + LCU-Lifecycle. `main.rs:555,571-577` startet Watcher/Hardening/Foregroundhook; `:185-199` verwendet bei Settingsänderungen denselben Loadingpfad. Keine zweite, erfundene `game_watcher::GameStart`-Implementation.

### 5.3 Companion Soll — konkreter Steuerungsvertrag [VORSCHLAG]

**Unverändert:** Spindel-Design, Feldschalter, Geometrie, Kalibrierung, persistente Keys, Eventname `loading-screen`, Generation/Revision und Ablehnung veralteter Antworten. C-F:7-18,50-82,85-103,132-157. Keine Show-Sonderabkürzung, die leere/falsche Spielerdaten erfindet.

**Ein gameId-/Generation-gebundener Lifecycle mit separatem Presentation-State:**

| Zustand | Eintritt/Übergang | Aktion / Invariante |
|---|---|---|
| `Idle` | Noch keine belegte Spielvorbereitung | Fenster unsichtbar, kein Roster vom vorigen Spiel. |
| `Armed` | `ChampSelect`-Roster/Identität bzw. initialer Session-REST-Snapshot | Aktuelle IDs/Roster read-only vorladen; vorhandene Stats vorab anreichern. Kein Overlay über dem ChampSelect zeigen. API-Aufgaben nie im Sichtbarkeitskritischen Pfad blockieren lassen. |
| `AwaitTarget` | LCU `GameStart`/`InProgress`, optional `Reconnect` für dieselbe noch nicht gestartete gameId | Session aktivieren und revisionierten Snapshot sofort verfügbar machen; OSR/native oder Tauri-Zielbindung separat suchen. Fehlendes Fenster/Foreground ist **kein Sessionende**. |
| `Loading` | Passender Spielbereich verfügbar, Start noch nicht bestätigt | Bestehendes Layout zeigt ausschließlich belegte Felder, während Anreicherung weiterläuft. Nach jedem Daten-/Fensterereignis Sichtbarkeit reevaluieren; nicht auf vier fertige Statistikrequests pro Spieler warten. |
| `LoadingSuppressed` (nur Präsentation) | Alt-Tab/Minimierung/fehlendes Ziel/Overlay-opt-out | HWND verstecken bzw. native Ausgabe aussetzen; Roster, Generation und Startdetektor erhalten. Fokus/Ziel zurück → gleicher Loadingzustand, keine neue Generation, kein erneutes Einfliegen. |
| `Started` | Explizites `GameStart`-Event derselben Live-Session; oder belegtes späteres Live-Event derselben Session beim späten Appstart; oder ausdrücklich definierter, korrelierter Fallback | Genau einmal terminalisieren, Roster/Loadingausgabe löschen; API-Ausfall darf diesen Zustand nicht zurückdrehen. Positive Uhr allein ist Liveness, nicht unkorrelierte Abschlussentscheidung. |
| `Reconnecting` | LCU-Verbindung oder Phase `Reconnect` verloren, keine bestätigte neue Partie | Identität und noch offene Ladegeneration erhalten, neue LCU-Verbindung anbinden; REST-Snapshot nach Reconnect idempotent einspielen. `Reconnect` in Handler, Session-Guard **und** Supervisor gleich behandeln. Bereits `Started` bleibt terminal; kein Loadscreen über laufendem Spiel. |
| `Ended` | Explizites `PreEndOfGame`/`EndOfGame`/`TerminatedInError`, neue Partie, Nutzer beendet Datenfunktion; Zielende nur bei bestätigter Abbruchlage | Alte Tasks ungültig, abschließende Revision; neue Partie beginnt mit neuer Generation. API-Timeout oder ein einzelnes fehlendes HWND niemals allein als Beweis verwenden. |

**Detektor-Cutover:** `live_client.rs` bleibt Transport für `allgamedata`; aus dessen bereits geparsten Events einen einzigen sessiongebundenen Startentscheid an den Loading-Lifecycle geben. Die zweite konkurrierende `gamestats`-Startwahrheit in C-M:98-115 ablösen, nicht zusätzlich einen dritten Detektor ergänzen. Separater schneller Loading-Poll darf dieselbe Entscheidungsfunktion benutzen, falls der normale Live-Poll im Idle-Backoff ist. Bereits vorhandene Eventhistorie nutzen, nicht nur zukünftige Events erwarten. LCU selbst bleibt Frühtrigger, nicht Ladeende.

**Fokus/Z-Order:** Kein Desktop-Fallback. ClientRect und HWND/PID pro Renderentscheidung aktuell prüfen. Bei Show, Ziel-Foregroundwechsel oder Größenänderung das **Loadscreenfenster selbst** ohne Aktivierung reasserten; falls der Renderer ein normales HWND verwendet, einen begrenzten Pulse-Plan wie OP.GG (sofort, +150 ms, +400 ms) als [VORSCHLAG mit Herkunft O-M:53699,54575-54601] verwenden. Nicht auf jedem 200-ms-Tick Z-Order mutieren. D-65-Ausgabe bekommt denselben Snapshot und denselben Lifecycle; sie darf keine eigene Ladeendequelle schaffen.

**Mindest-/Maximaldauer:** Keine numerische Mindestdauer in Blitz belegt. Für Companion ist die Produktentscheidung bereits getroffen: **D-51 vom 2026-09-08** (`docs/DECISIONS.md:244-255`) ersetzt die historische D-29-Forderung (`:131-133`) ausdrücklich durch sessiongebundene Steuerung **ohne Mindest-/Maximaldauer**. C-M:185-193 entspricht dieser neueren Entscheidung; hier liegt kein offener Produktkonflikt vor. Diesen Vertrag bewahren: bestätigter Spielstart, Nutzer-opt-out und Hintergrundunterdrückung wirken sofort. Kurze Anzeige durch frühere Vorbereitung beheben, nicht durch einen neuen Timer oder eine über dem laufenden Spiel erzwungene Spielerstatistikfläche.

### 5.4 Ursachen-Tabelle: Fehlerbild → Ursache → Fremd-Lösung → konkreter Fix

Die Codebedingungen sind **Beobachtungen**; Zuordnung zu Michels konkreten Vorfällen ist ohne Replay/zeitkorrelierte Aufnahme **[INFERENCE]**. „Kann“ bezeichnet einen nachlesbaren Pfad, nicht bestätigte Trefferhäufigkeit.

| Fehlerbild | Konkrete Ursache im Companion-Ist | Blitz-/OP.GG-Vergleich | Konkreter Fix |
|---|---|---|---|
| **erscheint zu spät** | Der erste nutzbare Snapshot kommt erst nach Session-REST, `gamestats`-Probe und current-summoner-REST (C-M:251-281,307-320,345-354); bei langsamen APIs verzögert sich der Start, obwohl `active` bereits true ist. | Blitz startet aus Fenster-/IPC-Lifecycle, nicht aus vollständig geladenen Spielerprofilen (B-M:361-417). Auch Blitz hat seine eigene Readiness-Wartezeit; keine Behauptung „sofort“. | `Armed` im Draft; beweisbaren Roster/Own-PUUID cachen; Lifecycle/Sichtbarkeit sofort aktivieren, Datenaufbau unabhängig. Unvollständige Identität als ausstehend behandeln, nicht erfinden. |
| **erscheint zu spät / gar nicht** | `track()` liefert ohne mindestens ein vorhandenes eingeschaltetes Feld null; in `player_stats()` wird erst nach allen sequenziellen Requests das Ergebnis zurückgegeben. Erste Stats können dadurch lange unsichtbar bleiben (C-F:50-68,111-129; C-M:355-378,445-505). | OSR-Ausgabebereitschaft ist bei Blitz vom API-GameStart-Hide getrennt; Profil-Ladegarantien des servergeladenen Webpanels unbekannt. | Vorladen; Feldresultate nach erfolgreichem einzelnen Request innerhalb derselben Revision-/Generationlogik inkrementell veröffentlichen. Design nicht durch Platzhalter ergänzen; API-Misserfolg darf nicht Lifecycleende bedeuten. |
| **verschwindet zu früh** | Zwei unabhängige positive-Uhr-Pfade terminalisieren und löschen Spieler unwiderruflich: C-M:98-115,307-310,389-397; C-V:41-54,83. Ob Uhr vor dem sichtbaren Ende vorläuft, ist nicht gemessen. | Blitz Map11 wertet `EventName==GameStart` aus (B-V:168-176), nativ separater Zustandswechsel (§2.4); OP.GG wartet auf erste Events. | Einen sessiongebundenen Evententscheid; Uhr nur korrelierter Fallback. Keine Mindestdauer gegen echten Start. Aufzeichnung/Testfall muss Uhr-vor-GameStart getrennt einspeisen. |
| **verschwindet zu früh / kommt nach Reconnect nicht wieder** | Phasenhandler erhält `Reconnect`, Supervisor beendet beim ersten erfolgreichen `Reconnect`-REST trotzdem; auch initiale Sessionguard lehnt ihn ab. C-L:510-511 vs. C-M:259-264,407-413. | OP.GG setzt bei Reconnect die Spiel-ID/Injectionmarker zurück (O-M:14078-14096), Blitz separater Reconnect-Phasenpfad nicht belegt. | Reconnecting im zentralen Automaten, dieselbe gameId/Generation bewahren; beide Guards an dieselbe Menge laufender Phasen binden. Nach bestätigtem Start nie neu laden. |
| **verschwindet zu früh** | Foreground-Hook versteckt sofort bei Alt-Tab; sync verlangt exakte Gleichheit `GetForegroundWindow()==FindWindow(RiotWindowClass)`. C-W:291-323,414-415; C-M:124-134. | Blitz injiziert ohne Foregroundpflicht, native Ausgabe bleibt an Spiel gebunden; dessen Alt-Tab-Präsentation unbekannt. OP.GG Stratum versteckt bei Blur ebenfalls, beendet aber nicht das Spiel (O-M:55278-55287). | Hintergrund-Hide **beibehalten**, aber als `LoadingSuppressed` behandeln. Kein künstliches Foreground-Erzwingen. Bei Rückkehr denselben Snapshot reasserten; in Diagnose Hide wegen Fokus von terminalem Ladeende unterscheiden. |
| **erscheint gar nicht** | Current-summoner schlägt einmal fehl → alle `self=false`; leerer Roster beendet sofort; unvollständiger/inkonsistenter Zehnerroster oder fehlender eindeutiger Self wird im Frontend komplett abgelehnt. Keine Roster-Recovery im laufenden Task. C-M:315-345; C-F:93-100. | Blitz Replay/Spectate explizit ausgeschlossen; kein Beleg, dass Blitz unvollständige Teams korrekt darstellt. | Eigenidentität aus aktueller belegter Draft-/LCU-Session wiederverwenden, fehlende Roster/Identität nachladen und erneut committen statt terminalisieren. Unsupported-Layout ausdrücklich als Präsentationszustand, nicht als Ladeende. |
| **erscheint gar nicht** | Layoutgate: ohne Kalibrierung nur 16:9 mit 2-Pixel-Toleranz, genau 5+5, nur Modusliste `CLASSIC,ARAM,ARURF,URF,ONEFORALL,JADE`; andere Modi (z. B. `KIWI`) liefern null. C-F:85-102. | Blitz Webpfad hat eigene Modi-Gates (B-L:197-219); daraus keine nachgewiesene Mayhem-Geometrie ableiten. | Keine Design-/Geometrieerfindung: bestehende Kalibrierung/unterstützte Layouts verwenden, Modusidentität korrekt normalisieren, nur belegte kompatible Loadscreengeometrie freigeben. Tatsächlich abweichende Layouts explizit unsupported lassen und im Auftrag abnehmen. |
| **erscheint gar nicht / scheinbar zu spät** | Fremdes TOPMOST-Fenster kann den schon sichtbaren Loadscreen überdecken. C-M:166-170 kehrt bei unveränderter Geometrie vor `set_always_on_top(true)` zurück; C-W:262-273 reassertet das Fenster `overlay`, nicht `loadscreen`, danach nur sync. | Blitz OSR ist nicht auf Desktop-Z-Order angewiesen. OP.GG Stratum hat begrenzte Topmostpulse (O-M:54575-54601). | Loadscreen-Reassert bei relevantem Ziel-/Showereignis getrennt vom Geometrie-No-op; nicht den günstigen No-op aller Windowattribute entfernen. Begrenzte Pulse nur für den tatsächlich sichtbaren Loadscreen. |
| **erscheint gar nicht** | Kein RiotWindowClass-HWND, minimiertes Fenster oder Rect≤0 → kein Bounds; Foreground muss genau dieses erste `FindWindow`-Resultat sein. Kein Titel-/PID-Kandidatenabgleich und kein Ergebnislogging am ignorierten Show-Result. C-W:369-375,395-415; C-M:130-132,150-153. | Blitz benutzt Titel-/native Fensterattribute plus HWND/PID (B-N/B-C; B-M:675-677); exact native Klassenfilter bleibt unbewiesen. | Aktuelles Ziel mit Klasse+PID/Fenster-Lebensdauer konsistent führen, Mehrfachkandidaten nicht raten; AwaitTarget erhalten, Bounds/Fokus getrennt melden. Desktop-Fallback weiter verboten. |
| **erscheint gar nicht** | Fünf fehlende Session+Rect-Proben beenden vor Initialdaten; drei fehlende Phase+Rect-Proben beenden im Supervisor. Bei erfolgreicher Session aber leerem Roster ebenfalls sofortiges Ende. C-M:269-280,341-344,414-420. | Blitz wartet solange sein Ziel-HWND lebt auf Readiness und hat eigenen Injektionsretry (B-M:560-605); daraus folgt kein unbegrenzter allgemeiner Retryvertrag. | Transportfehler und bestätigten Abbruch trennen. AwaitTarget/Reconnecting weiterleben lassen, an klare Partie-/Prozessende-Evidenz binden; nicht einfach die Zahlen erhöhen. |
| **erscheint gar nicht, absichtlich** | Master off, Loadscreen off oder Live-only unterdrücken natives Fenster; sticky Started derselben gameId verhindert Neubeginn. C-M:12-15,124-129,303-310; `main.rs:157-199,217-226`. | Auch Blitz hat Opt-out/Beta-/Modusfilter. | Diese Schutzbedingungen bewahren; Zustandsdiagnose muss `Disabled`, `LiveOnly`, `AlreadyStarted` von technischen Ausfällen unterscheiden. Keine Umgehung zur Fehlerkaschierung. |
| **erscheint gar nicht im exklusiven Vollbild** | Companion-Ist ist normales transparentes Tauri-HWND; Win32-Z-Order ist kein Nachweis echter Ausgabe. C-W:13-22,91-98; `src-tauri/tauri.conf.json` Loadscreen-Window. | Blitz Legacy OSR→native Framebuffer (B-O:357-360,429-452). | D-65-Ausgabeweg aus Feature fullscreen verwenden, denselben Lifecycle speisen; keine Loadscreen-spezifischen DLL-/Memoryabgriffe. |

## 6. Konstanten und Timings — Zahlen nicht mit garantierter Latenz verwechseln

| Wert | Bedeutung | Quelle |
|---|---|---|
| 2000 ms + 1000 ms; 500 ms Poll | Blitz stabile Sichtbarkeit, danach Responsivität, Readiness-Abtastung | B-M:554-581 |
| 1 ms Default | `delay` vor Readiness-/Injectionblock, kein bewiesener Gesamtstart nach 1 ms | B-M:244,589-605 |
| 15000 ms | Ein geplanter erneuter Injektionsaufruf; ACK cancelt | B-M:361-363,602 |
| 2000 ms | Blitz IPC-Heartbeat, **nicht** TOPMOST | B-C:187; B-M:342-346 |
| 30 fps | Blitz OSR-Captureframerate | B-O:34,224 |
| 1000 ms | Verzögerung vor erfolgreicher `start`-Promise nach `did-finish-load` | B-O:347-349 |
| `attempts > 3` | Nicht-200-Navigationslimit, danach Close; kein dokumentierter Sekunden-Timeout | B-O:218-251 |
| sofort + alle 2000 ms | Blitz `allgamedata`-Poll; auch Portpoll/`waitForEventData` je 2000 ms | B-V:123-137,244-246,408-429 |
| Port 2999; -1 invalid; Map 11 | Live-Portfallback, Invalidwert, Mapguard des API-Ende-Pfads | B-V:15-16,146-165 |
| erste 90 Fehler toleriert, nächster beendet | Blitz Livepoll-Fehlergrenze; nicht reine Gesamtdauer | B-V:231-241 |
| 0 / 1 | Native Loading-Prädikatswerte, **keine Timings**; symbolische Namen unbekannt | Legacy-DLL VA `0x18007adab-0x18007adbb` |
| 1000 ms | OP.GG allgamedata/eventdata/playerlist-Polls | O-M:13765-13879; Spectate :12808-12899 |
| 3000 ms | OP.GG Spielwindow-Suche; Native-Ready-Wartezeit; verzögertes toggleOverlay nach Injection | O-M:13068-13145,91356-91362 |
| sofort, +150 ms, danach +400 ms | OP.GG Stratum begrenzte Reassertfolge, ungefähr +550 ms kumulativ | O-M:53699,54575-54601 |
| 600 ms | Companion `gamestats`-Requesttimeout | C-M:98-102 |
| 200 ms Schlaf | Companion Supervisor; Iteration dauert zusätzlich HTTP/LCU/UI-Queue-Zeit | C-M:382-430 |
| jeder fünfte Tick | Companion Phasenprüfung, **nicht garantiert alle 1000 ms**, da Requests seriell vor dem Schlaf | C-M:389-429 |
| 5× fehlende Session+Bounds, 500 ms Schlaf | Companion Initialabbruch; nicht pauschal „2,5 s Timeout“, Requests laufen zusätzlich | C-M:251-281 |
| 3× fehlende Phase+Bounds | Companion Supervisorabbruch, nur an Phasenprüfungsticks gezählt | C-M:402-420 |
| 2 s | Gemeinsamer lokaler HTTP-Clienttimeout, auch LCU-Anfragen; sequenzielle Requestketten addieren Zeit | `src-tauri/src/local_http.rs:23` |
| 4 Spielerjobs | Companion parallele Spieleranreicherung, innerhalb eines Jobs sequenziell | C-M:355-360,445-505 |
| 250 ms | Companion Livepoll-Schlaf bei erreichbarer API und endlicher Uhr≤0 | C-V:41-53 |
| 1–5 s | Normaler Livepoll-Backoff `min(1+min(streak,15)/3,5)`; keine Showgarantie | C-G:823-830 |
| 3 s; 5–30 s | LCU-Reconnectpause; Lockfile-Idlebackoff `min(5*(1+min(streak,60)/3),30)` | C-L:320-325; C-G:774-783 |
| 8 s | LCU-WebSocket-Handshake-Timeout | C-L:415-426 |
| keine Mindest-/Maximaldauer | Sessiongebundenes Sofort-Hide gemäß neuerer D-51; historische D-29 dadurch ersetzt | C-M:185-193; `docs/DECISIONS.md:244-255` (D-51), `:131-133` (D-29) |
| 420 ms + Slot×45 ms | Bestehende Companion Einblendanimation/Stagger, **keine Daten-/Fenstermindestdauer** | `ui/loadscreen.html:71-75`; C-F:123-126 |

**Nicht gemessen/unbekannt:** reale Zeit zwischen League-Ladebild sichtbar und erstem gezeichneten Overlayframe; Native-Callbackfrequenz; maximale Gesamt-Ladezeit; reale Fokus-/Reconnect-Latenz; Beta-Loadscreen-Timer. Keine dieser Größen aus obigen Intervallen als Produktgarantie ableiten.

## 7. Geometrie

### Blitz

Renderfläche `(0,0,width,height)`, TopLeft/Offset `(0,0)`; physische Spielgrafikmaße bevorzugt, DPI-Division im OSR-Webview. B-M:125-150,275-304,694-722; B-O:494-524,546-589. Kein in diesem Pfad gesetzter BrowserWindow-parent/Owner und kein Monitor-WorkArea-Centering für das sichtbare Gameoverlay belegt. Das Haupt-App-Fenster ist davon getrennt.

### Companion — erhalten, nicht neu gestalten

`CARD={w:337,art:502,gapX:58,left:316,top1:91,top2:790,baseW:2560,baseH:1440}`; ungekalibriert Skalierung `height/1440`, mit Kalibrierung `min(width/2560,height/1440)*scale/100`, Zentrierung plus Prozentoffsets. Eigenteam oben; genau ein `self`; 5 eindeutige Slots je Team. Quelle C-F:7,85-102. Die 2-Pixel-16:9-Toleranz ist bereits gewolltes Fail-closed, kein Timerfehler (C-F:90-94).

Fenster in physischen Clientbereichspixeln via `GetClientRect`/`ClientToScreen`, kein Monitorfallback und kein minimiertes Gamefenster. C-W:395-411; C-M:150-180. Das ist für normales HWND-Rendering sachgerechter als Blitz' Webview-DPI aus `(0,0)` zu kopieren. HUD-Scale/Minimap-Seite sind für dieses Kartenraster nicht relevant. Bei einem D-65-Renderer muss die bestehende Viewportgeometrie erhalten bleiben; neue unterstützte Seitenverhältnisse wären separate, evidenzgebundene Geometriearbeit.

## 8. Assets

Kein Assettransfer für die Steuerungsaufgabe erforderlich. Companion verwendet seine bestehenden `assets/fonts/JetBrainsMono-Regular.ttf` und `.../JetBrainsMono-Bold.ttf` (`ui/loadscreen.html:18-31`), eigene CSS-Spuren und Datenfelder (C-F:50-82). Blitz' Legacyentry ist eine per `getBaseURL` aufgelöste Webroute (B-L:502-509); deren serveraktuelle Assets/Animationen sind in dieser Untersuchung nicht bewiesen. Design/Fonts/CSS unverändert lassen.

## 9. UI, Animation und Interaktion

- Native Fensterweitergabe ist click-through, nicht aktivierend; Companion `set_ignore_cursor_events(true)` und `focusable:false` bleiben erhalten (C-M:177; `src-tauri/tauri.conf.json` Loadscreenobjekt). B-L:222-227 setzt bei Blitz `block_input:false`.
- Frontend akzeptiert nur monotone Generation/Revision, beendet dieselbe Generation nach terminalem Payload und replayt nach erfolgreichem Listener-Setup (`C-F:132-157`). **Nicht** wegen Alt-Tab ein terminales `active:false` emitten; sonst ignoriert es spätere Aktualisierung derselben Generation.
- Bereits sichtbare Spuren animieren bei inkrementellen Updates nicht neu; bestehende Einblendung 420 ms und Slotstagger 45 ms erhalten (`C-F:123-126`, `ui/loadscreen.html:71-75`). Kein Fade-out-/Mindestdauerumbau als vermeintliche technische Reparatur.
- Display-Hide, Daten-Inaktivität, fehlende Felder und verdecktes Fenster sind vier verschiedene Befunde. Der Fix muss diese Zustände klar trennen; kein Fokusdiebstahl und keine Anzeige fremder Roster auf dem Desktop.

## 10. Übernehmbare Code-Stellen

**Startdetektor-Semantik aus Blitz (B-V:168-176), nicht den Map-11-Limit-/IPC-DLL-Kontext kopieren:**

```js
if (event.EventName === "GameStart") {
  log.info("[core] [LoL]", "[LIVE CLIENT] GameStart event received");
  this.gameStartEventRecieved = true;
  overlayInstance.close();
  break;
}
```

**Nicht auf Foreground warten, um die Daten-/Bindungsvorbereitung zu beginnen (B-L:97-102):**

```js
waitModules: ["dxgi.dll", "ws2_32.dll"],
waitModulesMode: "all",
requireForeground: false,
```

Nur die Trennung „vorbereiten ohne Fokus“ übernehmen. Weder fremde Injection noch Warten auf diese Module ist für Companion-API-Steuerung erforderlich.

**OP.GG explizites Ladeende (O-M:13858-13865), als Vergleich und nicht als blindes Any-Event-Gate:**

```js
t.data.Events.length > 0 &&
  (this.broadcastStatus("game:phase:loading", !1),
   clearInterval(e),
   this.trackLiveGameData())
```

**Vorhandenen Companion-Frontendvertrag bewahren (C-F:133-140):**

```js
if (!Number.isSafeInteger(payload.revision) || payload.revision < 1) return;
if (payload.generation === generation && (ended || payload.revision <= revision)) return;
if (payload.generation > generation) { revision = -1; ended = false; }
```

Die drei Zeilen stehen nach dem ursprünglichen Generation-/Payloadguard; sie sind kein Ersatz für ihn. Am Backend `commit`/`finish_matching` weiterverwenden, Emits ohne gehaltenen Lock (C-M:23-65). Native Objekt-/Offsetgetter aus §2.4 sind ausdrücklich **nicht übernehmbar**.

## 11. Erlaubte Alternativen zur nativen Ladezustandsquelle

| Alternative | Genauigkeit / Latenz / Fehlerbilder / Aufwand |
|---|---|
| **LCU-Frühtrigger + sessiongebundenes Live-`GameStart`-Event** | Explizite Ereignissemantik aus B-V:168-176; vorhandene APIs in Companion. Latenz abhängig vom Transport/Poll, keine gemessene Garantie; Blitz pollt 2 s, OP.GG 1 s. Eventhistorie bei spätem Start lesen, Sessionwechsel abweisen. Geringer zusätzlicher Datenquellenaufwand. |
| **Andere bereits vorhandene Events derselben laufenden Partie** | OP.GG benutzt nichtleere Eventliste (O-M:13858-13865). [VORSCHLAG] Nur mit validiertem Sessionbezug und echter Liveereignisart als Late-attach-Beleg einsetzen; nicht irgendein fremdes/stales Event als Start behandeln. Ereignisabdeckung und Verlust bleiben Fehlerflächen. |
| **Sichtbarer Ladebild→HUD-Wechsel per WGC/OCR/Template-Match** | Erlaubte sichtbare Quelle laut BRIEF-RE/README; kann das tatsächliche sichtbare Ende statt Uhr annähern. [INFERENCE] Höherer Kalibrierungs-/Auflösungs-/Sprachaufwand, false negatives bei Alt-Tab/Blackframe/Transitions; keine belastbare Latenzzahl vorhanden. Nur Zielclient aufnehmen, keine verdeckten Zustände lesen. Für den ersten API-Fix nicht erforderlich. |
| **Korrelierte positive Uhr als ausdrücklich dokumentierter Fallback** | C-M:98-115 und C-V:41-54 zeigen verfügbare Uhrfelder. Nur Liveness; ohne Event/Sessionkorrelation bleibt frühes Hide möglich. [VORSCHLAG] Kein neuer hartcodierter „nach X Sekunden sicher“-Wert ohne Nachweis. |
| **Normaler Tauri-HWND-/D-65-Ausgabeadapter** | Datenquellenfrage getrennt lösen: erlaubter Snapshot rein, Darstellung raus. HWND günstig, aber keine Exklusiv-Fullscreen-Garantie; D-65 aufwendiger und autorisiert gestuft. Keine Fremd-DLL/Offsets erforderlich. |

Öffentliche Stats oder Data Dragon helfen beim Vorladen von Inhalt, erkennen aber für sich kein Ladeende; deshalb nicht als Ersatzdetektor anbieten.

## 12. Beobachtung / [INFERENCE] / Unbekannt — Abdeckungsledger

| Frage | Status | Grundlage / Grenze |
|---|---|---|
| Blitz Show-Trigger, LCU-/WS-Rolle | beantwortet für Legacy-JS | Native Fensterereignis → Readiness → ACK → URL; kein expliziter GameStart/InProgress-WS-Showgate in diesem Pfad (§2.1). |
| `blitz_league.dll` vs `blitz_core` Attribution | beantwortet | Callbackregistrierung ist Core; Beta-DLL separat (§2.1/2.2). |
| RiotWindowClass | teilweise | Companion-Finder konkret C-W:369-375. Blitz DLLs enthalten String (Legacy File 1390728; Beta File 1344496); Core importiert Klassenabfragen. **Welche native Erkennungsroutine genau Klasse UND Titel/PID kombiniert ist nicht nachgewiesen.** |
| Electron vs Injection, HWND, Größe | beantwortet für Legacy; Owner teilweise | OSR/IPC/Injection belegt, game HWND belegt; Owner-/Beta-Shim nicht rekonstruiert. |
| Z-Order/TOPMOST-Reassert | beantwortet für JS | Blitz OSR kein entsprechender JS-Timer; OP.GG Stratum sofort/+150/+400 ms; native Detailsteuerung nicht vollständig. |
| Hide bei gameTime/API/Spielerdaten | beantwortet für beobachtete Pfade | API-`GameStart` und nativer Objektzustandswechsel; keine bloße API-/Roster-Bedingung. Native Enum-Namen unbekannt. |
| Mindestdauer / Retries | beantwortet mit Grenzen | Keine Mindestdauer im gelesenen Closepfad; genaue Readiness/Retrywerte §6; Beta-Timer unbekannt. |
| Alt-Tab / Fokusverlust | teilweise | Companion/OP.GG Stratum exakt; Blitz natives Präsentationsverhalten nicht live beobachtet. |
| Reconnect / Spectate / Replay / Custom | teilweise | Legacy Eligibility konkret; OP.GG Reconnect-Reset konkret; native Restart-/Beta-Ladebild-Policy unbekannt. |
| Companion drei Fehlerbilder | statisch eingegrenzt | Ursachenbedingungen und Fix je Zeile §5.4; Treffer bei realen Vorfällen ohne Aufnahme unbewiesen. |
| Vollständiger Fremd-Laufzeitautomat | **unbekannt** | Statische Quellen reichen nicht für exakte gezeichnete Frame-/Fokusreihenfolge; laut Brief keine Apps/Partie zur Klärung starten. |

**Zur Verifikation durch den späteren Implementierungsauftrag (nicht ausgeführt):** deterministische Zustandsfälle `LCU GameStart vor HWND`, `HWND vor LCU`, `GameTime>0 vor Event`, `Eventhistorie schon vorhanden`, `leerer Roster dann Roster vollständig`, `Own-PUUID später`, `Alt-Tab vor/nach erstem Commit`, `Reconnect bei Ladephase`, `Reconnect nach Started`, `neue gameId bei sticky Marker`, `stale Asyncantwort`, `Live-only/Opt-out`, `unveränderte Geometrie aber Z-Order verloren`; daneben aktuelles `ui/tests/loadscreen.test.mjs`, Preview-/Rust-Gates durch den Hauptauftrag. Keine Tests, Builds oder Formatierungen im RE-Auftrag ausgeführt.

## 13. Offene Fragen an den Orchestrator

1. **Mindestdauer bereits entschieden, keine Rückfrage erforderlich:** D-51 (`docs/DECISIONS.md:244-255`) ersetzt D-29; keine Mindest-/Maximaldauer. Umsetzung muss den sessiongebundenen Sofort-Hide-Vertrag bewahren (§5.3).
2. **Modusfreigabe:** Wie sollen bereits technisch unterdrückte, nicht kalibrierte Layouts und `KIWI` behandelt werden? „Design bleibt“ erlaubt keine erfundene Arena-/Nicht-5v5-Geometrie. Daten-/Layout-Unterstützung explizit abnehmen.
3. **D-65-Adapterumfang:** Soll derselbe Loadscreen-Snapshot sofort in den fullscreen-Ausgabeauftrag aufgenommen werden? Ohne diesen Adapter bleiben reine Fenstersteuerungsfixes im exklusiven Vollbild begrenzt.
4. **Verbleibende externe Unbekannte:** Enum-Namen/Registrierungsherkunft des nativen Ladezustands, Core-Klassenfilter, Beta-Loadscreen und native Alt-Tab-/Ownerlogik. Falls exakte beobachtete Parität gefordert wird, braucht es einen separaten autorisierten, zeitkorrelierten Read-only-Aufnahmelauf; dieser Auftrag verbietet Apps/League dafür zu starten. Kein automatisches Überschreiten dieser Grenze.

**Arbeitsordner:** bestehende Snapshots `C:\Users\miche\ReverseEngineering\GameCompanions\2026-10-16\Blitz` und `...\2026-10-10\OP.GG`, ausschließlich gelesen; keine Extraktion und keine zusätzlichen Dateien dort. Geschrieben wurde ausschließlich diese Spec.
