# LoL Companion

Leichtgewichtige, Vanguard-sichere LoL-Desktop-App (Tauri 2). Strikt read-only:
nur lokale Riot-APIs (LCU + Live Client Data), öffentliche Statistik-Seiten und
— optional per persönlichem Key — die offizielle Riot-Web-API (read-only),
keine Schreibzugriffe auf den Client, kein Memory-Read, keine Injection.

**Riot-Web-API (optional):** In den Einstellungen (App-Tab) kann ein persönlicher
Riot-Dev-Key (developer.riotgames.com) hinterlegt werden. Damit sind verfügbar:
vollständiger Match-Historien-Backfill (über das LCU-Fenster hinaus) und echte
Gold-Verlaufskurven im Match-Detail. Ohne Key läuft alles wie bisher LCU-only.

**Kostenlos, Open Source, keine Werbung, keine Paywall.** Alle Features sind
und bleiben frei verfügbar — das ist ein Grundprinzip dieses Projekts, kein
Versprechen auf Zeit.

## Download

Die jeweils aktuelle Windows-`.exe` liegt immer unter
**[Releases → „latest"](../../releases/latest)** (von der CI bei jedem Push
automatisch aktualisiert). Versionierte Releases mit NSIS-Installer entstehen
zusätzlich bei `v*`-Tags.

**Updates:** Die App prüft beim Start die GitHub-Releases-API und zeigt bei
einer neueren Version einen dezenten Badge im Header; ein Klick öffnet die
Release-Seite. Bewusste Entscheidung gegen einen echten In-App-Updater
(`tauri-plugin-updater` + minisign-Signaturen + `latest.json` in der CI): die
Signatur- und Schlüssel-Infrastruktur rechtfertigt sich erst bei größerer
Nutzerzahl. Wird das relevant, ist es ein eigener, abgegrenzter Folgeauftrag.

## Arbeitsstand: lokaler Build 16 noch nicht abgenommen

Die folgenden Modus-, Quellen-, Item- und Profilkorrekturen beschreiben den
aktuellen Arbeitsbaum, **keinen veröffentlichten oder abschließend abgenommenen
Build 16**. Die aktuellen Rust-Gates (Check, Clippy, fmt und 357 ausgeführte Tests)
sind bestanden; 18 ignorierte Tests zählen nicht als geprüft. Der aktuelle
lokale Build 16 liegt unter `%OUT%`, bytegleich zum Release-Target und zum
Build-Archiv. Ein erfolgreicher Build belegt noch keinen nativen Ingame-Pfad.
Das Frontend-Pflichtgate bestand nach Korrektur des Touchpoint-Contracts
vollständig: `npm run verify` mit 336 Node-Tests, HMR, 127 Browserfällen und
Standalone-Build. Die bewusst aktualisierten visuellen Baselines bestanden
zweimal ohne weitere Änderung. Die kontinuierliche EOG-Regression bestand
fokussiert fünf von fünf Fällen. Build 16 ist aus diesem Produktcode erzeugt;
die native Ingame-Abnahme steht weiter aus.
Einzelne bestandene Läufe sind im [Changelog](CHANGELOG.md) getrennt aufgeführt
und ersetzen diese Abnahme nicht. Die beiden unabhängigen Opus-5.5-Reviews
auf R2 und R5 verlangten Änderungen. Beim R4-Nachreview erreichten beide
das Claude-Nutzungslimit vor dem Urteil; R5-Befunde sind in Build 16 korrigiert.
R6 wurde wie gewünscht mit Opus-5.5 Effort `medium` gestartet, aber beide
Agenten erreichten erneut das Claude-Sitzungslimit (Reset 14:40 Europe/Berlin)
vor einem Urteil. Ein `REVIEW PASS` für den endgültigen Arbeitsbaum liegt
noch nicht vor.
Ein WGC-Probelauf lieferte zwei Frames bei aktivem Vordergrundfenster und
DPI 96 (100 %), jedoch keine erkannte Drei-Karten-Auswahl; nur dieser Probelauf
speicherte keine Bilder und lud keine hoch. Eine separate manuelle Desktop-
Vollbildaufnahme wurde lokal temporär gespeichert, nicht hochgeladen oder als
öffentliche Fixture verwendet. Sie zeigt eine aktive League-Partie ohne
Drei-Karten-Auswahl zum Aufnahmezeitpunkt; die schwarze Einzel-Fensteraufnahme
ist dagegen nicht aussagekräftig. Es gab keine Eingabe oder Fokusänderung.
Eine vollständige native Ingame-/Mehr-DPI-Abnahme ist damit weiterhin nicht
belegt; ebenso wenig Overlay-Geometrie, Click-through, Fokus oder p95-Verhalten.

## Features

- **Scuttler kennenlernen:** Derselbe kleine Pixel-Begleiter bleibt auf freien
  Flächen des Hauptfensters. Gras zum Scuttler ziehen oder erst das Gras und dann
  den Scuttler anklicken; alternativ mit Tab fokussieren und Enter/Leertaste
  verwenden. Escape legt Gras zurück. Mit angenommenen Mahlzeiten wächst das
  Vertrauen: ab sechs ist ein **neuer**, bewusster Streichelklick möglich, mit
  kleinen Pixelherzen. Keine Pflegepflicht, kein Hunger und kein Vertrauensverlust.
  Einstellungen und Erinnerungen liegen lokal in AppStorage; keine zusätzlichen
  League-Abfragen. Bei einer Partie, Dialogen oder verborgenem Fenster pausiert
  die Interaktion. Reduzierte Bewegung erhält Füttern und Streicheln ohne Lauf-
  oder Partikelbewegung. Der Begleiter bleibt in Einstellungen › Darstellung
  abschaltbar; unbekannte Speicherstände werden nicht überschrieben.

