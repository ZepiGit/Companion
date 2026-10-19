# Companion-Ist · Feature 5 `ult-timers`

Stand: 2026-10-16. Read-only-Analyse des aktuellen Arbeitsbaums; keine Codeänderungen, Tests oder League-Ausführung. Pfade relativ zur Repo-Wurzel. Struktur gemäß `docs/research/overlays/2026-10-16/README.md:74-83`; Pflichtkontext `BRIEF-IST.md:1-23`, `CLAUDE.md:95-183`. Vorschläge sind keine Bestandsbehauptungen.

## 1. Ist-Stand bestätigt

- **Kein Ultimate-Countdown im heutigen Live-Vertrag.** `activePlayer.abilities` wird ausschließlich in Q/W/E/R-`abilityLevel` und Champion-`level` umgewandelt (`src-tauri/src/live_client.rs:177-186`). Der vollständige `live`-Emit enthält dieses Objekt, aber keine Cast-Zeit, Restabklingzeit, Bereitschaft oder Ability Haste (`:199-229`). Der dokumentierende Typ entspricht dem (`ui/tauri-types.d.ts:252-278`).
- **`championStats.abilityHaste` wird heute nicht gelesen oder weitergereicht.** Das ist ein Befund über Companion, keine Behauptung, dass Riot dieses Feld niemals anbietet: Der Poll besitzt die rohe JSON-Antwort, projiziert aber die oben genannten Felder (`src-tauri/src/live_client.rs:31-32,56-57,177-229`). Ohne echten Antwort-/Schemabeleg darf ein neuer Extractor die Verfügbarkeit nicht voraussetzen.
- **Fremde Ability-Ränge/Casts fehlen ebenfalls.** `player_summary` reduziert `allPlayers[]` auf Champion, Team, Position, Level, Respawn und Itemgold (`src-tauri/src/live_client.rs:564-583`). Das Frontend bekommt weder gegnerische/verbündete R-Ränge noch deren Haste oder Castzeiten.
- **Statische Champion-Daten sind zweigeteilt.** Rust-`ChampInfo` enthält Name/Slug/Tags/info-Werte, keine Spells (`src-tauri/src/data_dragon.rs:20-29,182-202`); der Rust-Loader holt die kompakte `champion.json` (`:132-161`). Das Frontend lädt bereits `championFull.json`, behält aus jedem Spell aber nur `image.full` (`ui/shared.js:545-590`). Spell-Cooldowns sind daher in keinem dieser normalisierten Companion-Verträge verfügbar.
- **Vorlage vorhanden, aber andere Semantik:** `#timers` ist eine Objektiv-/Death-Zeitachse; Death-Restzeit stammt direkt aus `respawnTimer`, Objektivstart aus Events (`ui/overlay.js:380-395,451-459`; `ui/minimap-timers.js:12-64`). Sie liefert keine Beobachtung eines Ult-Casts.
- **Produktgrenze:** D-04 nennt Ult-Timer ausdrücklich als nicht aus unzureichenden Live-Daten zu erfindende Anzeige (`docs/DECISIONS.md:33-36`). Die neue Featureanforderung verlangt deshalb einen belegten Quellenvertrag oder eine explizit entschiedene zulässige manuelle Alternative ausschließlich für eigene/verbündete Informationen; Enemy-Ulttracking bleibt nach dem inzwischen belegten Riot-Verbot ausgeschlossen (`spec-ult-timers.md:97-115`). Eine pauschale `Basis-CD minus Spielzeit`-Schätzung ist kein zulässiger Ist-Fallback.

Separater `flash-scout`-Abgleich abgeschlossen (`IstJungleUlt.UltSearchConfirm`): bestätigt das reine Rankobjekt und reduzierte Roster-/Eventprojektion (`src-tauri/src/live_client.rs:178-229,291-313,567-583`), fehlende Spellfelder in Rust-`ChampInfo` (`data_dragon.rs:20-28,182-201`), reine Spell-Images im Frontendmapping (`ui/shared.js:568-590`) und Objektiv-/Death-Zeitachse ohne Ultquelle (`ui/overlay.js:394-543`). Keine Abweichung zum hier beschriebenen Code-Ist gefunden. Pauschale Upstream-Unmöglichkeits-/Verfügbarkeitsaussagen des Suchberichts werden ausdrücklich **nicht** aus Code-Grep übernommen; dokumentierter Riot-Vertrag und Versionsvorbehalte stammen aus `spec-ult-timers.md:117-123`. Keine reale Spielantwort wurde abgefragt.

## 2. Dateien, Funktionen, Events, Commands, Settings und CSS

