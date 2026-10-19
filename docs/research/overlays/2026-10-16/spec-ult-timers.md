# Feature 5 — `ult-timers`: Ultimate Timers Overlay

Stand: 2026-10-16. Analyse, keine Implementierung; kein League-/Clientzugriff, kein Fremdmodul ausgeführt.

## 1. Zusammenfassung und Empfehlung Blitz vs. OP.GG

**Empfehlung:** Blitz als UX-Referenz für **Verbündetenportraits**, nicht als Datenquellen-Vorbild. Eigene/verbündete **sichtbare Zustände** sind ein zulässiger Recherchepfad; ein exakter laufender Timer ist damit noch nicht belegt. **Gegnerische Ult-Timer sind verboten, auch manuell oder aus beobachteten Casts.** D-65 erlaubt ausschließlich Darstellung, nicht das Auslesen von Spell-/HUD-Speicher. [Quellen: B1–B7, R1–R3, P1–P3 unten.]

- **Blitz 3.0.9:** Settings und Flatbuffers senden nur Aktivierung, keine gegnerischen Cooldowns. Die native DLL dereferenziert offsetbasierte Objekte für Fähigkeiten und HUD-Geometrie; Flutter enthält passende Snapshot-/Cooldown-/Overlaymodelle. Damit ist der untersuchte Pfad **native Spielobjektdaten**, nicht eine Live-Client-CD-API oder OCR. Der vollständige Flutter-Selektor vom Hero-Spell zum Ally-Timer wurde nicht dekompiliert; diesen Rest nicht als beobachtete Implementierung ausgeben. [B1–B7, N1–N5, F1.]
- **OP.GG 3.1.4:** Ein `Enemy Skill Cooldowns`-Renderer liest Sekunden aus Text in `payload.overlayData.skill`; kein beobachteter Cast-/Restzeit-Tracker. Legacy `spell-check`-Koordinaten beweisen ebenfalls keinen aktiven Timer. LoL-GEP wird im untersuchten Backend nur mit `jungle_camps` und `augments` abonniert, **nicht** `abilities` oder `team_frames`. [O1–O5.]
- **Live Client:** `activePlayer.abilities.R` liefert Rang/Identität, **keine Rest-CD und keinen Castzeitpunkt**. `abilityHaste` und statische Basiscooldowns ersetzen diese fehlenden Signale nicht. [R1, R2, S1.]

## 2. Blitz-Verhalten

### Quellenregister (Pfade relativ zum jeweiligen RE-Snapshot)

Snapshotwurzel: `C:/Users/miche/ReverseEngineering/GameCompanions/`.

| ID | Quelle / genauer Umfang |
|---|---|
| B1 | `2026-10-16/Blitz/readable/src/gameHandlers/lol/constants.js:13-15`: `ULTIMATE_TIMERS.enabledKey = "isUltimateTimersEnabled"`. |
| B2 | `2026-10-16/Blitz/readable/src/gameHandlers/lol/overlaySettings.js:136,308-312`: `ultimate_timers`, Getter-Fallback aus. |
| B3 | `2026-10-16/Blitz/readable/src/gameHandlers/flatbuffers/index.js:108-113,223,269`: Aktivierungsserializer und Rückspeicherung. |
| B4 | `2026-10-16/Blitz/readable/src/gameHandlers/flatbuffers/generated/flatbuffers-lol/feature-timer.js:24-49`: ausschließlich `enabled`, `alwaysVisible`; beide Schema-Defaults true. Getter-Fallback bleibt trotzdem false. |
| B5 | `2026-10-16/Blitz/readable/src/gameHandlers/lol/index.js:84-106,231-235,335-355`: Injektionsauswahl, dynamische Offsets und deren IPC-Versand nach Injection. |
| B6 | `2026-10-16/Blitz/readable/src/injection-manager.js:17-20`: Legacy `blitz-overlay.dll`, Flutter-Pfad `blitz_league.dll`. |
| B7 | UI-Vorbeleg `C:/Users/miche/Documents/Companion-Overlay-Research-2026-10-10/blitz-overlays-2.png`, hier erneut geöffnet: „Display teammate ultimate timers on their portrait allowing you to always know when they're available.“ Vorschau vier verbündete Portraits, grüne Bereitschaftspunkte bzw. Zahlen `03`, `69` über Portraits. Das ist ein älterer **Werbe-/Settings-Screenshot**, kein 3.0.9-Ingame-Laufzeitbeleg. |

### Beobachtung

Die Konfiguration legt `ultimate_timers.enable` an und serialisiert `FeatureTimer(enabled, true)`. Die Konfigurationsstruktur enthält keine Spieler-ID, Castzeit, Spell-CD oder Serveranfrage dafür. [B1–B4.]

Der JS-Handler wählt ab Spielversion `16.17.0` bei Beta-Opt-in `blitz_league.dll`, sonst den Legacy-Renderer; er lädt dynamische Offsets und sendet diese nach erfolgreicher Injection als `generateJson("1000", await offsetsData)`. [B5, B6.] Dies belegt den nativen Integrationsweg, nicht automatisch jede denkbare Datennutzung.

### Native Befunde (Blitz 3.0.9)

Untersuchte **Kopie**: `2026-10-16/Blitz/original/resources/binaries/blitz_league.dll`, SHA-256 `beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3`; Zuordnung `2026-10-16/Blitz/reports/native-inventory.json`. Adressen sind statische VA bei Imagebase `0x180000000`; für `.text` gilt Datei-Offset = VA − `0x180000000` − `0xC00` laut zugehörigem `metadata.json`. Untersuchung per isoliertem radare2 6.2.4; **keine REA-Evidence-ID für diese Shell-Befunde erfinden**.