- **Modusgebundene Empfehlungen:** Runen, Beschwörerzauber, Skill-Priorität,
  Level-Matrix und Itemabschnitte nur, soweit der gewählte Modus und die konkrete
  Quelle sie belegen. Champion und Modus sind harte Zulassungsbedingungen;
  fehlende Abschnitte bleiben ausdrücklich unbekannt oder nicht verfügbar.
  Rift nutzt Rollen und den angefragten SoloQ-Kontext; normale ARAM-Partien haben
  Runen, Mayhem und Arena nicht. Keine ARAM-Ersatzbuilds unter Mayhem und keine
  Rift-ProBuilds als vermeintliche Modusempfehlung. Frische und tatsächliche
  Region/Rangpopulation bleiben sichtbar statt pauschal „patch-aktuell“.
- **Draft-Board** (Live-Tab, nur im Champ Select): eine Fläche, eine
  Entscheidung pro Blick — vor dem Pick Gegner-Leiste + Pick-Advisor, nach dem
  Pick die Lane-Zeile „Ich vs Lane-Gegner/Bot-Duo" mit op.gg-Winrate (volle
  Lane-Liste, nicht nur Top/Bottom-8) und Heuristik-Verdikt (Early/Late), dazu
  Team-Comp (Warnungen, Prognose, Trait-Vergleich), Trinket & Wards,
  18-Level-Plan und Lobby-Scout (Rang · Winrate, Top-Mastery der Mitspieler).
- **ProBuilds**: letzte Profi-Matches auf dem Champion (probuildstats.com)
  mit KDA, Gegner, Final-Build; Klick öffnet Runen, Spells, chronologischen
  Item-Pfad und Skill-Order des Matches.
- **Synergien & Counter**: Duo-Winrates und schwierigste Gegner (op.gg).
- **Build-Manager**: mehrere benannte Builds pro Champion + Standard-Scope,
  kontextgeprüfte Suche, Umsortieren, Abwahl und Text-/Item-Set-JSON-Import.
  Direkter Kauf, Transformation und Arena-Angebot sind verschiedene Erwerbsarten.
  Historische oder derzeit unzulässige IDs bleiben gespeichert, werden aber nicht
  als aktuelle Kaufziele verrechnet. Wenn CommunityDragon vorübergehend nicht
  erreichbar ist, bleiben auf Data Dragon belegte Rift-/ARAM-Käufe wählbar;
  Arena-/Mayhem-Varianten verlangen weiterhin zusätzliche Modusevidenz.
  Die große Schnellauswahl verwendet echte
  Einzelitem-Kauf-/Pickmetriken des ausgewählten Champions und Modus; darunter
  steht der übrige legale Katalog. Preise, Buildreihenfolgen und Provider-Tiers
  werden nicht in angebliche Popularität umgerechnet. Alte gespeicherte
  Versionsangaben ohne Herkunft werden neutral angezeigt, nicht mit Data Dragon
  als vermeintlichem Statistikpatch verglichen; neue ProBuild-Übernahmen nutzen
  nur den gelieferten Matchpatch statt einer Assetversion.
- **In-Game-Overlay**: Gold bis zum nächsten Item (inkl. Komponenten-Rabatt
  und Backport-Planung), frei verschiebbar, Deckkraft einstellbar, Item als
  Name oder Icon. Manuelles Ziel per Klick wählbar.
- **Ladebildschirm** (abschaltbar): Rang, Winrate, Form und Champion-Mastery
  während des Ladens im Terminal-Design; verschwindet bei Spielstart. Optional
  zusätzlich im Live-Tab oder ausschließlich dort. „Nur im Live-Tab“ ist nur
  bei aktivierter Live-Ansicht auswählbar und wird mit ihr abgewählt.
- **Compare**: zwei beliebige Champions nebeneinander mit Icons und Charts.
  Läuft gerade eine Partie, wählt der Tab automatisch deinen Champion gegen den
  Lane-Gegner vor (Live Client Data); manuelle Auswahl übersteuert das bis zum
  nächsten Match.
- **Champion Trends**: belegte Patch-/Spiellängenreihen für Rift, ARAM-Reihen
  aus OP.GG und Arena-Tagesreihen aus Lolalytics, jeweils mit tatsächlichem
  Quellenkontext. Fehlende Werte bleiben Lücken. Für Mayhem ist derzeit keine
  passende Trendreihe belegt; eine fremde Moduskurve ersetzt sie nicht.
- **Continuous-Scroll Champions-Ansicht**: Durchgehende Seite mit direkten
  Sprung-Ankern (Build, Runen, Spells, ProBuilds, Matchups) und separatem Trends-Panel.
- **Regionsauswahl**: Regionsfilter wählbar (GLOBAL, EUW, NA, KR, EUNE, JP, BR,
  LAN, LAS, OCE, TR, RU, SG) in den Settings für alle OP.GG-Daten.
- **Offline-Stale-Cache**: Bei vorübergehenden Provider-Störungen zeigt die App
  automatisch zwischengespeicherte Daten mit `[Offline-Cache]`-Kennzeichnung.