### 2.1 Live-/Ability-Datenvertrag

| Stelle | Heutige Daten / relevante Grenze |
|---|---|
| `src-tauri/src/live_client.rs:17-32,177-186` `poll_live_client` | Ein bestehender allgamedata-Poll, rohe Antwort als `Arc<Value>`. Eigene Fähigkeiten: `{Q:number,W:number,E:number,R:number,level:number}`, alle Werte ausschließlich aus `abilityLevel` bzw. `activePlayer.level`; fehlende Werte werden bisher 0. |
| `src-tauri/src/live_client.rs:199-229` `app.emit("live",...)` | `inGame,gameTime,gameMode,mode,queueId,mapId,mapTerrain,gameId,gamePatch,modeVariant,contextGeneration,sessionKey,championId,role,gold,champion,items,inventory,team,position,players,events,timerHistoryComplete,abilities,observedAtUnixMs,evidenceBinding,hud`. Keine Ult-Restzeit/Readiness/Haste. |
| `src-tauri/src/live_client.rs:232-260` | Disconnect setzt Tracker/Native-Bridge zurück und emittiert `{inGame:false}`. Nach dem Poll `live_poll_backoff`; im Spiel 1 s (`src-tauri/src/game_watcher.rs:823-831,2508-2516`). Ein Ultmodul soll keinen zweiten allgamedata-Poller etablieren. |
| `src-tauri/src/live_client.rs:325-339` | HUD-/Clientgeometrie vorhanden, **kein** Ability-Sensor: physischer Clientrect, Vordergrund, FlipMiniMap, MinimapScale/GlobalScale. |
| `src-tauri/src/live_client.rs:291-313` `minimap_events` | Event-Filter lässt nur DragonKill/BaronKill/InhibKilled durch; daraus darf kein Cast-Ereignis konstruiert werden. |
| `src-tauri/src/live_client.rs:564-583` `player_summary` | `{champion,team,position,level,respawn,itemGold}`; keine per-player Spell-/Abilitydaten. |
| `ui/tauri-types.d.ts:252-278` | `ActiveLiveSnapshot.abilities` ist das Rankobjekt; kein separater Ultimate-Vertrag. Erweiterung muss Backend/Typen/Mocks gemeinsam ändern, Rankobjekt nicht zu Cooldowns umdeuten. |

**Wichtig:** `abilityLevel(R)=1` beweist nur einen erlernten Rang, nicht „bereit“. `respawn=0` beweist Leben, keinen verwendeten oder abgelaufenen Ult. Statistische Skillorder ist ebenfalls keine Live-Castquelle (`ui/overlay.js:545-580`). Diese Schlussfolgerungen sind semantische Abgrenzungen der belegten Felder, keine zusätzliche API-Auskunft.

### 2.2 Data Dragon / CommunityDragon

| Schicht | Ist / Wiederverwendung |
|---|---|
| Rust `data_dragon.rs:132-161` | Neueste Version aus `versions.json`, danach `/cdn/{ver}/data/{locale}/champion.json`; kein Champion-Detailendpoint oder Spellparser. |
| Rust `data_dragon.rs:20-29,182-202` | `ChampInfo{name,slug,tags,info_attack,info_defense,info_magic}`. Keine `spells`, Cooldown-Arrays oder R-Icons. Eine Erweiterung würde gemeinsame ChampMap-Verbraucher betreffen; nicht notwendig, um nur vorhandene Frontendicons zu nutzen. |
| Frontend `ui/shared.js:522-548` `loadMeta` | Version-/Locale-gebundener Loader mit `championFull.json`, `runesReforged.json`, `summoner.json`; laufende gleiche Requests dedupliziert (`:532-534`). |
| Frontend `ui/shared.js:568-590` | Aus `c.spells[0..3].image.full` wird `abilities:{Q:filename,...}`. Sonst Name/Slug/Tags/info/stats; der rohe Spellblock wird nicht erhalten, `cooldown`/`cooldownBurn` nicht normalisiert. Ob und welche Cooldownfelder die aktuelle echte Antwort enthält, ist hier nicht mit einem Netzwerkbeleg geprüft. |
| Frontend `ui/shared.js:691-704` `abilityIconUrl` | Wiederverwendbarer R-Icon-Builder aus manifestiertem Dateinamen; niemals `{Champion}R.png` raten. |
| Frontend `ui/shared.js:617-624,720-724` | `LolData.spells` betrifft **Summoner-Spells**, gespeichert werden nur `{img,name}`. Nicht mit Champion-QWER oder R-Cooldown verwechseln. |
| CDragon `ui/shared.js:265-285` | Aktuelle CDragon-Evidence-Loader holen Items/ItemData, keine Champion-Spell-Cooldowns. Der vorhandene Item-Haste-Tag (`:450-451`) ist eine Kategorisierung, keine komplette Live-Ultimate-Haste. |