| ID | Binärstelle / Beobachtung |
|---|---|
| N1 | `blitz_league.dll` VA `0x180027e50–0x180027e89` (Datei `0x27250–0x27289`): schreibt Schlüssel `baseCooldown`; Aufrufe `0x180034b20` und `0x180073690` liefern den Float. `0x1800736e5–0x18007377b` dereferenziert eine Slot-Pointertabelle und weitere Objekte, liest rangindexierten Float; `0x180034b5c–0x180034b60` addiert ein dynamisch nachgeschlagenes Offset zum übergebenen Objektpointer. **Kein HTTP-/Pixelpfad an diesen Stellen.** |
| N2 | VA `0x180027b89–0x180027baf` (Datei `0x26f89–0x26faf`): Spellobjekt-/Slotzugriff; `call 0x180033700`, danach `movss xmm6,[rax]`, `maxss`. VA `0x180027ebf–0x180027f16` (Datei `0x272bf–0x27316`): `expireCooldown` wird aus dem zuvor gelesenen Wert erzeugt, mit einer Zeit verglichen bzw. als leer/numerisch serialisiert. Die Getterfunktion `0x180033700` liefert Objektpointer plus Offset aus einer Hash-Tabelle. |
| N3 | VA `0x18002ce62–0x18002ce76` (Datei `0x2c262–0x2c276`): iteriert Objektpointer und ruft die Snapshotfunktion `0x180027570` für jedes Objekt. Dieselbe Snapshotfunktion serialisiert `team` (VA `0x1800276e8`), `slot` (VA `0x180027bff`, Immediate `0x746f6c73`), `baseCooldown`, `expireCooldown`. Nicht mit einem nachgewiesenen Enemy-Ult-Renderer gleichsetzen. |
| N4 | VA `0x18003d630–0x18003d701` (Datei `0x3ca30–0x3cb01`): läuft HUD-Objekte ab, sucht per Stringvergleich `TeamFrame0_UltCooldownFX`, merkt den Index, prüft Sichtbarkeit und liest mit `0x18006fea0` dessen Rechteck. VA `0x18003d732–0x18003da0a`: serialisiert `id,x,y,width,height`; Breite/Rechteckdifferenz VA `0x18003d8f2–0x18003d8fc`, Höhe VA `0x18003d99d–0x18003d9a2`. Das ist **HUD-Objektspeicher**, keine Bildschirmaufnahme. |
| N5 | VA `0x18005cf3f–0x18005cfbf` (Datei `0x5c33f–0x5c3bf`): registriert `ultimate_timers`, speichert Featureobjekt bei Manager `+0xE0`. VA `0x18003fd82–0x18003fdac` (Datei `0x3f182–0x3f1ac`): prüft Featurebyte `+0xA8`, ruft N4 auf und reicht Snapshot an Featureobjekt weiter. |

Zusätzliche Stringbelege aus `2026-10-16/native-reports/<DLL-SHA>/strings.json`: `SpellResourceInfo_cooldown_base` Datei `0x141C38`, `baseCooldown` `0x143450`, `expireCooldown` `0x143460`, `cooldown_expire` `0x143528`, `TeamFrame0_UltCooldownFX` `0x144700`, `ultimate_timers` `0x148058`. **Strings allein wären kein Datenflussbeweis; N1–N5 liefern die ergänzenden Xrefs/Instruktionen.**

**[INFERENCE]:** Der untersuchte Blitz-Pfad gewinnt Spellwerte und Anker durch native In-Process-Dereferenzen, gespeist von dynamischen Offsets. Das verletzt Companion D-01 unabhängig davon, ob ein Verbündetenzustand auch sichtbar ist. Kein Beleg für OCR/Live-Client-CD als Quelle dieses Pfades. Ein generischer Ability-Snapshot kann mehrere Teams enthalten; daraus folgt nicht, dass Blitz gegnerische Ult-Timer anzeigt. [B5, N1–N5.]

### Flutter-Views

F1: `2026-10-16/Blitz/original/resources/binaries/flutter/app.so`, SHA-256 `60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1`; gleichnamiger `native-reports/<SHA>/strings.json`, Datei-Offsets:

- `0x470EE0` `UltimateCooldownTimer`, `0x4FEAC0` `UltimateTimersOverlay`.
- `0x4762D0` `liveUltimateTimersUi`, `0x556390` `liveSummonerUltimateCooldownEndsAt`.
- `0x5F9CD0` `UltimateTimersInterfaceSlotSnapshot(id:`, `0x572240` `get:ultimateSpell`.
- `0x50B9F0` `baseCooldown`, `0x6C2950` `expireCooldown`.
- `0x4B2B60` `package:game_league_of_legends/src/overlay/ultimate_timers/widgets/ultimate_cooldown_timer.dart`.
- `0x535830` `.../providers/live_summoner_spell_cooldown.dart`, `0x690E10` `.../ultimate_timers_overlay.dart`.
- `0x45A830` `liveUltimateTimersRectIntersectsWithSurrenderRectProvider`.

**Beobachtung:** passende Modell-/Provider-/Widgetidentitäten sind im frischen AOT-Artefakt vorhanden. **[INFERENCE]:** Sie passen zur Verbindung von N1/N2-Spellwerten und N4-Portraitgeometrie. **Unbekannt:** vollständige Flutter-Implementierung, exakter Ally-Filter, Restzeitformel/Rundung und tatsächlich ausgeführte Surrender-Kollisionsregel. Keine übernommenen Adressen aus 3.0.7 als 3.0.9 ausgeben.