- **Tier-Listen**: leben im Champions-Tab links persistent (modusabhängig:
  Rift/ARAM/Arena zeigen die Tier-Liste; Rollenfilter gibt es nur in Rift.
  Mayhem zeigt den Augment-Hub mit champion-spezifischen ARAM-Mayhem-Augments).
- **Automatische Datenquellen**: OP.GG, Blitz, Deeplol, Mobalytics und
  Lolalytics laufen ohne Key, aber nicht jeder Adapter unterstützt jeden Modus.
  Nur kompatible Antworten und Teilabschnitte kommen als Quelle oder Rückfall
  infrage. Die kompakte Kontextzeile zeigt Modus, Statistikpatch und tatsächliche
  Population; Herkunft, Abweichungen und Diagnosen stehen in standardmäßig
  geschlossenen Details. Keine Provider-Auswahl in den Einstellungen.
- **Profil und Mitspieler**: Identität/Aktionen vor historischen Rängen und Tabs;
  Matchdetails behalten tatsächliche Teilnehmer, historische Items und bei Arena
  belegte Subteams/Platzierungen statt eines erfundenen 5v5-Rasters. Unbekannte
  Ergebnisse oder Messwerte sind weder Niederlagen noch Nullwerte. Wiederkehrende
  Mitspieler brauchen mindestens zwei verschiedene gemeinsame Matches im selben
  Fenster von höchstens 100 eigenen Matches; PUUID, Team und Arena-Subteam zählen.
  „Meistgespielte Champions“ bezieht bis zu 100 aktuelle Client-Partien ein;
  der Champion-Pool bündelt je Champion alle geeigneten lokalen Queues und
  lässt Arena und ARAM: Mayhem aus. Beide Karten zeigen bei kürzerer Historie
  die tatsächliche Zahl der verfügbaren Partien.
  Eine echte PUUID bleibt auch ohne Namen dieselbe Identität; alte Ersatzschlüssel
  brauchen Name und Tag. Die rohe KDA-Kurve hat eine dynamische, nichtnegative
  Achse; fehlende KDA-/Schadenswerte sind getrennte Lücken. Pro-Minute-Werte
  verwenden nur vollständige Messwerte mit plausibler Dauer, nicht fehlende
  Werte als Null im Nenner. CDN-Ausfälle blockieren lokale Profile/Matchdetails
  nicht; später eintreffende Metadaten setzen weder den aktiven Profil-Tab noch
  Eingaben oder Fokus zurück. Rohfehler stehen unverändert in geschlossenen
  Diagnosedetails statt als fremdsprachige Hauptmeldung.
- **Frühere Ränge**: dezent oben im Profil, genau ein höchster belegter Rang
  pro abgeschlossenem Jahr aus Solo/Duo, Flex und Splits. Fehlende historische
  Flex-Daten werden nicht erfunden; aktuelle Ränge bleiben separat.
- **Lokaler Multi-Account-Viewer**: merkt sich lokal geöffnete Accounts, zeigt
  zwischengespeicherte Profile offline mit Stale-Kennzeichnung und lässt sie
  wieder vergessen. Wechselt **nie** den Riot-/League-Account.
- **Item-Hotkeys im Spiel**: durch die offenen Build-Ziele blättern, Tasten frei
  belegbar, read-only und Companion-only.
- **Pick-Advisor** (Champ Select, vor dem eigenen Pick): reiht den eigenen
  Rift-Champion-Pool nach eigener Winrate (lokale Historie), Matchup-Heuristik und
  op.gg-Matchup-Konsens gegen die bekannten Gegner-Picks. Nur belegte Rift-Queues
  zählen; mehrere Rift-Queues desselben Champions werden zusammengeführt.
  Fehlende Spielergebnisse bleiben unbekannt statt als Niederlagen zu zählen.
  Klick lädt den Champion direkt in die Empfehlung.
- **Gold-Verlaufskurve** im Match-Detail (mit Riot-API-Key): eigene
  Gold-Entwicklung als SVG-Kurve mit Kill-Markern.
- **Einstellungs-Backup**: alle Settings (Builds, Overlay-Layout,
  Keys) als JSON exportieren und auf einem anderen Rechner wieder einspielen
  (Merge oder vollständiges Ersetzen). Der Import lädt kein Fenster automatisch
  neu; die gespeicherten Werte werden beim nächsten App-Start übernommen.
- **Erststart-Onboarding**: einmaliges Overlay für Sprache und Region —
  überspringbar, erscheint danach nie wieder.
- **Fenster frei skalierbar & maximierbar**: Feste Mindestgröße 1080×720 (3:2),
  voll responsiv und frei vergrößerbar (optimiert für Zweitbildschirme wie
  1080×1920 oben oder OP.GG-Desktop-Referenz 1568×1029). **Layout skaliert mit
  Fenstergröße** (Standard an, Settings › Darstellung): größere Fenster
  vergrößern das gesamte Layout proportional (bis 2×) statt Leerfläche zu
  verteilen; Overlay und Loadscreen bleiben unskaliert.
- **Design „Terminal"** (fest): Schwarz, Hairlines, Punkt-Grid, ein roter
  Akzent; Bedeutung nur über Weiß (gut/neutral) vs. Rot (Achtung/Aktion). Keine
  Paletten- oder Variantenauswahl.