**[INFERENCE]** Ein statischer R-Basis-CD-Katalog könnte in einem eigenen Modul oder mit gezielt erweitertem `loadMeta` entstehen. Er löst aber weder fehlende Castzeit, fremden R-Rang, effektive Cooldownmodifikatoren, Reset-/Recast-/Transformationsfälle noch Modusabweichungen. Ohne diese Belege wäre ein präziser Countdown weiterhin unbegründet. Keine feste Haste-Formel oder Sonderfallliste ist als Bestand implementiert oder hier freigegeben.

**Nachträglicher Spec-Abgleich:** `spec-ult-timers.md:117-123,244-251` belegt im dokumentierten Riotvertrag R-Rang/Identität, aber keine Cast-/Rest-CD-/Readyfelder; `championStats.abilityHaste` steht im aktuellen Doku-Beispiel, fehlt jedoch im älteren Gesamtsample. DDragon-`cooldown/cooldownBurn` und CDragon-Basiswerte sind als statische Kandidaten belegt, nicht als laufende Rest-CD. Das präzisiert die oben offengelassene Quellenprüfung, ersetzt aber keine echte Antwort-/HUDfixture für Companion.

### 2.2a Vorhandene sichtbare Capture-/OCR-Bausteine (kein Ult-Sensor)

- `src-tauri/src/augment_capture.rs:1-6,99-140` implementiert read-only Windows Graphics Capture für genau das per Klasse/Titel/Prozesspfad geprüfte League-Fenster: kein Desktopfallback, kein Prozessspeicher, keine Eingaben; Bilder bleiben lokal. `GameWindow`, `geometry` und Vordergrundprüfung sind vorhanden (`:93-152`).
- `Capture::start` und `Capture::latest` liefern einen BGRA-Ausschnitt in einen wiederverwendeten Puffer; lokale OCR stellt `Ocr::lines`/`lines_cancellable` bereit (`src-tauri/src/augment_capture.rs:191-214,277-305,400-440`). Das ist technische Aufnahme-/OCR-Infrastruktur, **keine** vorhandene R-CD-Ziffernerkennung, Teamframe-Farberkennung oder Ult-Identitätsbindung.
- Der Jungleobserver besitzt bereits einen separaten Thread und nutzt Capture mit eigener ROI (`src-tauri/src/jungle_tracker.rs:1171-1178,1303-1320`); `jungle_capture.rs:1-10,40-63` ist dagegen reine Geometrie. Ein neues Ultmodul darf den Gegnerobserver weder übernehmen noch dessen Opt-in erzwingen.
- **[INFERENCE]** Falls die parallele Spec ausschließlich bereits sichtbare eigene HUD-/Ally-Statuswerte als zulässige Quelle freigibt, können die generischen Aufnahme-/OCR-Bausteine wiederverwendet werden. Neue regionspezifische Kalibrierung, Identitäts-/Sichtbarkeits-/Frischegates und Bildfixtures wären eine tatsächliche neue Implementierung, kein kleiner Live-API-Feldextractor. Aus einem farbigen Ring oder Basis-CD allein folgt keine numerische Restzeit.

### 2.3 Bestehende Timer als UI-Vorlage / neuer Panelort