## 3. OP.GG-Verhalten

OP.GG-Quellenwurzel: `2026-10-10/OP.GG/readable/` (3.1.4-Snapshot laut Auftrags-README unverändert).

| ID | Quelle / Beobachtung |
|---|---|
| O1 | `assets/react/LoL.c4a25cd8.bundle.js:8620-8870`: `Nt` nimmt `payload.overlayData.skill`, ordnet `Q,W,E,R` zu, zeigt Titel `overlay.lol.enemy-skill-cooldowns`. Sekunden werden per Regex `Cooldown:\\s*(\\d+)s` bzw. `(\\d+)s` extrahiert. Kein dortiger Countdown oder Castempfang. |
| O2 | Gleiches Bundle `:14120-14142`: Renderer wird für geplantes Panel `enemy-lane-skills` eingebunden. `:13730-13890`: `scheduled.overlay.show`-Payload und Positionierung. Der Ursprung der Textwerte außerhalb dieses Renderers ist nicht nachgewiesen. |
| O3 | Gleiches Bundle `:12770-12774,13163-13170,13240,13276,13543-13549`: Legacy-`spell-check`, gespeicherte Koordinaten und Toggle. Keine bestätigte aktuelle, erreichbare Summoner-/Enemy-Ult-Timerfunktion. |
| O4 | `assets/main/main.js:28420-28422,28878-28899`: LoL-Spiel-ID `5426`, Abonnement nur `jungle_camps`,`augments`; `:29084-29125` entsprechender Dispatcher. Nicht die GEP-Dokumentationsliste mit OP.GGs tatsächlichem Abonnement verwechseln. |
| O5 | `assets/main/main.js:12432-12486,12510-12530`: Live-Client-Reads `activeplayer`,`gamestats`,`playerlist`,`eventdata`,`allgamedata`; `abilities`-Loop summiert `abilityLevel` für freie Skillpunkte, nicht Cooldown. |

**Eindeutige Datenquellenantwort:** Für OP.GGs hier gefundene Enemy-CD-Karte ist die unmittelbare Quelle **ein geplantes AI-/Panel-Textpayload**, nicht ein belegter GEP-Enemy-Spellzustand. Wer diese Texte anhand welcher Daten erzeugt, bleibt unbekannt. Es gibt keinen ausreichenden Beleg, OP.GG 3.1.4 als funktionierenden automatischen gegnerischen Ult-Tracker zu beschreiben. [O1–O5.]

### Was Overwolf GEP tatsächlich dokumentiert