- **Ambient-Begleiter** (Standard an, abschaltbar): ein kleiner Pixel-Krabbler
  streift über die freien Flächen des Hauptfensters, nie über Text, Icons oder
  Bedienelemente. Rein dekorativ — kennt keine Spieldaten, sendet nichts,
  speichert nur seine eigenen Einstellungen (Häufigkeit, Gedankenblasen,
  Bausteine, Bewegung reduzieren).
- **Tray-App**: Tray-Icon holt das Hauptfenster per Linksklick wieder nach
  vorn. Schließen (X) beendet die App vollständig — Watcher und Overlays
  werden mitbeendet.

## Struktur

```
src-tauri/                  Rust-Backend (Tauri 2) — Modulkarte in CLAUDE.md
ui/                         Statisches Frontend (kein Node/Bundler nötig): index.html/main.js
                            (Hauptfenster), overlay.*, loadscreen.*, shared.js, tokens.css,
                            terminal.css (Terminal × Tight), pet.js (Begleiter) …
tools/preview/              Browser-Mock (Fixtures, mock-bootstrap, dev-preview.html)
tests/preview/              Playwright Live Suite; ui/tests/ = node:test-Suiten
scripts/                    Dev-/Test-/Launcher-Helfer (dev-preview, test-preview, launch-latest)
docs/                       HISTORY, DECISIONS, RESEARCH-SUMMARY, DEVELOPMENT, LIVE_SUITE, reference/
```

Entwickler-Leitfaden (Befehle, Architektur, Konventionen, Verifikationsregeln): `CLAUDE.md`.

## Backend-Events → Frontend

| Event | Payload | Quelle |
|---|---|---|
| `status` | `{ source, state }` | LCU/Data-Dragon-Verbindungszustand |
| `summoner` | `{ gameName, tagLine, level, profileIconId }` | LCU current-summoner, bei Connect/Reconnect |
| `gameflow` | `{ phase }` | LCU WS (`Lobby`, `ChampSelect`, `GameStart`, ...) |
| `champ-select` | `{ active, seq, championId, name, allies, enemies, myTeam, theirTeam, enemyPositions, position, role, mode, gameMode, queueId, mapId, gameId, gamePatch, contextGeneration, … }` | LCU WS + autoritativer Gameflow-Kontext; dedupliziert und replaybar |
| `locale` | `{ locale }` | LCU region-locale (Item-DB-Sprache) |
| `live` | `{ inGame, gameTime, mode, gameMode, queueId, mapId, gameId, gamePatch, contextGeneration, sessionKey, championId, role, position, gold, champion, items, inventory, team, players, events, abilities }` (bei Spielende nur `{ inGame: false }`) | Port 2999, 1s-Poll; sessiongebundener LCU-/Loading-Fallback |
| `loading-screen` | `{ players: [{team, championId, name, tier, ...}] }` | LCU bei GameStart |
| `move-mode` | `{ on }` | Drag-Modus fürs Gold-Overlay |
| `overlay-hint` | Overlay-Sichtbarkeits-/Ziel-Hinweis | Overlay-Steuerung im Backend |
| `global-key` | Tastenflanken der registrierten Item-Hotkeys (rein lesend) | `hold_keys.rs` |
| `mayhem-tiers` | `{ aram, arena, updated, aramUpdated, arenaUpdated, metadata, status }`; je Modus Quelle, HTML-Datenversion, Abfragezeit/TTL und bekannte bzw. unbekannte Tiers | `mayhem.rs`, beim Update; allgemeine Modusliste, keine Champion- oder situative Bewertung |
| `augment-selection` | `SelectionState`-Snapshot: Phase, Generation/Revision, Kartenrahmen in Client-Pixeln, Identität und nullable Bewertung je Karte; Bewertung mit Quelle, Scope, Basis-Anwendbarkeit, Variante, Patch/Region, HTML-Datenversion, Abfragezeit/TTL | `augment_overlay.rs`, 4 Hz solange die Auswahl sichtbar ist; fehlende oder abgelaufene Evidenz erzeugt keine erfundene Tierstufe |
| `augment-picks` | `{ mode, gameId, players: [{ name, champion, championId, local, ids, names }] }` | LCU-EOG nach Partieende; Mayhem `PLAYER_AUGMENT_*`, Arena `augmentPlatformIds`. Keine angebotenen Karten. |
| `app-storage-changed` | Änderungs-Fanout nach SQLite-Writes (alle Fenster resyncen) | `storage.rs` |

Moduskontext: `mode` ist `RIFT`, `ARAM`, `MAYHEM`, `ARENA` oder `UNKNOWN`; `gameMode` bleibt der technische API-Wert. Unbekannte Queue-IDs werden nicht als Rift interpretiert. Ohne Queue erlaubt nur das belegte Paar `CLASSIC` + Map 11 Rift; Map 11 allein reicht nicht. `position`/`role` und die normalisierten Spielerpositionen sind nur in Rift gesetzt (TOP/JUNGLE/MID/ADC/SUPPORT), sonst `null`. Fehlende IDs und Patchwerte bleiben `null`.