- `#timers` liegt bereits im vorhandenen transparenten `overlay`-Fenster, nicht in einem eigenen Timerfenster (`src-tauri/tauri.conf.json:25-39`; `ui/overlay.html:330-338`). Für Ult gibt es derzeit keinen DOM-Host.
- `renderTimers` prüft Master, InGame, `getTimersEnabled()` und bekannte Modi, versteckt ohne Daten (`ui/overlay.js:451-465`). `timerRowsData()` delegiert an `MinimapTimers` (`:394-395`). Death-Zeilen `{key,cls,lbl,val,rem,kind:"death"}` lesen direkte `players[].respawn`; Farbe basiert auf `team` (`ui/minimap-timers.js:59-64`).
- Zeitachsenlayout: `AXIS={refH:1080,h:561,horizon:360,rowH:26}`, Restzeit→Y, Dead-Events/Objektive <=30 s entfalten, Zeilen kollisionsarm stapeln; bei gleicher Struktur nur Text/top ändern (`ui/overlay.js:404-448,466-543`). Das ist Rendertechnik, kein Ult-Datenmodell.
- CSS der bestehenden Zeitachse ist inline in `ui/overlay.html:212-260` (`#timers`, `.tmx-*`), nicht in einer `overlay.css`. Eigenes `.opanel`-Styling ist vorhanden (`:61-76`). **[Vorschlag]** Eigenes `ui/ult-timers.js/.css` mit eigenem Panelhost im bestehenden Overlay, nicht die Objektiv-/Death-Zeitachse ersetzen. Ob Blitz-Parität Portraitreihe, Scoreboardzeile oder Zeitachse meint, muss die parallele Spec entscheiden.
- Beweglichkeit/Hold: Registry `LolData.OVERLAY_PANELS` (`ui/shared.js:947-954`), `overlayPanelPos_v1`, `PANEL_ANCHOR`, Pointerdrag und `overlayHold_v1` (`ui/overlay.js:45-48,69-126,153-161`). Neues Panel braucht Registry **und** echten DOM-Host vor Skriptstart, sonst dereferenziert die Schleife null.
- Renderlebenszyklus `renderAllPanels`/`listen("live")`/`visibilitychange`/Storageänderungen (`ui/overlay.js:672-717`); neues Modul dort nur anbinden. Ein countdownspezifischer lokaler Tick muss Quelle/Frische respektieren, nicht den Zeitstempel einer alten Backendantwort erneuern.

### 2.4 Commands, State, Persistenz, i18n

**Ist:** Es gibt keinen Ult-Command, Ult-Event, Ult-Settings-Key oder Ult-Panel in den hier geprüften Verträgen. Bestehende Timer nutzen Frontend-AppStorage `timers_v1`, Default an (`ui/shared.js:1020-1026`), Bindung `#timers-toggle` (`ui/main.js:6577-6583`, `ui/index.html:880-883`). Eigene Ränge kommen ausschließlich im `live`-Event. Ein neuer Command wird erst bei eigenem Backend-Snapshot/Konfiguration/Quellensensor nötig; Name/Response sind noch nicht festgelegt.

`Settings(OverlayPos)` persistiert Master und Ladebildschirmoptionen; Legacy x/y sind keine Panelpositionen (`src-tauri/src/settings.rs:13-48`). Autoritativer Master liegt in `AppState.overlay_control` (`src-tauri/src/state.rs:157-160,275-285`), nicht in einer zweiten lokalen Kopie. **[Vorschlag]** Neues Feature darf `timers_v1` nicht zu „Objektive + Ult“ erweitern; eigener Enable-Key/Owner und ggf. eigener Tauri-managed Zustand, dessen exakte Form nach Quellenentscheidung festgelegt wird.

Bestehende i18n-Vorlagen: `settings.timers`, `settings.timersDesc` (`ui/i18n.js:616-617`), `overlay.panel.timers`, `overlay.timers.now` (`:647-649`). Keine dieser Bezeichnungen umfasst belegte Ults. **[Vorschlag]** Neue Domain `ultTimers.*` für Titel/Enable/Quelle/Unknown/Unavailable und gegebenenfalls Manual/Observed/Stale. Konkrete finale Keyliste im Ticket nach Spec; jede neue sichtbare Zeichenkette en/de/es/ko, dynamische Sprache über `onI18nApply` (`ui/main.js:6957+`, `CLAUDE.md:173-177`). Kein eigener regulärer fr-Localevertrag; fr bleibt Easter-Egg.

## 3. Tests, Interaktionsmanifest, Fixtures

**Vorhandene Tests und Harness-Grenzen, nur gelesen:**