G1: [Overwolf LoL Game Events](https://dev.overwolf.com/ow-native/live-game-data-gep/supported-games/league-of-legends/) (Abschnitte `abilities`, `live_client_data`, `team_frames`; abgerufen 2026-10-16).

| GEP-Feld/Event | Dokumentierter Vertrag | Grenze |
|---|---|---|
| `live_client_data.active_player` | `abilities.R` enthält `abilityLevel`, Name, ID, Raw-Strings; Championstats u. a. `abilityHaste`. | Kein zusätzlicher Rest-CD-Wert im Beispiel. |
| `live_client_data.all_players/events/game_data/port` | Spiegelung des Clientdatenbereichs. | Kein dokumentierter gegnerischer Ult-Feed. |
| `abilities` Info `stack` | Eigene permanente Stacks ausgewählter Champions, seit GEP 238.0. | Kein per-player Spellbook. |
| Event `ability` | Nummer 1–4; Auswahl/Tastendruck; kann noch abgebrochen werden. | Nicht mit erfolgreichem Cast verwechseln. |
| Event `usedAbility` | Aktivierung des Spielers, JSON `{ "type": "4" }` für Ult; seit 0.31; für Udyr deaktiviert. | Kein Caster-/Teamfeld im dokumentierten Payload; **kein Beleg für gegnerische Nutzung**. |
| Event `abilityReady` | Fähigkeitsnummer, CD vorbei; seit GEP 277.0. | Kein numerischer Resttimer und keine Gegneridentität. |
| `team_frames` / `game_info.team_frames_0..3` | `{"ult_cd":47}` in Sekunden; vier Teamframes von links nach rechts; seit GEP 193.0. | Ally-Teamframe-Pfad, nicht zehn Spieler; Dokumentation sagt nicht, wie intern erhoben. OP.GG abonniert ihn hier nicht. |

G2: [GEP-Grundlagen](https://dev.overwolf.com/ow-native/live-game-data-gep/live-game-data-gep-intro/) verlangen Feature-Abonnement; Ereignisse können fehlen/temporär abgeschaltet sein. Keine Annahme, GEP sei eine frei austauschbare oder D-01-konforme Companion-Quelle: interner Erhebungsweg ist nicht in dieser Dokumentation belegt. [G1, G2, O4.]

## 4. Datenquellen, Auslöser und Policy-Einstufung

### Riot-Policy: Wortlaut und Datum

P1: [Riot Developer Portal — LoL, Developer API Policy / Game Integrity](https://developer.riotgames.com/docs/lol#developer-api-policy_game-integrity), abgerufen 2026-10-16:

> Products must not use or incorporate information not present in the game client that would give players a competitive edge (e.g., automatically or manually allowing tracking enemy ultimate cooldowns), especially when such data is not already accessible through regular gameplay.

P2: [Dieselbe Seite — Game Policy / Examples of Unapproved Use Cases](https://developer.riotgames.com/docs/lol#game-policy):

> Products may not provide any game-session-specific information that would be previously unknown to the player.

P3: Primärankündigung [Riot Games Developer Relations, 11.03.2025](https://x.com/RiotGamesDevRel/status/1899532362637250955):

> To maintain fair play, we’ve updated our policy to prohibit Enemy Ultimate Timers , effective March 13, 2025, 12AM PDT. Third-party apps must remove this feature by then or risk API key deactivation.

[Offizielle Klarstellung](https://x.com/RiotGamesDevRel/status/1899535552585842773):

> To clarify, this includes automatic or manual enemy ultimate timers.

**Bewertung:** Das Datum ist damit primär belegt: Inkrafttreten **13.03.2025, 00:00 PDT**, nicht bloß „irgendwann seit März“. Gegnerische Ults sind ausdrücklich erfasst; eigene und verbündete sichtbare Informationen sind nicht in diesem speziellen Verbot genannt. Das ist keine pauschale Riot-Freigabe jeder Erhebungsmethode. Auch öffentliche APIs, OCR oder manuelle Bedienung heben das Enemy-Verbot nicht auf. [P1–P3.]

### Riot-Live-Client-Vertrag

R1: [Riot LoL — Live Client Data API](https://developer.riotgames.com/docs/lol#game-client-api_live-client-data-api), `activeplayer`/`activeplayerabilities`: `activePlayer.abilities.R` hat `abilityLevel`, `displayName`, `id`, `rawDescription`, `rawDisplayName`. Kein `cooldown`, `remainingCooldown`, `castTime` oder `ready`. `activePlayer.championStats.abilityHaste` ist im aktuellen Doku-Beispiel vorhanden. Der ältere [Gesamtsample](https://static.developer.riotgames.com/docs/lol/liveclientdata_sample.json) hat dieses Haste-Feld noch nicht: Dokumentationsversionen nicht als identische Liveantworten behandeln.

R2: [Riot offizielle Eventsamples](https://static.developer.riotgames.com/docs/lol/liveclientdata_events.json): GameStart, MinionsSpawning, FirstBrick, TurretKilled, InhibKilled, DragonKill, HeraldKill, BaronKill, ChampionKill, Multikill, Ace. **Kein Ability-/Ultimate-Cast oder CD-Ready-Ereignis dokumentiert.** Begrenzter Negativbeleg für dokumentierten Vertrag/Sample, kein Beweis über jedes unveröffentlichte interne Spielevent. `eventdata` reicht daher nicht als Implementierungsquelle für Ult-Timer.

R3: [Champion ability / Kit](https://wiki.leagueoflegends.com/en-us/Champion_ability#Kit) ist eine ergänzende **Community-Quelle, keine Riot-Freigabe und kein aktueller eigener Screenshot**: Ally-Kreis schwarz = nicht gelernt, blau/radial = CD, grün = verfügbar; exakte Ally-CD wird beim Ping im Chat ausgegeben. Scoreboard-R-Kreis ist pingbar; **Statusanzeige beschreibt die Quelle ausdrücklich für Allies**. Ein gegnerischer pingbarer R-Slot ist nicht gleich gegnerischer Bereitschafts-/Rest-CD-Anzeige. Aktuelle Pixel-/Zifferndarstellung und Sondermodi müssen mit autorisiertem Material belegt werden, ohne das Spiel für diesen Auftrag zu starten.

Einstufungsbasis: `docs/DECISIONS.md:14-17` D-01; `:33-36` D-04; `:499-510` D-65. Klassifikationen sind **Vorschläge**, keine Änderung dieser Entscheidungen. Bei `erlaubt-mit-D-65` betrifft die Bedingung nur native exklusive Vollbildausgabe; im normalen externen Renderer bleibt die Datenquelle separat zu bewerten.

## 5. Zustandsautomat

### Fremd-App — belegter Minimalpfad

| Zustand / Übergang | Beleg |
|---|---|
| Setting fehlt → Ultfeature aus | B2. |
| Setting an → aktiviertes Timerfeature mit `alwaysVisible=true` konfigurieren | B3, B4. |
| Native Feature aktiv → HUD-Teamframe-Snapshot erzeugen / weiterreichen | N4, N5. |
| HUD-Element nicht sichtbar / Rechteck nicht lesbar → diesen Slot nicht in Snapshot übernehmen | N4 (`test al`; Sprünge `0x18003d6ea`, `0x18003d701`). |
| Genaue Ready-/Cooldown-/Unlearned-Übergänge, Fade, Null-CD, Reconnect | **Unbekannt:** Flutter-Code nicht rekonstruiert; B7 zeigt nur Vorschau. |

### Companion — vorgeschlagener, nicht aus Blitz behaupteter Vertrag

| Zustand | Eintritt / Ausgabe | Austritt |
|---|---|---|
| `disabled` | Opt-out, falscher Spielkontext; keine Anzeige. | Autorisierter Quellenkontext + Opt-in. |
| `unknown` | Fehlende/unscharfe/verdeckte Aufnahme oder uneindeutige Zuordnung. **Keine Zahl und kein Ready aus Zeitablauf.** | Frische eindeutig gebundene Beobachtung. |
| `unlearned` | Eigenes `R.abilityLevel=0` oder eindeutig sichtbarer Ally-Indikator; keine CD. | Frische gegenteilige Beobachtung, nicht nur Championlevel 6. |
| `ready-observed` | Sichtbarer, eindeutig erkannter Bereitschaftsindikator. | Frischer anderer Zustand oder Verlust der Beobachtbarkeit. |
| `cooldown-observed` | Sichtbarer CD-Indikator; ohne Ziffern nur „nicht bereit“, kein numerischer Timer. | Neue Beobachtung; nicht Countdown auf Basis-CD. |
| `numeric-snapshot` | Tatsächlich sichtbare eigene CD-Ziffer oder verbündete gepingte Chat-CD mit Capture-Zeit. Zeigt Messwert und Alter, keine behauptete Dauerwahrheit. | Neue Messung oder Verlust/Gültigkeitsende; letztere Schwelle muss erst belegt werden. |
| `enemy-disallowed` | Enemy-Slot darf gar nicht als Timerquelle aktiviert werden. | Kein manueller/OCR-Fallback. |

Diese vorgeschlagenen Zustände folgen D-04 und R1–R3/P1–P3. Kein Championlevel-zu-Ultrang-Raten und kein Ringwinkel-zu-Sekunden-Raten.

## 6. Konstanten und Timings

| Wert | Bedeutung / Evidenz |
|---|---|
| `false` | Getter-Fallback für Ultfeature; B2. |
| `true` | Serialisiertes `alwaysVisible`; B3; **keine** FPS-/Updatefrequenz. |
| `16.17.0` | Versionsgrenze alter/neuer Blitz-DLL; B5. |
| `5426` | OP.GG LoL-GEP-ID; O4. |
| `1..4`, `4=R` | GEP-Fähigkeitsnummern; G1; nicht gleich Blitz- oder Riot-Slot-ID. |
| `[130,115,100]` Sekunden | Ausschließlich statischer Annie-R-Basiscooldown Patch `16.20.1`, nicht live verbleibend; S1. |
| Sekundenwerte `03`,`69` | Nur Marketingvorschau B7, keine Timingkonstanten. |
| Native Pollrate, Tickintervall, Animation, Text-Rundung, OCR-Fehlerschwelle | **Unbekannt; keine Zahlen festlegen.** |

S1: [Data Dragon Annie, Patch 16.20.1](https://ddragon.leagueoflegends.com/cdn/16.20.1/data/en_US/champion/Annie.json), `data.Annie.spells[3]`: `id="AnnieR"`, `maxrank=3`, `cooldown=[130,115,100]`, `cooldownBurn="130/115/100"`. `cooldown` ist das numerische Rangarray, `cooldownBurn` die Anzeigezeichenfolge. Nicht `champion.json` (Übersicht ohne individuelle Spellblöcke) mit Champion-Detaildatei verwechseln.

S2: [CommunityDragon Annie](https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/champions/1.json), `spells` mit `spellKey="r"`, `cooldownCoefficients=[130,115,100,100,100,100]`, R-Iconpfad. `global/default`, nicht der hier erfolglos versuchte `global/en_us`-Pfad. Das ist statische Kataloginformation, kein aktueller Cast. `latest` ist unversioniert; für Produktnutzung Patch pinnen.

S3: [Riot — Preseason 2021 Champion Class Item Goals, Cooldown Reduction Rework](https://www.leagueoflegends.com/en-us/news/riot-games/preseason-2021-champion-class-item-goals/): 10 Ability Haste = 10 % mehr Casts. **[INFERENCE, mathematische Umformung]:** für eine gewöhnliche nur von allgemeiner AH beeinflusste Fähigkeit `theoreticalCooldown = baseCooldown[rank-1] / (1 + abilityHaste/100)`. Nicht `AH` als Prozent-CDR verwenden. Ultimate-spezifische Modifikatoren, Refunds, Resetmechaniken, Recasts, Channels und Sondermodi sind damit **nicht** vollständig modelliert. Kein `endsAt` ohne tatsächlichen Cooldownstart; R-Tastendruck kann Auswahl, Abbruch oder Recast sein. [S3, G1, R1, S1-Tooltip.]

## 7. Geometrie

**Beobachtung:** Blitz ermittelt pro Slot `id,x,y,width,height` aus dem Spiel-HUD, keine festen 1920×1080-Portraitkoordinaten. N4 liest Ecken und bildet Differenzen für Breite/Höhe. B7 verankert Zahlen oberhalb der Ally-Portraits. Es ist **kein Minimap-Timer**. Flutter enthält Surrender-Rechteck-/Schnittmengenprovider, aber deren tatsächliches Ausblenden ist nicht bewiesen. [N4, F1, B7.]

**Unbekannt:** vollständige Umrechnung der HUD-Rect in Flutter-Layout, DPI, Pixeloffset für Text, Portraitsortierung/-seitenwechsel, Skalierung, Deckung mit Surrender-UI und Sondermodi. Diese Werte dürfen nicht aus dem verkleinerten Settingsvorschaubild als Spielkoordinaten übernommen werden.

**[INFERENCE / Companion-Entwurf]:** WGC darf nur sichtbare Portrait-/Status-ROIs lokalisieren. Aufnahme in physischer Clientkoordinate, Darstellung an genau diesem beobachteten Rechteck. Auflösung, HUD-Scale, vertikale/horizontale Teamframes und Links-/Rechtskonfiguration erfordern eigene visuelle Evidenz; bei nicht lokalisierbarem HUD `unknown`. Vollbildausgabe getrennt nach D-65.

OP.GG Legacy `spell-check`: `180×336`, `x=20`, `y=height−336−20−20−20`, **kein Blitz-Portraitlayout** [O3]. Enemy-Skill-Karte hat standardmäßig Breite 252 und 46×46-Fähigkeitsicons, vier Spalten; das ist eine Informationskarte, keine Timergeometrie [O1].

## 8. Assets

- Blitz AOT enthält `icons/ultimate.svg` bei Datei `0x5FB4C0`; nur **Ressourcenname** belegt, keine SVG-Bytes. Paketmanifeste `2026-10-16/Blitz/reports/original-manifest.json:988-1003` nennen 2-Byte Asset-/Fontmanifeste. Kein nachgewiesenes separat extrahiertes Ultimate-SVG zum Kopieren. [F1.]
- Vorschau B7 ist Referenzmaterial, keine produktive Statusquelle.
- Zulässige eigene Portrait-/Spellassets aus patchgebundenem Data Dragon: `spells[3].image.full` (Annie `AnnieR.png`); Riot dokumentiert Champion-Ability-Assets unter [Data & Assets](https://developer.riotgames.com/docs/lol#data-dragon_data-assets). Nicht `{Champion}R.png` generisch erraten; Sonderfähigkeiten unterscheiden sich. [S1.]
- CDragon R-Assetpfad: `/lol-game-data/assets/ASSETS/Characters/Annie/HUD/Icons2D/Annie_R1.png` [S2].
- OP.GG nimmt Metadaten-`image_url` je Spell; kein Beleg für ein universelles Enemy-Ult-Timerasset [O1].

## 9. UI, Animation und Interaktion

**Beobachtung:** Blitz-Vorschau zeigt Ziffern am Teamframe bzw. grüne Punkte, Settings-Toggle an. Kein beobachteter manueller Timerstart oder Enemy-Portraittimer. Native Aktivierungs-/Sichtbarkeitsgates sind belegt; Fade/Mouse-/TAB-/Tooltipverhalten für Ult-Timer nicht. [B7, N4/N5.]

**OP.GG:** Titel „Enemy Skill Cooldowns“, vier QWER-Spalten, statischer Regex-Sekundenwert oder `-`, Payload muss als geplantes Panel ankommen; peripheres Panel-Timeout ist nicht Spell-Cooldownablauf. Kein Schluss „OP.GG trackt Casts“, nur weil dieser Titel existiert. [O1, O2.]

**[INFERENCE / Empfehlung]:** Für Companion sichtbaren Ally-Status mit Text/Shape neben Farbe kennzeichnen; numerischen Messwert als „beobachtet“ plus Zeit-/Alterskontext ausweisen. Kein Ready-Wechsel bei selbst berechnetem Ablauf. Unsichere/fehlende Quelle blendet aus statt Platzhalter zu liefern. Keine automatische Ping-/Tastenbedienung, kein Enemy-Ult-Toggle. [D-01/D-04, P1–P3, R3.]

## 10. Übernehmbare Code-Stellen

Wörtlich aus `2026-10-16/Blitz/readable/src/gameHandlers/lol/overlaySettings.js:308-312`:

```js
function getUltimateTimersSettings(lolSettings) {
  return {
    enable: lolSettings[ULTIMATE_TIMERS.enabledKey] || false,
  };
}
```

Wörtlich aus `2026-10-16/Blitz/readable/src/gameHandlers/flatbuffers/index.js:108-113`:

```js
// Create structure ultimate timers.
const flatUltimateTimers = FeatureTimer.createFeatureTimer(
  builder,
  isActive(overlay.ultimate_timers),
  true,
);
```

**Bewertung:** Die Opt-in-/Datenlosigkeitssemantik lässt sich übernehmen; Flatbuffers oder native Spellgetter sind keine erforderliche Companion-Architektur. Der Kommentar „Create structure ultimate timers“ beschreibt nur Konfiguration, nicht Herkunft der Zeitdaten. [B2–B4.]

Wörtliche zentrale Native-Operationen (radare2, kein Originalquellcode):

```asm
; blitz_league.dll VA 0x180027b99–0x180027ba2
mov rcx, qword [rax + rbx*8]
call 0x180033700
movss xmm6, dword [rax]
; VA 0x18003d682
lea rdx, [TeamFrame0_UltCooldownFX]
```

Diese Stellen sind **Ausschlussbelege**, nicht übernehmbarer Produktcode. [N2, N4.]

REA: `analyze_javascript_application` auf dem frischen extrahierten LoL-Unterbaum erzeugte Parent-Evidence `ev_7762a639fd8c118ba99498426611a90f24434df80332743233673fbf0faa51cc` (14 Dateien, 13 JS geparst, 0 Parsefehler; semantische Abdeckung ausdrücklich unknown). Summary `ev_d25a19e2cadd180cb9cc736a12a7fb62c770de04234f1f7126a51e851006a41d`. Ein fokussierter Trace des Literal-Settingschlüssels lieferte **keinen Graphseed**: `ev_92d33434e712fe21b0ca74df6067abe33b9ecb2f89abcc3dbc7b710536f9e578`; laut Tool kein Abwesenheitsbeweis. Daher werden konkrete JS-Aussagen oben aus Datei:Zeile und native Aussagen aus tatsächlichen Binärinstruktionen belegt, nicht aus einer überinterpretierten Graphzusammenfassung.

## 11. Erlaubte Alternativen mit Bewertung

Genauigkeit/Latenz/Aufwand ohne Messung sind als **[INFERENCE]** bewertet; keine erfundenen Millisekunden oder Produktionsfreigaben. Einstufung bezieht sich auf die konkrete angegebene Verwendung, nicht den Transport allein.

| Alternative / tatsächliche Quelle | Genauigkeit und Latenz [INFERENCE] | Fehlerbilder / Aufwand [INFERENCE] | Vorschlag gegen D-01/D-04/D-65 und Riot |
|---|---|---|---|
| **a1 Eigene Ult: LCD `abilities.R.abilityLevel` + Data Dragon `cooldown`/`cooldownBurn` bzw. CDragon `cooldownCoefficients` + `championStats.abilityHaste`** [R1,S1–S3] | Exakte dokumentierte Rang-/Katalogwerte; theoretische Dauer nur unter Standardannahmen. Latenz Poll/Katalogabruf, kein Castsignal. **Keine Restzeit.** | Patch-/Ability-ID-Abweichung, spezielle R-Modifikatoren/Refunds, Recasts, fehlendes Hastefeld. Aufwand niedrig–mittel für reine Informationsanzeige. | **erlaubt als gekennzeichnete statische/theoretische CD-Information**, nicht als laufender Timer; **verboten als behaupteter Exakttimer** nach D-04 ohne gemessenen Start und aktuelle CD. D-01-Transport zulässig; D-65 nur für Ausgabe. |
| **a2 Eigene sichtbare HUD-CD-Ziffern per WGC/OCR** [R3; Methodik gemäß Auftrags-README:26–30] | Messung genau dessen, was das HUD aktuell zeigt, einschließlich dessen Rundung; Latenz Capture+OCR, hier nicht gemessen. | Unlesbar, überdeckt, Recast-/Mana-/Disablezustand, HUD-Scale. Aufwand mittel–hoch. | **erlaubt**, im nativen exklusiven Vollbild **erlaubt-mit-D-65**. Nur tatsächlich abgelesene Werte, kein frei fortgeführtes Exakttiming; visuelle Quellenvalidierung erforderlich. |
| **b1 Verbündete sichtbare Teamframe-/Scoreboard-Ultkreise, WGC-Template/Farberkennung** [R3; B7 als UX, nicht Messbeleg] | Bereitschaft/ungelernt/CD-Zustand, **nicht exakte Sekunden aus dem Ring**. Latenz Capture+Erkennung. | Farbe allein bei Farbschwächemodus/Skins/Abdeckung unsicher; Frame nicht sichtbar; Zuordnungsfehler. Aufwand mittel–hoch. | **erlaubt** für beobachteten Status; **erlaubt-mit-D-65** nur wegen Ausgabe. Ring+geschätzter Rang/Haste→Sekunden wäre D-04-Verstoß. |
| **b2 Verbündete bereits manuell im Spiel gepingte CD-Zahl im sichtbaren Chat per WGC/OCR** [R3, sekundäre HUD-Dokumentation] | Tatsächliche numerische Momentaufnahme zum Ping, keine permanente Echtzeit-CD. Latenz menschlicher Ping+Capture+OCR; Alter ausweisen. | Chat ausgeblendet, lokalisierter Text, falscher Spieler, zwischenzeitlicher Refund/Reset. Aufwand hoch, aktuelle visuelle Referenz fehlt. | **erlaubt als datierte Beobachtung**, ggf. **erlaubt-mit-D-65**; keine automatische Ping-Eingabe (D-01). Noch kein belegter universeller numerischer Timer. |
| **c Gegner: Scoreboard-R-Slot / sichtbarer Ult-Cast / manuelle Meldung** [R3,P1–P3] | Sichtbarer Einsatz kann als damaliges Ereignis erkennbar sein; **daraus weder aktueller Restwert noch Bereitschaft**. Scoreboard-Status ist nicht für Enemy-CD belegt. | Unbekannter Rang/Haste/Refund/Caststart, Fog, Recast. Hoher Erkennungsaufwand wäre kein Policy-Ausweg. | **verboten für Ult-/Cooldown-Tracking**, automatisch **und manuell**, auch bei vollständig beobachtetem Einsatz. D-65 ändert Riot-Policy nicht. Keine numerischen oder „bereit um“-Prognosen. |
| **d LCD `eventdata`** [R2] | Verlässlicher dokumentierter Vertrag für andere gelistete Events, **kein Ult-Cast/Ready-Feld**. | `ChampionKill` beweist keine R-Nutzung; Gold-/Manaverlust ebenfalls nicht. | API-Read **erlaubt**, Verwendung als erfundener Ult-Trigger **verboten nach D-04**. Keine zulässige Ult-Timerquelle im dokumentierten Vertrag. |
| **GEP `abilities` / `team_frames`** [G1,G2,O4] | Dokumentiert eigene Cast-/Readyevents bzw. vier Teamframe-CDs; keine hier gemessene Laufzeitqualität. | Fremder Provider, nicht belegte Erhebung, Featureausfälle; kein OP.GG-Abonnement dafür im Snapshot. | **Nicht als zulässige Companion-Quelle nachgewiesen; Übernahme verboten bis eigenständiger D-01-konformer Herkunftsnachweis.** D-65 ist kein GEP-/Memory-Freibrief. |
| **Blitz-native Spell-/HUDobjekte, Hooks zum Auslesen** [B5,N1–N5] | Direkte Objektwerte statt Schätzung, aber aktuelle Laufzeitqualität ungemessen. | Patchabhängige Offsets, Prozessintegration. | **verboten nach D-01**, auch für Allies. D-65 erlaubt nur begrenzte Darstellungssnapshots, keinen Datenabgriff. |

**Fazit der Alternativen:** Es gibt einen sinnvollen, zulässigen **Status-Overlaypfad** für eigene/verbündete sichtbare Informationen und eine statische eigene CD-Informationskarte. Ein gleichwertiger universeller exakter Blitz-Timer ist mit diesen Belegen **nicht implementierungsbereit**. Keine stille Umbenennung von theoretischer Dauer in Restzeit. [R1–R3,S1–S3,D-04.]

## 12. Beobachtung / [INFERENCE] / Unbekannt und Abdeckung

### Beobachtung

- Frische 3.0.9-Settings-/Serializerstellen, native Objekt-/HUD-Pointerzugriffe und aktuelle AOT-Identitäten [B1–B6,N1–N5,F1].
- Ältere tatsächlich erneut betrachtete Blitz-Settingsvorschau nennt **Teammates**, nicht Enemy-Ults [B7].
- OP.GG-Renderer extrahiert Textsekunden, tatsächliche LoL-GEP-Subscriptions sind Camp/Augment [O1–O5].
- Riot-Policy und DevRel-Datum, dokumentierte LCD-/GEP-Felder und statische Annie-R-CDs wurden aus den verlinkten Quellen gelesen [P1–P3,R1/R2,G1/G2,S1/S2].

### [INFERENCE]

- Blitz-UX entspricht einem Ally-Ultfeature; vollständiger Flutter-Teamfilter ist nicht beobachtet. Native Snapshotmodelle und Flutter-Namen passen zusammen, sind aber kein vollständiger dynamischer Calltrace [B7,N1–N5,F1].
- WGC kann sichtbaren Zustand erneut darstellen, aber Ringfortschritt allein kann keine universelle exakte Restzeit liefern [R3,D-04].
- AH-Formel modelliert theoretische Standarddauer, nicht aktuelle Rest-CD [S3,R1].

### Unbekannt / bewusst nicht überclaimt

1. Vollständiger Flutter-Pfad vom Hero-Snapshot zum angezeigten Timer, Filter und Rundung. Native Herkunft ausreichend zum D-01-Ausschluss; exakte vollständige UI-Kopie nicht bewiesen.
2. OP.GG AI-Textgenerator/Upstream für `enemy-lane-skills`; keine Evidenz für aktuellen funktionierenden Enemy-Ulttracker. Legacyreferenzen nicht mit Laufzeit gleichsetzen.
3. Internes GEP-Erhebungsverfahren; dokumentierte Werte belegen keine API-/OCR-Herkunft.
4. Aktuelles Spiel-HUD-Material für Ally-Kreis, Chat-Ping, eigene CD-Ziffern über Auflösung/HUD-Scale/Sondermodi. R3 ist sekundär, kein eigener Laufzeitnachweis.
5. Genaue Update-/OCR-Latenz und Fehlergrenzen, Focus/Alt-Tab, Reconnect, Hide-/Surrenderverhalten. Kein Ingame-Test durch diesen Auftrag erlaubt.

Methodikgrenze: `open_binary`/Ghidra war laut koordinierendem Native-Analyst nach Timeout nicht gebunden; deshalb native Untersuchung mit isoliertem radare2 gegen die Kopie, wie vom Orchestrator angewiesen. Keine Konfigurationsreparatur, kein neues Engine-Setup. REA-JS-Evidence bleibt statisch; keine Ausführung durch Graphanalyse.

Arbeitsverzeichnis für Analyse: vorhandener RE-Snapshot `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/` und unveränderter OP.GG-Snapshot `.../2026-10-10/OP.GG/`; **keine neue Extraktion, keine dortigen Schreibvorgänge**. Geschrieben wird ausschließlich diese Spec.

## 13. Offene Fragen an den Orchestrator

1. Soll der Produktumfang ausdrücklich **„Ult-Status (eigene/verbündete sichtbare HUD-Daten)“** heißen statt exakte Timerparität zu versprechen? Empfehlung ja; das ist eine Umfangsentscheidung, keine Behauptung einer fertigen Implementierung.
2. Falls numerische Ally-CDs gewünscht sind: autorisiertes vorhandenes Video/Bildmaterial für echte Zahlendarstellung bzw. manuelle Chatpings bereitstellen; ohne solche Quelle bleibt die numerische Variante gesperrt. Kein Auftrag an diesen Analysten, League zu starten/fokussieren.
3. Vor einer Umsetzung sichtbarer Statusanzeige D-04 gezielt präzisieren: direkte HUD-Beobachtung vs. verbotene Schätzung. D-65 muss dabei unverändert ein Rendererprivileg bleiben.
4. Enemy-Ulttracking nicht zur Wahl stellen: P1–P3 schließen automatischen und manuellen Ansatz aus. Diese Ablehnung braucht keine Technikentscheidung.

**Abnahmeantwort:** Woher Blitz die Daten nimmt: untersuchter nativer Spielobjekt-/HUD-Offsetpfad, für Companion verboten. Woher OP.GG sie nimmt: belegter Enemy-CD-Kartenrenderer aus geplantem Textpayload; tatsächlicher Cast-/Cooldown-Upstream nicht nachgewiesen, GEP dafür hier nicht abonniert. Exakte zulässige Ersatzquelle fehlt; sichtbare eigene/verbündete Status-/Ziffernbeobachtung ist der sauber abgegrenzte Alternativpfad. Gegnerische Timer bleiben ausdrücklich ausgeschlossen.