Live-Felder haben Vorrang vor gespeichertem Kontext. Fehlt der Live-API eine
Spiel-ID, darf ausschließlich eine tatsächlich gelieferte positive LCU-`gameId`
ergänzt werden: verbundener Client und aktuelle Kontextgeneration,
`GameStart`/`InProgress`/`Reconnect`, belegter Übergang aus dem eigenen finalen
Draft **oder** eindeutiger eigener PUUID-Rostertreffer, dazu passender Live-Champion,
Modus und Karte ohne expliziten Feldkonflikt. Die vorhandene LiveSession und
beobachtete Partiegrenzen verhindern, dass alte Live-Daten eine neue LCU-ID
übernehmen. Ohne diesen Beleg, etwa bei einem Kaltanschluss ohne Metadaten,
bleibt die ID `null`. Gleicher Champion/Modus allein reicht nicht.
`contextGeneration` entwertet verspätete LCU-Antworten, `sessionKey` ist eine
**lokale** Sitzungskennung und keine Riot-Spiel-ID. Eine späte Gameflow-Antwort
aktualisiert denselben Champ-Select-Replay-Snapshot einschließlich Rollen.
`modeVariant` stammt nur aus einem expliziten Quellenfeld; Queue1740/3270
beweisen keine Variante. Diese Bindung ist durch fokussierte Parser-/State-Tests
belegt, nicht durch einen positiven Test der gebauten EXE während einer
Augment-Auswahl.

Augment-Quellen veröffentlichen gegebenenfalls nur Teillisten: Nicht gelistete
oder mehrdeutige Augmente erhalten keine erfundene S-/D-Stufe. `dataVersion`
ist ein HTML-Fingerprint, keine Spielpatch-Angabe; `sourcePatch` und Region
bleiben ohne Beleg `null`. Ratings unterscheiden `scope: champion|mode` und
`applicability: base-only`; eine Upgrade-/Ersetzungsbewertung folgt daraus
nicht. Explizit angefragte, von der Quelle nicht belegte Varianten bleiben
nicht verfügbar. Eine unbekannte Auswahlvariante verwirft keine beobachteten
Karten; `null` gegen `null` allein ist kein Ratingbeleg. Nur auf dokumentierten
Queues 1700/1710 (Arena) und 2400 (Mayhem) darf eine aktuelle, explizit
`scope:mode`, `sourceVariant:null` und Schema v2 deklarierende Quellliste
als **Modus-Basistier** angezeigt werden. Queue 1740/3270 und alte als
`standard` beschriftete Cachepopulationen werden nicht so umetikettiert.
Weder optionale Spieler-Variante noch Champion- oder situative Performance
werden daraus abgeleitet.

## Modus-, Item- und Versionsvertrag

| Kontext | Rollen | Runen | Datenbegrenzung |
|---|---|---|---|
| Rift | TOP/JUNGLE/MID/ADC/SUPPORT | anwendbar | technische Angabe `CLASSIC` ist nicht League Classic |
| ARAM | keine Rift-Lanes | anwendbar | keine Gleichsetzung mit Mayhem |
| ARAM: Mayhem | keine Rift-Lanes | nicht anwendbar | `KIWI`, belegte Queues 2400/3270; keine ARAM-Ersatzdaten |
| Arena | keine Rift-Lanes | nicht anwendbar | `CHERRY`, belegte Queues 1700/1710/1740; Items ohne Ergebnis-/Winrate-Metriken |
| unbekannt | unbekannt | keine Annahme | kein Rift-Default und keine kontextlosen Kaufempfehlungen |

Browse-Auswahl, Build-Scope und aktive Partie sind getrennte Kontexte. Eine
verspätete Antwort für einen anderen Champion, Modus oder eine andere Sitzung
darf die aktuelle Auswahl nicht überschreiben. Eine UI-Ausblendung ist nicht
dasselbe wie „im Spiel nicht anwendbar“; historische fehlende Runen bleiben ein
fehlender Datensatz. Vorhandene nutzerausgelöste Importaktionen bleiben erhalten.

**Mayhem ist derzeit eine belegte Teilantwort, kein vollständiger Build.** Beim
öffentlichen Abruf vom 2026-09-23 lieferte Blitz für Diana über
[`aram_mayhem_champion`](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=131)
132 unabhängige Item-Tiers mit Quellpatch 16.18. Das belegt weder Kaufquoten noch
Core-Reihenfolge, Varianten, Spells, Skills oder Trends. Die aktuelle OP.GG-
Mayhem-Seite nennt zwar 16.19, ihre Hydrierungsdaten deklarieren aber ARAM; sie
wird nicht umetikettiert. Der ältere `aram_mayhem_classic`-API-Datensatz war
leer und blieb auf 16.15. Fehlende Abschnitte heißen ausdrücklich
`unavailable`, nicht erfundene „AD/AP/Tank“-Varianten.

**Mayhem-Panel-Verhalten (Build 22):** Strukturell quellenlose Sektionen
(Build-Varianten, Starter, Spells, Skills) werden in ARENA/MAYHEM ausgeblendet
statt „No Data Yet“-Karten zu zeigen; ihre Herkunft bleibt im aufklappbaren
„Data status“. Die Published Item Tiers erscheinen als geordnetes Tier-Ranking
(Gruppen S→D mit Anzahl) in einem Scroll-Bereich und bleiben ausdrücklich
Provider-Rating. Der Augment-Hub zeigt genau 10 Karten im Viewport-Port und
blättert per Scroll weiter; der Detail-Drawer bietet die
Provider-Klartext-Beschreibung, bis zu fünf Top-Champion-Namen und den
weiterhin ehrlichen Hinweis, wenn Win-/Pick-Raten fehlen — schließbar über
Close-Knopf, Escape oder erneutes Klicken desselben Augments.