| Datei / Bereich | Was heute tatsächlich abgedeckt ist / bei Erweiterung mitziehen |
|---|---|
| `ui/tests/overlay-skills.test.mjs:6-39` | Overlay-Skillorder wird bei unveränderten QWER-Rängen und geänderter Empfehlung neu gezeichnet. Harness lädt `dom.js`, `minimap-timers.js`, `overlay.js` und stubbt `LolData` bewusst schmal. Neue unbedingte Ult-Methodenaufrufe brauchen aktualisierten Harness, dürfen diesen Rankvertrag nicht entfernen. |
| `ui/tests/augment-selection.test.mjs:161-165,216-219,257-261` | Weitere isolierte Overlay-Harnesses: zusätzliche Featureglobals/Registryeinträge müssen verträglich eingebunden oder explizit gestubbt werden; kein fremdes Feature wegen eines neuen Moduls deaktivieren. |
| `ui/tests/shared.test.mjs:370-386,644-657` | Holddefault und Dateinamen aus dem Abilitymanifest. `NautilusAnchorDrag.png` statt geratenem Champion-Q-Muster; R muss denselben manifestierten Pfad verwenden. |
| `ui/tests/shared.test.mjs:984-1021` | Version-/Locale-gebundener vollständiger Meta-Fallback auf einen Vorgängerpatch, Stalestatus und Backoff. Ein neuer statischer CD-Katalog darf nicht jüngste Itemversion mit alten Championdaten vermischen. Diese Tests enthalten nur Spell-Images, keine belegten Ult-Basis-CDs. |
| `ui/tests/minimap-timers.test.mjs:49-68,82-110` | Frische/Master/Hold/Layout, manuelle Camps und Objektivhistorie. Keine Ult-Casts. Übernahme eines Harness beweist nicht die Quelle einer neuen Countdownzahl. |
| `tests/preview/minimap-timers.spec.js:3-10,31-83` | Companion-Timermode, Kennzeichnung `Manual timer`/`M`, Hold/Master/Matchgrenze und kalibrierter Inhibitoranker inklusive Flip-Invalidierung. Diese manuellen/live getrennten Verträge erhalten. |
| `tests/preview/settings-previews.spec.js:88-101` | Holdcontrol für alle `OVERLAY_PANELS`, Zeilenzahl entspricht Registrylänge; neue Ultzeile mit vollständiger Tastaturbedienung ergänzen. |
| `tests/preview/interaction-manifest.js:29-30` | Overlaycontrols derzeit `count:24`, einschließlich `#timers-toggle` und dynamischer Holdselects; acht separate Junglecontrols. Neue Ultcontrols separat aufnehmen und Gesamtzählung durch einen Integrationsbesitzer korrigieren, nicht den bestehenden Timer umbenennen. |
| `src-tauri/src/live_client.rs:589-652,1058-1097` | Event-/Historien-/Rosterprojektion sowie Generations-, Sitzungs- und Identitätsregeln. Kein Test dieser Bereiche belegt einen ult-spezifischen Sensor. Neue Normalisierung muss fehlende Felder und ungültige Identität ausdrücklich testen. |
| `src-tauri/src/data_dragon.rs:205-309` | Rust-Championparser prüft ID/Slug/Tags/info und Fehler-/Fallbackfälle; kein Spell- oder Cooldownparser. Nur erweitern, wenn die beschlossene Architektur tatsächlich diese Rust-Schicht benutzt. |

**Fixture-/Mock-Verträge:**

- `tools/preview/mock-bootstrap.js:29-34,645-647`: `championFull.json`-Mock liefert Champions mit `spells` aus `abilityImages`, also Bilddateien ohne CD-Daten. Für einen neuen statischen Katalog wären echte dokumentierte synthetische CD-Felder und Missing-/Sonderfälle nötig; keine bloß zufällig passende neue Zahl.
- `tools/preview/fixtures.js:51-69`: generisches Livefixture mit Champion/Gold/Items/Spielzeit; `summonerSpells:[4,32]` ist bereits ein Previewfeld ohne Gegenstück im aktuellen Backend-`live`-Emit (`src-tauri/src/live_client.rs:199-229`). Das ist **kein** Ult-Datenbeleg.
- `tools/standalone/backend.js:505-520`: eigener Livepayload enthält `abilities:{Q:5,W:3,E:1,R:2}`, aber im Unterschied zum echten Rankobjekt kein `abilities.level`; Top-Level-`level` ist dort vorhanden. Ein neuer Ultvertrag muss Preview **und** Standalone bewusst same-shape mitziehen; bestehende Abweichungen nicht als Produktfähigkeit lesen.

**Neue gezielte Tests [Vorschlag, abhängig vom Quellenentscheid]:** vollständige Quelle vs. fehlender Cast/Rang/Haste; Rang 0 nicht als „bereit“ ausgeben; unbekannte Champion-/Spellform; nicht unterstützter Modus; Stale-/Disconnect-/Sessionwechsel; Zeitkorrektur und späte/überholte Antwort; R-Icon fehlt; Sprachwechsel; Master/Hold/Move; keine Regression der Skillorder und bestehenden Objektiv-/Death-Timer. Bei ausdrücklich manueller Variante: Nutzeraktion, Quellenkennzeichnung, Korrektur/Abbruch und Sessionreset getrennt prüfen. Tests dürfen keinen nicht existierenden automatischen Sensor durch synthetische Events vortäuschen.

## 4. Gemeinsame Dateien und Konfliktflächen

**[Vorschlag] Ownership:** Ein Feature-Ticket besitzt neue Ult-spezifische Modul-/CSS-/Testdateien. Ein einziges gemeinsames Integrationsticket besitzt die Bestandsdateien unten. Finale Dateinamen/Commandnamen/Payloads erst nach Spec-Synthese; diese Analyse erlaubt keine spekulativen Produktverträge.

| Gemeinsame Datei / enger Bereich | Integrationsbedarf / Konflikt |
|---|---|
| `src-tauri/src/live_client.rs:177-229,232-260,564-583` | Nur wenn die freigegebene Quelle zusätzliche Livefelder liefert: einheitliche Normalisierung/Reset statt zusätzlicher Pollschleife. Konflikt mit Jungle-Route, Minimap und Inhibitoren. QWER-Rankobjekt bleibt semantisch unverändert. |
| `ui/tauri-types.d.ts:252-278` | Etwaigen Ultquellen-/Snapshotvertrag samt optional/unknown/stale-Zuständen beidseitig ergänzen. Bei neuem Command/Event zusätzlich die entsprechenden Katalogstellen aktualisieren; kein „R:number“ mit zwei Bedeutungen. |
| `src-tauri/src/augment_capture.rs:93-152,191-214,277-305,400-440` | Bedingte Wiederverwendungsfläche für sichtbare HUD-/Ally-Beobachtung, keine fertige Ultlogik. Bestehende Augment-/Jungleconsumer und lokale Bild-/OCR-Grenzen erhalten; neue ROI-/Statusanalyse bevorzugt eigenes Ultmodul statt hier fachliche Mischlogik. |
| `ui/shared.js:522-590,691-704` | Statische Metadaten und Icons; nur bei beschlossenem CD-Katalog erweitern. Konflikt mit allen Metadatenverbrauchern und bestehendem Patch-/Locale-Fallback. |
| `src-tauri/src/data_dragon.rs:20-29,132-202` | **Bedingte** Fläche, kein Pflichtumbau: Rust-ChampMap unverändert lassen, wenn Frontendmetadaten genügen. Nicht zwei voneinander unabhängige Quellenkataloge etablieren. |
| `src-tauri/src/main.rs:423-455`; `src-tauri/src/state.rs:157-160,275-285`; `src-tauri/src/settings.rs:13-48` | Neue Managed-State-/Command-/Persistenzfelder nur wenn eigener Backendzustand tatsächlich beschlossen wird. Kein Umbau zu einem globalen Mutex oder zweiter Masterruntime. README-Commandtabelle bei neuem Command mitziehen (`CLAUDE.md:95`). |
| `ui/shared.js:947-989,1020-1026`; `ui/storage.js:9-12` | Neue Panelregistry/Enable-Persistenz und klassische Skriptkette; keine gemeinsame Bedeutungsänderung von `timers_v1`. Abhängigkeiten vor `overlay.js`/Settingscontroller laden. |
| `ui/overlay.html:7-8,330-340`; `ui/overlay.js:45-48,69-126,153-161,672-717` | Neuer DOM-Host, CSS, Panelanchor, Position/Hold/Master/Live-/Storagelebenszyklus. Gleichzeitiger Umbau durch Overlay-Tab, Jungle-Route und Minimap darf keine Hosts/Listener verlieren. Bestehendes `.tmx-*` unverändert erhalten. |
| `ui/index.html:880-900,1066-1067`; `ui/main.js:6577-6583,6633-6703,6782-6793,6957+` | Neue Settingskarte/Bindung, dynamische Holdrows, Modulzählung und i18n-Refresh. Owner des Overlay-Tabs entscheidet Kartenanordnung gemeinsam, kein verstecktes Ult-Opt-in über Timercheckbox. |
| `ui/i18n.js:616-617,647-649` | Neue vollständige en/de/es/ko-Domain statt Umdeutung bestehender Timertexte. Finale Keys abhängig von Auto-/Manuellspezifikation. |
| `tools/preview/mock-bootstrap.js:29-34,645-647`; `tools/preview/fixtures.js:51-69`; `tools/standalone/backend.js:505-520` | Statische und Livefixtures in allen Runtimearten konsistent ändern; eindeutige Demoquellenkennzeichnung, keine vorgetäuschte Echtzeitbeobachtung. |
| `tests/preview/interaction-manifest.js:29`; `settings-previews.spec.js:88-101`; `ui/tests/overlay-skills.test.mjs:6-39` | Neue Controls/Holdrow und isolierte Harnesses; ein Integrationsbesitzer aktualisiert Gesamtcounts und Scriptglobals. |