**Statische Items sind keine Statistik.** `LolData.itemAvailability(id, context,
purpose)` prüft Kartenflags, Championbeschränkungen, Variante, Assetversion und
Erwerbsart; unbekannte Metadaten lassen die Zulassung geschlossen. `shop` und
`target` akzeptieren nur belegte direkte Käufe; `recommendation` kann zusätzlich
belegte Transformationen und gekennzeichnete Arena-Angebote enthalten. Ein
`specialRecipe` ist kein gewöhnlicher Komponentenrabatt. Gleiche Namen verbinden
keine IDs über Modusgrenzen. Beispielsweise ist 773074 trotz DD-Map12 ein
`project_jade`-Item, während 3074 und Arena-ID 223074 eigene Einträge sind.
Quellen sind [Data Dragon 16.18.1](https://ddragon.leagueoflegends.com/cdn/16.18.1/data/en_US/item.json)
und passend versionierte [CDragon-Pluginmetadaten](https://raw.communitydragon.org/16.18/plugins/rcp-be-lol-game-data/global/default/v1/items.json)
sowie [ItemData](https://raw.communitydragon.org/16.18/game/items.cdtb.bin.json).
Fehlt optionale CDragon-Evidenz, bleiben direkte, durch Data Dragon belegte
Käufe auf Rift/ARAM nutzbar; unbewiesene Arena-/Mayhem-Varianten oder
Erwerbsarten werden weiterhin nicht als kaufbar freigegeben.

**Vier Versionen bleiben getrennt:** App-/Buildversion, beobachteter Spielpatch,
Statistik-Quellpatch und Assetversion. Unbekannte Werte bleiben unbekannt;
16.x und 26.x werden nicht künstlich ineinander umgerechnet. Die Header-Pill
zeigt „Patch 16.19“ statt der dreiteiligen Data-Dragon-Assetversion; sie
bezeichnet den geladenen Itempatch, nicht die Frische aller Statistikquellen.
Das veränderliche DD-Versionmanifest wird mit `no-cache`, sechs Stunden TTL
und In-flight-Dedup revalidiert; immutable Patch-/Locale-Assets nutzen
`force-cache`. Item- und Champion/Runen/Spell-Snapshots wechseln jeweils
atomar mit Locale-/Versionsguard; fehlt beim Kaltstart ein erforderlicher
neuer Feed, wird höchstens sein direkter Vorgänger versucht. `itemVersion` und
`metaVersion` bleiben an die jeweils tatsächlich installierten Daten gebunden.
Offline-Rückfälle sind ausdrücklich `stale`; `Retry-After` und begrenzte
Wiederholungen ersetzen den alten endlosen Item-Retry alle 15 Sekunden.

## Tauri-Commands

| Command | Zweck |
|---|---|
| `set_overlay_move_mode` / `preview_overlay` | Gold-Overlay positionieren/testen (Click-through + `move-mode`) |
| `set_monitored_keys` | Companion-Item-Hotkeys registrieren (read-only Tastenstatus) |
| `set_loadscreen_enabled` / `get_loadscreen_enabled` | Natives Ladebildschirm-Overlay an/aus (persistent) |
| `set_loadscreen_live_enabled` / `get_loadscreen_live_enabled` | Ladebildschirm auch im Live-Tab; Ausschalten löscht die abhängige Nur-Live-Option |
| `set_loadscreen_live_only_enabled` / `get_loadscreen_live_only_enabled` | Nur im Live-Tab anzeigen; erfordert Live-Ansicht, erhält die Einstellung des nativen Overlays |
| `check_game_config` | Prüfen, ob die LoL game.cfg gefunden wird |
| `get_game_window_mode` | WindowMode lesen (0=Windowed, 1=Borderless, 2=Fullscreen) |
| `set_borderless_windowed` / `restore_game_config` | LoL auf Borderless stellen / game.cfg aus Backup wiederherstellen |
| `replay_runtime_snapshot` | LCU-Zustände nach verzögertem SQLite-Boot erneut emittieren |
| `get_profile()` | Beschwörer-Profil (Identität, Rang, Mastery, Matches); Null = Client getrennt |
| `get_match_detail` / `get_match_timeline` | Match-Details bzw. -Timeline (LCU) |
| `search_summoner` / `get_profile_for` | Beschwörer suchen / Profil eines anderen Accounts (Multi-Account-Viewer) |
| `import_runes` / `import_spells` | Runenseite bzw. Beschwörerzauber per LCU übernehmen |
| `get_season_ranks` / `get_collection` / `get_collection_asset` | Season-Ränge, Champion-Kollektion und -Assets (LCU) |
| `sync_match_history` / `get_match_history` / `get_match_details` | lokale Match-Historie synchronisieren/lesen (SQLite) |
| `get_profile_stats` / `record_rank_snapshot` / `get_rank_history` | Profil-Statistiken, Rang-Snapshots und -Verlauf |
| `fetch_recommendations(slug, championId, position, tier?, region?, modeVariant?)` | normalisierte Empfehlungen; Quelle automatisch. `modeVariant` ist ein optionaler String oder `null`: unbekannt bleibt `null`, explizite Varianten benötigen passenden Quellbeleg und getrennte Cacheidentität (tier: emerald/diamond/master/platinum/all, Default emerald) |
| `fetch_synergies(slug, position, tier?)` | Duo-Synergien + Counter (op.gg) |
| `fetch_champion_trends` | Modusgeprüfte Champion-Trends: Rift/ARAM OP.GG, Arena Lolalytics-Tagesreihe; Mayhem ausdrücklich nicht verfügbar |
| `fetch_tier_list` | Tier-Liste je Modus (Rift/ARAM/Arena), Quelle automatisch (op.gg, Mobalytics, Lolalytics) mit Herkunftsangabe |
| `get_season_ranks(puuid?)` | Saison-Endstände: LCU (aktuell/Vorjahr) + öffentliches Archiv aller früheren Saisons + lokale Snapshots |
| `fetch_probuilds(slug, championId)` | letzte Profi-Matches (probuildstats) |
| `fetch_mayhem_augments` / `get_mayhem_tiers` | Mayhem-Hub-Abruf bzw. allgemeine Modus-Tiers (auch Rückfall der Karten-Badges); Einträge tragen Name, Tier, Icon, Provider-Klartext-Beschreibung, bis zu fünf Top-Champion-Namen und Karten-ID aus derselben Blitz-Seite — keine Win-/Pick-Raten |
| `get_augment_selection_snapshot` / `set_augment_overlay_enabled(enabled)` | Aktueller Auswahl-Snapshot fürs Overlay / Spiegel des Schalters „Augmente“; ohne ihn keine Fensteraufnahme |
| `fetch_champion_augment_tiers(championId, mode, modeVariant)` | Getrennt gecachter Champion-Basis-Tierabruf für `mayhem`/`arena`; numerische Champion-ID wird im Backend aufgelöst. Die Spieler-Variante muss explizit belegt sein: `null` wird abgewiesen, nicht zu `standard` umbenannt. Liefert veröffentlichte Teilmenge, Quellenfingerabdruck und unbekannten Quellpatch ausdrücklich als `null`; keine Win-/Pick-Raten. |
| `get_draft_intel` | Draft-Analyse aus dem Champ Select |
| `get_pick_suggestions` | Pick-Advisor: eigener eindeutiger Rift-Pool gerankt gegen die Gegner-Picks; `ownWins` nullable, `ownWinRate` bei unvollständigen Ergebnissen nicht gesetzt; `poolSize` zählt kompatible Champions |
| `riot_backfill` / `get_match_v5_timeline` | optionale Riot-Web-API: Historien-Backfill und Match-v5-Timeline (Gold-Verlaufskurve; ein vorhandener importierter Alt-Key bleibt nutzbar) |
| `check_update` / `open_release` | Update-Badge gegen GitHub-Releases / Release-Seite öffnen |
| `storage_initialize` / `storage_set` / `storage_remove` | SQLite-Zustand laden, migrieren und fensterübergreifend speichern |
| `export_settings` / `import_settings` | Settings-Backup als JSON exportieren/einspielen (Merge oder Ersetzen) |
| `fetch_champion_meta` | Champion-Metadaten (ID→Name u. a.) |

Vollständige Registrierung (Source of Truth): `invoke_handler!` in
`src-tauri/src/main.rs` — neue Commands dort registrieren UND hier pflegen.

## Entwickeln & Bauen

```powershell
npm test                # JS-Syntax + Frontend-Unit-Tests (Repository-Wurzel)
cd src-tauri
cargo run               # Dev-Build + Start (Frontend aus ../ui)
cargo test              # Provider-Integrationstests (Netzwerk nötig)
cargo build --release   # NICHT shippable: cfg(dev) bleibt an → WebView lädt devUrl (Vite :5173) → ERR_CONNECTION_REFUSED
npm run live:build      # Shippable Exe: npx tauri build --no-bundle + scripts/launch-latest.ps1 -Sync → %OUT%\lol-companion.exe
```

## Augment-Tiers über den Auswahlkarten (Arena und Mayhem)

Wie bei Blitz steht während der Augment-Auswahl über jeder der drei Karten ihr
Tier. Blitz liest die Karten aus dem Spielprozess (DirectX-Hook, UI-Knoten
`Cherry/AugmentSelection` bzw. `Kiwi/KiwiAugmentSelection`). Companion bleibt
read-only:

1. **Sitzung:** Der Live-Client meldet `CHERRY` (Arena, Queue 1700/1710/1740)
   oder `KIWI` (ARAM: Mayhem, Queue 2400/3270). Die Queue kommt aus der
   LCU-Gameflow-Sitzung, der Champion aus `rawChampionName`.
2. **Beobachtung:** Windows Graphics Capture genau des League-Spielfensters
   (Klasse, Titel, Prozesspfad geprüft), 4 Hz, nur der Kartenbereich, nur solange
   das Spiel vorn ist und Einstellungen › Overlay › „Augmente“ an ist. Der gelbe
   Aufnahmerahmen entfällt nur, wenn Windows über die dokumentierte
   Borderless-Freigabe zustimmt. Kein Desktop-Fallback, kein Prozessspeicher,
   keine Eingaben, keine gespeicherten oder hochgeladenen Bilder.
3. **Zuordnung:** drei ausgerichtete Kartenrahmen (`augment_vision::card_frames`),
   lokale Windows-OCR des Namensbands, exakter Abgleich mit dem öffentlichen
   Katalog (CommunityDragon `cherry-augments.json`, Client-Sprache). Arena-IDs
   liegen unter 1000, Mayhem-IDs darüber; so lösen sich die 120 doppelten Namen
   (z. B. Goliath 41/1041). OCR läuft nur, wenn sich das Namensband geändert und
   beruhigt hat (Reroll, Hover).
4. **Tier:** belegte Champion-Basisbewertung des Modus, sonst die ausdrücklich
   allgemeine Modusliste. Teillisten bleiben Teillisten; unbekannte oder
   mehrdeutige Identität erhält keine S-/D-Vorgabe. Leistungstier und
   Silber/Gold/Prismatisch sind verschiedene Angaben. Keine Augment-Winrates;
   Basiswerte sind keine situationsabhängige Upgrade-/Ersetzungsbewertung.
5. **Anzeige:** `augment-selection`-Snapshot durch `SelectionState` (Generation,
   Revision, 1,2 s Evidenzfrist). Das durchklickbare Overlay setzt je Karte ein
   Badge direkt über die Oberkante. Unerkannte Karten und Prismatic-Item-Runden
   bekommen „–“ bzw. keinen Namen, nie ein geratenes Tier.

Das alte, separate Overlay-Augmentlistenpanel ist entfernt. Der Schalter
`mayhemTier_v1` bleibt der Opt-in für den vorhandenen Kartendetektor; gemeinsame
Kataloge, Moduslisten und Champion-Tierquellen bleiben erhalten. Es gibt keinen
zweiten Detektor. Badges dürfen nur auf frischer, sitzungsgebundener
Kartenevidenz stehen; Quelleninformationen gehören außerhalb der Click-through-
Badges in Details. Das Einklappen der Auswahl beweist noch keinen Pick.

Nach Spielende liefert `augment-picks` tatsächlich gewählte IDs aus dem
EOG-Block (Mayhem `PLAYER_AUGMENT_1..6`, Arena `augmentPlatformIds`). Diese
historischen Picks sind keine Evidenz dafür, welche Karten angeboten waren.

Historischer Offline-Nachweis für Build 13 an echten 2560×1440-Aufnahmen vom 2026-09-23
(`tools/augment-probe/fixtures-2026-09-23.json`): drei Arena-Angebote inklusive
zweier Rerolls, ein Mayhem-Angebot, eine Prismatic-Runde ohne Namen. Die frühere
Mayhem-Sammlung (`fixtures.json`) läuft mit demselben Code. Offline-Auswertung
ca. 250–380 ms pro Bild inklusive Szenen-OCR des Diagnosewerkzeugs; die Runtime
liest nur die drei Namensbänder und nur bei Änderung. Eine Ingame-p95-Messung
steht aus. Keine pauschale Riot-/Vanguard-Freigabe wird behauptet.

Diagnose mit genau diesem Code (Visual-Studio-Developer-PowerShell, MSVC):

```powershell
# Gespeicherte Aufnahmen gegen eine Fixture-Liste prüfen:
.\tools\augment-probe\run.ps1 -Catalog C:\Pfad\cherry-augments.json -FixtureRoot C:\Pfad\Aufnahmen -Fixtures .\tools\augment-probe\fixtures-2026-09-23.json
# Ein einzelnes Bild:
.\tools\augment-probe\run.ps1 -Catalog C:\Pfad\cherry-augments.json -Mode arena -Image C:\Pfad\auswahl.png
```

`-ObserveLeague -Mode arena|mayhem` nimmt einmalig am laufenden Spiel auf und
lässt den gelben Windows-Rahmen bewusst sichtbar. Objektiv-/Inhibitor-Timer
liegen weiterhin nicht auf der Minimap: `game.cfg` liefert Skalierung und Seite,
aber kein nachgewiesenes Minimap-Inhaltsrechteck.

## Manueller Test (mit LoL, Trainingsmodus reicht)

1. App starten, LoL-Client starten → Badge "Client" grün
2. Empfehlungen-Tab: Champion suchen → Runen/Skills/Items/ProBuilds laden
3. Build übernehmen oder per Item-Suche bauen
4. Trainingsmodus starten → Loadingscreen-Stats erscheinen beim Laden,
   danach Gold-Overlay ("Itemname — noch X G")
5. Gold farmen → "kaufbar!", nach Kauf springt die Anzeige weiter
6. Spiel verlassen → Overlays verschwinden

## Roadmap

- [x] Phase 0–2: Spike, Event-Pipeline, Gold-Overlay, Builds pro Champion
- [x] Build-Empfehlungen (4 Provider) + ProBuilds + Synergien
- [x] Loadingscreen-Overlay mit Beschwörer-Stats
- [x] SQLite statt localStorage (inkl. einmaliger Altwert-Migration)
- [ ] Phase 4: Auto-Update, Code-Signing, NSIS-Installer

## Mitmachen

Issues und Pull Requests willkommen. Eine Grundregel ist nicht verhandelbar:
**alles bleibt read-only.** PRs, die in den League Client schreiben, Speicher
lesen, Eingaben automatisieren oder Infos anzeigen, die das Spiel selbst nicht
zeigt, werden abgelehnt — Vanguard-Sicherheit der Nutzer geht vor Features.

## Lizenz

MIT — siehe [LICENSE](LICENSE).

## Rechtlicher Hinweis

LoL Companion isn't endorsed by Riot Games and doesn't reflect the views or
opinions of Riot Games or anyone officially involved in producing or managing
Riot Games properties. Riot Games, and all associated properties are
trademarks or registered trademarks of Riot Games, Inc.