**Fullscreen ist ein eigener gemeinsamer Vertrag:** Die existierende Native-Brücke kennt ausschließlich Marker `{xPx,yPx,text,remainingSeconds,source,kind}`, `source=Manual|Live`, `kind=Jungle|Heal|Dragon|Baron|Inhibitor` (`src-tauri/src/native_overlay_bridge.rs:98-143`). Das Frontend veröffentlicht dort Minimap-Timermarker (`ui/overlay.js:909-920`). Es gibt in diesem Vertrag keine Ultportraits oder Unknown-/Readyzustände. Kein Ult als falschen Junglemarker tarnen; Native-Ausgabe nur über den zentralen Fullscreen-Renderer-/IPC-Entscheid integrieren. Abgleich mit der inzwischen vorliegenden `spec-fullscreen.md:3-11`: Der eigene Harness belegt keinen League-Zugriff; produktiv bleiben D-64-Fensterpfad und ehrlicher Fullscreen-Hinweis/Borderless-Opt-in maßgeblich. Diese Ist-Analyse erteilt keine neue Native-League-Freigabe.

## 5. Clean Cutover und Erhalt

- **Neues Feature, kein bestehender Ultimate-Sensor zu ersetzen.** QWER-Ränge, Skillorder (`ui/overlay.js:545-580`) und Objektiv-/Death-Zeitachse (`:451-543`) bleiben getrennt erhalten. Kein bloßes Umbenennen des heutigen Timerpanels.
- `timers_v1`, `overlayPanelPos_v1`, `overlayHold_v1` und die vorhandenen Panel-IDs bleiben lesbar und semantisch unverändert (`ui/shared.js:947-989,1020-1026`; `ui/overlay.js:45-48,153-161`). Neuer Panelkey ohne Legacyshim; keine automatische Aktivierung durch einen alten Timerkey.
- Falls ein gemeinsamer Metadatenkatalog entsteht, alle neuen Ultverbraucher auf genau diesen Vertrag migrieren, keine parallelen veralteten CDtabellen oder geratenen Iconpfade behalten. Unveränderte Bestandsverbraucher nicht unnötig auf einen zweiten Loader zwingen (`ui/shared.js:522-590,691-704`).
- Kein Eingriff in League, Memoryreading, Packetanalyse, Hook-/Inputautomation oder manipulativer Clientzugriff als Ausweg aus der Datenlücke; Read-only-/Vanguard-Grenze gilt weiter (`CLAUDE.md:17-24`).

## 6. Risiken und offene Entscheidungen für den Orchestrator

1. **Priorität: fehlender Beobachtungsvertrag.** Weder eigener noch fremder Castzeitpunkt ist in der aktuellen Projektion enthalten (`live_client.rs:177-229,564-583`). Fremd-App-UI oder statischer Basis-CD-Wert allein ist kein Beleg für Companion-Readiness. Die Spec muss öffentlich zulässige Quelle, Identität, Zeitbasis, Frische und Unknown-Fälle belegen. Andernfalls ausschließlich eine nach Spielerumfang und Riot-Policy freigegebene manuelle Alternative entscheiden oder unbelegten Countdown weglassen; eine manuelle Eingabe ist kein pauschaler Freibrief für Gegner-Ulttracking. D-04 nicht implizit überschreiben (`docs/DECISIONS.md:33-36`).
2. **Spielerumfang nach Spec begrenzt:** nur eigenes R und/oder sichtbare Allyzustände sind zur Synthese offen; **Gegner-Ulttracking ist keine Option**, auch nicht manuell/OCR. Riot-Primärankündigung und Klarstellung mit Inkrafttreten 13.03.2025 sind in `spec-ult-timers.md:97-115,284-287` belegt. Heute sind eigene R-Ränge vorhanden, fremde nur Championlevel (`live_client.rs:177-186,564-583`); Letzteres nicht in bekannten Ally-R-Rang übersetzen.
3. **Patch-/Modus-/Spellform offen:** Ein Basis-CD aus `championFull` würde noch keine exakte effektive CD beweisen. Quelle und Verhalten bei fehlenden/mehrteiligen/transformierten/resetbaren Fähigkeiten sowie Modusspezifika müssen explizit entschieden werden; vorhandener Loader speichert nur Images (`shared.js:568-590`). Keine ungeprüfte Vollständigkeitsbehauptung für alle Champions.
4. **Historie und Join-in-progress:** Ohne beobachteten Cast ist der Zustand unknown, nicht ready. Timer darf bei Reconnect/Sitzungswechsel oder Clockrücksprung nicht aus einer alten Sitzung fortlaufen; bestehende Session-/Generationsgrenzen als Muster erhalten (`live_client.rs:1058-1085`). Ob manuelle Schätzung zulässig ist, entscheidet Spec, nicht der Implementer.
5. **Runtime/Persistenz/Locks:** Eigene Laufzeitquelle, persistente Konfiguration getrennt; keine Locks über await/emit, einzelne Mutex/Atomics statt globalem Mutex (`CLAUDE.md:97-124`; `src-tauri/src/state.rs:8-23`). Eine UIeinstellung ist keine dauerhafte Speicherung eines Matchcastzustands.
6. **UIwahrheit und Alter:** Restzeit/Ready/Unknown/Manual müssen visuell und textuell unterscheidbar sein. Ein lokaler Animationstick ist keine neue Quellenbeobachtung; `observedAtUnixMs` gehört bereits zum Livevertrag (`live_client.rs:224-229`). Ein isolierter neuer Timer darf Master/Hold/Alt-Tab/DPI nicht umgehen (`overlay.js:153-161,732-748,893-899`).
7. **Regressionen/Mocks:** neue unbedingte Globals können schmale Overlay-Harnesses brechen (`overlay-skills.test.mjs:10-25`); neue Metadatenfelder können Fallbackfixture brechen (`shared.test.mjs:984-1021`). Backend/Typen/Preview/Standalone gemeinsam pflegen, nicht einen Mock zum Beweis einer echten Quelle machen.
8. **Abgleich mit gelandeter Spec:** `spec-ult-timers.md:7-11,117-151,238-251,282-289` bestätigt fehlenden LCD-Rest-CD-/Castvertrag und verbietet Blitz-Offset-/GEP-Übernahme ohne zulässigen Herkunftsnachweis. Kandidaten sind sichtbare eigene HUD-CD-Ziffern, sichtbarer Ally-Teamframestatus und explizit nur als Momentaufnahme die sichtbare Ally-Chat-CD. Kein Ringwinkel-/Basis-CD-Countdown, kein weiterlaufender angeblich exakter Chat-Timer. Endgültige Datentypen/Keys/Commands/Anzeigestil und reale visuelle Evidenz bleiben Synthesevoraussetzungen.

## 7. Grobe Ticketentwürfe und erlaubte spätere Checks

Diese Skizzen sind **keine finalen Implementierungstickets**; Main schreibt nach Datenquellen-/Spec-Synthese die exakten Dateien, beidseitigen Typen, i18n-Keys und einzeln nummerierten Akzeptanzkriterien.

1. **UT-Quellenvertrag/Normalisierung:** erst freigegebenen automatischen Sensor mit belegten Rohfeldern und Identität normalisieren **oder** ausdrücklich beschlossene, für diesen Spielerumfang policykonforme manuelle Quelle implementieren. Eigene Datei/Tests für den beschlossenen Vertrag; kein Quellenwechsel nach Belieben des Implementers. Akzeptanzidee: fehlender oder stale Beleg erzeugt kein Ready/Countdown; Messziffern bleiben datierte Beobachtungen statt frei fortgesetztem Exakttimer; Enemy-Slots sind ausgeschlossen; Sessionwechsel verwirft alten Zustand.
2. **UT-Statische Daten (nur falls benötigt):** manifestierter Champion-/R-Icon-/Basis-CD-Katalog mit Patch und Quellenstatus, reine Parserfixtures und fehlenden Feldern. Akzeptanzidee: tatsächliche Basiswerte mit belegt passendem Rang/Version; kein geratener Wert oder Bilddateiname. Kein vermeintlicher Ersatz des Castsensors.
3. **UT-Panel und gemeinsame Integration:** eigenes klassisches Modul/CSS mit Unit-/Previewtests, danach ein zentraler Owner für §4. Akzeptanzidee: eigenes Enable/Hold/Position, Master-/Sessionreset, en/de/es/ko, klare Quellen-/Unknownanzeige; bestehende Skillorder und Timer bleiben unverändert. README/Commandkatalog, tatsächliches Nutzerverhalten und Changelog nachführen, sofern die Featureimplementierung erfolgt.

**Gezielte spätere Checks (in dieser Analyse nicht ausgeführt):** `node --test ui/tests/overlay-skills.test.mjs ui/tests/shared.test.mjs ui/tests/minimap-timers.test.mjs` plus neue Ulttests; neue/angepasste Playwrightfälle sowie `tests/preview/settings-previews.spec.js` und `tests/preview/minimap-timers.spec.js` über den vorhandenen Previewrunner. Wenn Rustfelder betroffen: `cargo test live_client::tests` und bei tatsächlicher Metadatenerweiterung `cargo test data_dragon::tests` plus dedizierte Quellentests. Zentrale Vollgates gemäß `CLAUDE.md:28-81` nur durch den Integrationsbesitzer nach Zusammenführung. Keine echte League-/Captureprobe im Analyseauftrag.

