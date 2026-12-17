# LoL Companion

Leichtgewichtige LoL-Desktop-App (Rust: Dioxus + egui). Die Datenerfassung verwendet lesende
Zugriffe auf lokale Riot-APIs (LCU + Live Client Data), öffentliche Statistikquellen
und optional die offizielle Riot-Web-API mit persönlichem Key.
Der damals separat gestartete native DirectX-Renderer sollte die Grafikausgabe über
einen ausdrücklich freigegebenen Hook verändern. Sein Fullscreen-Nachweis stammt aus dem
eigenen Testprogramm. Der normale League-Versuch wurde bei der Modulaufzählung
mit WinError 5 verweigert; **Fullscreen in League ist damit derzeit nicht
nutzbar.** Eine pauschale Riot-/Vanguard-Freigabe wird daraus nicht abgeleitet.

**Overlay-Auftrag (2026-10-16/17, abgeschlossen):** externe Fensteroverlays mit
Borderless-Hinweis und ausschließlich expliziten Konfigurationsaktionen, kein
Ausbau des nativen Renderers (D-70). Die obigen DirectX-/WinError-5-Befunde sind
historisch (D-64/D-65), keine neue Fullscreen-Abnahme. Ult-Timer bleiben
[ausschließlich Planung](docs/research/overlays/2026-10-16/ult-memory-read-plan.md)
gemäß L-15; D-69 ist proposed, keine Memory-Read-Freigabe und keine Produktkarte.

**Riot-Web-API (optional):** Mit hinterlegtem persönlichen Riot-Dev-Key
(developer.riotgames.com) sind vollständiger Match-Historien-Backfill (über das
LCU-Fenster hinaus) und echte Gold-Verlaufskurven im Match-Detail verfügbar. In der
Dioxus-Oberfläche (Einstellungen) gibt es keine Eingabefläche für den Key. Ohne Key läuft alles wie bisher LCU-only.

**Kostenlos, Open Source, keine Werbung, keine Paywall.** Alle Features sind
und bleiben frei verfügbar — das ist ein Grundprinzip dieses Projekts, kein
Versprechen auf Zeit.

## Download

Die jeweils aktuelle Windows-`.exe` liegt unter
**[Releases → „latest"](../../releases/latest)**, wenn ein Release veröffentlicht
wurde. Die CI (`.github/workflows/verify.yml`) baut und testet nur — sie
veröffentlicht nichts; Exes und NSIS-Installer entstehen lokal über
`npm run live:build` bzw. `dx bundle` und werden von Hand an ein Release gehängt.

**Updates:** Die App prüft beim Start die GitHub-Releases-API und zeigt bei
einer neueren Version einen dezenten Badge im Header; ein Klick öffnet die
Release-Seite. Bewusste Entscheidung gegen einen echten In-App-Updater
(`tauri-plugin-updater` + minisign-Signaturen + `latest.json` in der CI): die
Signatur- und Schlüssel-Infrastruktur rechtfertigt sich erst bei größerer
Nutzerzahl. Wird das relevant, ist es ein eigener, abgegrenzter Folgeauftrag.

## Native Overlay

Das Overlay und der Ladebildschirm werden **nativ** gezeichnet: derselbe
`lol-companion.exe`-Prozessstamm (egui) läuft als eigener Prozess neben dem
Hauptfenster — die App startet sich selbst mit dem `overlay`-Subkommando — und malt Next Buy,
Skill-Reihenfolge, Item-Wert, Kontrollaugen, Zeitachse, Minimap-Ebenen (Marker,
Inhibitoren, Heilrelikte, Kalibrierwerkzeug), Jungle-Route, Gegner-Jungler mit Heatmap
und Sprachansagen, Augment-Badges und den Ladebildschirm. Die Vorschau pinnt den
Fensterursprung auf (0, 0) und öffnet in der aufgezeichneten Client-Größe; auf einem
kleineren Bildschirm maximiert oder vollflächig anzeigen.

**Standard.** Die App startet den Overlay-Prozess von selbst; ohne Schalter ist er
**an**. Die frühere Webview-Fassung gibt es nicht mehr, es kann also nie ein zweites
Overlay daneben liegen.

**Abschalten.** Einen Schalter in der Oberfläche gibt es nicht mehr, und der frühere
Storage-Key `overlayRenderer_v1` wird ignoriert (er bleibt nur lesbar, damit alte
Stores und Backups laden). Allein die Umgebungsvariable `COMPANION_OVERLAY=off`
unterdrückt den Overlay-Prozess (für Tests und Support); der Start protokolliert das.
Die native DirectX-Pipe ist davon getrennt standardmäßig aus: Ihr Server
(`LoLCompanion.NativeOverlay`) startet nur mit `COMPANION_NATIVE_BRIDGE=1`
(exakt `1`), weil der Renderer unter `native-overlay/` eingefroren ist und
kein ausgelieferter Pfad ihn startet; der Start protokolliert dann eine
Zeile. Ohne die Variable laufen nur Erfassung und
`publish_native_overlay_minimap` weiter, es hört kein Server auf der Pipe.
Die Overlays selbst schaltet weiterhin der Master-Schalter. Die App startet sich mit dem `overlay`-Subkommando neu (eine einzige
ausgelieferte Exe, kein zweites Programm im Installationsordner), übergibt
ihr die Overlay-Events und -Commands über die benutzergebundene Named Pipe und
spiegelt Sichtbarkeit und Geometrie der beiden Fenster an den Kindprozess. Beim Start
holt sich das Programm, was die Seiten beim Laden holten: Storage, Master-Schalter,
die Wiederholung des Laufzeitzustands (Sprache, Ladebildschirm) und die Schnappschüsse
von Jungle-Tracker, Augment-Auswahl und Heilrelikten. Der Kindprozess endet mit der App.
## Overlay-Steuerung

Unter **Einstellungen → Overlay** findest du zuerst die Karten für **Summoner's Rift**,
danach **ARAM & Arena** mit Augment-Wertungen und ARAM-Heilrelikten. Gemeinsam genutzte
Module stehen nur einmal unter Rift. Die Vollbildoptionen folgen unter **Spielkonfiguration**.
Jede Modulkarte zeigt, was im Spiel erscheint und wo.
**Beispiel testen** wechselt zwischen zwei Beispielen direkt in der Karte, auch wenn das
Overlay aus ist. Dabei startet keine Bildschirmaufnahme und deine Einstellungen bleiben
unverändert. **Anpassen** öffnet die Optionen des jeweiligen Moduls.

Der **Overlay-Editor** verschiebt die sechs Panels (Next Buy, Skills, Wards, Timer,
Jungler, Jungle-Route) frei auf dem Bildschirm und skaliert sie zwischen 0,75 und 1,50;
**Speichern**, **Zurücksetzen** und **Abbrechen** schließen die Bearbeitung ab, ohne
die übrigen Einstellungen anzufassen. Layouts lassen sich getrennt für den Standard,
je Spielmodus und je Rift-Rolle hinterlegen (adaptive Overlay-Profile): Mit aktiver
Automatik schaltet das Overlay beim Spielstart selbst auf den passenden Modus bzw. die
Rift-Rolle um, sonst gilt immer das von Hand gewählte Profil. Unter dem normalen
Next-Buy-Ziel können bis zu zwei situative Kaufalternativen erscheinen — nur, wenn
sichtbare gegnerische Fertig-Items im laufenden Spiel belegt sind; nie aus erfundenen
Schadensanteilen und ohne Kaufbefehl.

Im Spiel zeigt die goldene Taste die nächste Fähigkeit an. Beim Einkauf ist das
fehlende Gold für das Ziel goldfarben, kaufbare Items sind grün markiert.
Mit **Deckkraft** regelst du den Hintergrund von Kaufziel, Fähigkeiten, Jungle-Route
und Gegnertracker. Bei 10 % bleibt der Hintergrund vollständig durchsichtig.

Unter **Einstellungen → Overlay → Overlays einschalten** lassen sich alle
nativen Overlays gemeinsam abschalten: Spielpanels, Augment-Badges und
Ladebildschirm. Die Auswahl der einzelnen Module bleibt gespeichert. Vorschau
und Verschieben werden dabei beendet; die Ansichten im Hauptfenster bleiben
verfügbar. Der Hauptschalter gilt auch nach einem Neustart.

Neue Skill-Empfehlungen werden im Overlay sofort übernommen. Augment-Tierdaten
können sich nach einem vorübergehenden Abruffehler auch innerhalb derselben
Partie erholen. Dafür werden die bestehenden Quellen verwendet; ein erneuter
Tierabruf erzeugt keine Sichtbarkeitsevidenz für die Auswahlkarten.

Der [Overlay-Vergleich](docs/research/overlays/feature-matrix.md) dokumentiert die
untersuchten Funktionen von Blitz, OP.GG und U.GG. Prüfungen und Grenzen des
aktuellen lokalen Stands stehen in der
[Verifikation](docs/research/overlays/validation.md).
Das Terminal-Grid enthält **11 schaltbare Module, 11 Anpassen-Disclosures und
12 direkte Karten inklusive letzter Fullscreen-Information ohne Schalter**.
Acht Holdzeilen gelten für `panel`, `skills`, `itemdiff`, `timers`, `inhibitors`,
`jungler`, `wards`, `jungle-route`; `inhibitors` ist ein reiner Hold-Eintrag ohne
verschiebbares Panel. Heilrelikte teilen den timers-Hold, Augments/Loadscreen
haben keinen eigenen. Globale Steuerung steht einmal vor dem Grid.
`wards_v1` und `jungleRoute_v1` sind Frontend-Opt-ins (exakt `'1'`, Default aus);
`inhibitors_v1` ist an außer `'0'`; fehlt er (oder der Inhibitor-Hold), leitet das
Backend ihn bei Migration und jedem Import aus `timers_v1` (Hold aus
`overlayHold_v1.timers`) ab;
`relicTracker_v1:{enabled:boolean}` gehört ausschließlich dem Backend. Die
Karten bestätigen Änderungen erst nach erfolgreicher Speicherung. Die
Fullscreen-Aktionen reichen nur Nutzerklicks an die bestehenden Prüfen-/Randlos-/
Wiederherstellen-Buttons durch; Öffnen, Refresh und Sprachwechsel ändern keine
Spielkonfiguration. Texte und Details sind in en/de/es/ko vorhanden; FR bleibt
der bestehende EN-Baguette-Transform.

## Features

Die sechs Haupt-Tabs heißen **Live, Champions, Builds, Patch, Profil,
Einstellungen**. In der Web-/Preview-Variante wechseln die Zifferntasten
`1` bis `6` direkt dorthin (4 = Patch, 5 = Profil, 6 = Einstellungen);
die Desktop-App installiert diese Tastaturkürzel nicht.

- **Patch-Tab:** Zwischen Builds und Profil. Die offiziellen Patchnotizen des
  aktuellen Patchs in deiner UI-Sprache, nur als Text von
  `www.leagueoflegends.com` (Artikel und Patch-Index lassen sich im Browser
  öffnen; geladen wird sonst nichts). Oben steht ein persönlicher Abschnitt mit
  deinen meistgespielten Champions und ihren Änderungen in diesem Patch,
  dazu Änderungen an Items deiner gespeicherten Builds und an häufigen Gegnern.
  Der persönliche Vergleich nutzt bis zu 100 eigene Partien. Eine unbekannte
  Spielversion zählt weder zum aktuellen Patch noch zum Zeitraum davor. Die Zahlen
  zeigen deinen Verlauf, nicht die Ursache für Siege oder Niederlagen.
  Darunter stehen die vollständigen offiziellen Notizen. Passende Champion-,
  Fähigkeits-, Item- und Zaubersymbole kommen aus dem Spielkatalog. Bei fehlender
  Zuordnung bleibt der Originaltext lesbar. Nach einem neuen Patch zeigt
  der Tab beim ersten Start ein einmaliges „Neu“-Badge.
- **Champions-Notizbuch:** Private Notizen je Champion in der Champion-Ansicht —
  nur lokal auf diesem Gerät, bewusst nicht im Einstellungen-Backup und nicht
  aus fremden Backups beim Import. Existiert eine Notiz, zeigt die
  Champion-Select-Kurzfassung eine einzeilige Zusammenfassung.
- **Quellenvergleich:** Unter den Champion-Empfehlungen steht eine kompakte
  Gegenüberstellung der Kernitems der kompatiblen Quellen (höchstens drei
  je Anbieter, mit Region, Rang und Patch als Kontext): Übereinstimmendes
  und Abweichendes ist markiert, veraltete Angaben bleiben als solche
  sichtbar. Die Zeilen entstehen aus den ohnehin vorliegenden Kandidaten —
  keine zusätzliche Anfrage und kein gemitteltes „Ranking“.
- **Scuttler kennenlernen:** Derselbe kleine Pixel-Begleiter bleibt auf freien
  Flächen des Hauptfensters. Gras zum Scuttler ziehen oder erst das Gras und dann
  den Scuttler anklicken; alternativ mit Tab fokussieren und Enter/Leertaste
  verwenden. Escape legt Gras zurück. Mit angenommenen Mahlzeiten wächst das
  Vertrauen: ab sechs ist ein **neuer**, bewusster Streichelklick möglich, mit
  kleinen Pixelherzen. Erreichte Meilensteine feiert er mit seinen vorhandenen
  Gesten und zeigt den Fortschritt an — neue Pixelart ist dafür nicht nötig.
  Keine Pflegepflicht, kein Hunger und kein Vertrauensverlust.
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
- **Gegnerischer Jungle Tracker (Opt-in):** Unter Einstellungen → Overlay einschalten. Liest ausschließlich sichtbare Minimap-Pixel über Windows Graphics Capture und lokale Live-Client-Daten; keine Prozessspeicherzugriffe oder Spieleingaben. Erfasst den gegnerischen Jungler, zeigt letzte Sichtung, MIA und Respawn sowie ab 1:15 eine ausdrücklich als **Schätzung** markierte Wahrscheinlichkeits-Heatmap über 61 Kartenorte. Die Referenzbilder aller fünf Gegner (inklusive HUD-/Kayn-Varianten) konkurrieren bei der Erkennung. CS, Data-Dragon-Itemwerte und Objective-Zustände aktualisieren das Positionsmodell. Heatmap und lokale Sprachausgabe sind separat abschaltbar; gesprochen werden nur neue Erscheinungen, keine bloßen Regionswechsel. Blendet ein Overlay-Profil das Jungler-Modul aus, schweigen auch seine Ansagen. Eigene Aufnahmen: Liegt unter `%APPDATA%\dev.miche.lolcompanion\voice\` eine `manifest.json` (`{ "<Ort>": { "text": "<genauer Ansagetext>", "file": "<name>.wav" } }`) mit WAV-Dateien daneben, spielt das Overlay für genau diese Texte die Aufnahme ab und spricht alles andere weiter mit der Windows-Stimme. Die App liefert keine Aufnahmen mit. Der Minimaprahmen wird wie bei manuellen Timern je HUD-Kontext kalibriert. „Minimap erkennen“ erzeugt nur einen Vorschlag; erst „Übernehmen“ speichert ihn. Ohne passende Kalibrierung, frische Daten oder sichtbares Spielfenster werden keine Positionen erfunden. Nur klassisches Summoner’s Rift; keine verborgenen Fog-of-War-Daten. Der Jungle Tracker nutzt das externe egui-Overlay (Overlay-Prozess) und erweitert nicht den nativen DirectX-Hook. Eine echte Ingame-Abnahme dieser neuen Funktion steht noch aus; lokale Algorithmus-, Pixel-, UI- und native Command-Smokes sind davon getrennt.
- **In-Game-Overlay**: Gold bis zum nächsten Item (inkl. Komponenten-Rabatt
  und Backport-Planung), frei verschiebbar, Deckkraft einstellbar, Item als
  Name oder Icon. Manuelles Ziel per Klick wählbar.
- **Ladebildschirm** (abschaltbar): Rang, Winrate, Form und Champion-Mastery
  während des Ladens im Terminal-Design; verschwindet bei Spielstart. Optional
  zusätzlich im Live-Tab oder ausschließlich dort. „Nur im Live-Tab“ ist nur
  bei aktivierter Live-Ansicht auswählbar und wird mit ihr abgewählt.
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
- **Partierückblick:** Öffne im Profil eine Partie aus dem Verlauf. Der Rückblick
  zeigt persönliche Werte, Anteile am Teamergebnis und, soweit vorhanden,
  Vergleiche mit früheren eigenen Partien. Fehlende Messwerte bleiben offen.
  Für Goldstände und Todeszeitpunkte ist die optionale Riot-Timeline nötig.
- **Gold-Verlaufskurve** im Match-Detail (mit Riot-API-Key): eigene
  Gold-Entwicklung als SVG-Kurve mit Kill-Markern.
- **Einstellungs-Backup**: alle Settings (Builds, Overlay-Layout,
  Keys) als JSON exportieren und auf einem anderen Rechner wieder einspielen
  (Merge oder vollständiges Ersetzen). Der Import lädt kein Fenster automatisch
  neu; die gespeicherten Werte werden beim nächsten App-Start übernommen.
  Champions-Notizen und der „Patch gesehen“-Stand bleiben lokal auf dem Gerät
  und wandern im Backup nicht mit.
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
  vorn. Schließen (X) beendet die App vollständig; der Schalter „Im Tray minimieren" (`minimizeTray_v1`) legt sie stattdessen in den Tray — Watcher und Overlays
  werden mitbeendet.

## Struktur

```
crates/companion-core/      Fachliche Mitte (Prefs, i18n, Items, Builds, Live-Board, Overlay-Karten, Haustier)
crates/companion-backend/   LCU/Live-Client, Provider, Data Dragon, SQLite, Event-Strom, Backend im App-Prozess
crates/companion-app/       Dioxus-App: Fenster, Tabs, View-Models — eigenes Workspace, eigene Assets unter assets/
crates/companion-overlay/   egui-Overlay als eigener Prozess (Panels, Move-Mode, Preview, Selbsttests)
crates/companion-ipc/       Die Naht: CommandName, EventName, Payloads, Backend-Trait
crates/companion-win/       Win32-Schicht (Fenster, Klickdurchlass)
tools/preview/              Browser-Mock (Fixtures, mock-bootstrap, dev-preview.html)
tools/standalone/           Preview-Backend der einen Standalone-HTML-Datei
tests/preview/              Playwright-Familien "app" und "standalone", node --test-Verträge
scripts/                    dev, next-build, next-test, build-standalone, live-build, gates, launch-latest
docs/                       HISTORY, DECISIONS, DEVELOPMENT, LIVE_SUITE, APP_TESTS, OVERLAY_TESTS, mapping/, reference/
```

Entwickler-Leitfaden (Befehle, Architektur, Konventionen, Verifikationsregeln): `AGENTS.md`.

## Backend-Events → Frontend

| Event | Payload | Quelle |
|---|---|---|
| `status` | `{ source, state }` | LCU/Data-Dragon-Verbindungszustand |
| `summoner` | `{ gameName, tagLine, level, profileIconId }` | LCU current-summoner, bei Connect/Reconnect |
| `gameflow` | `{ phase }` | LCU WS (`Lobby`, `ChampSelect`, `GameStart`, ...) |
| `champ-select` | `{ active, seq, championId, name, allies, enemies, myTeam, theirTeam, enemyPositions, position, role, mode, gameMode, queueId, mapId, gameId, gamePatch, contextGeneration, … }` | LCU WS + autoritativer Gameflow-Kontext; dedupliziert und replaybar |
| `locale` | `{ locale }` | LCU region-locale (Item-DB-Sprache) |
| `live` | `{ inGame, gameTime, mode, modeVariant, gameMode, queueId, mapId, mapNumber, mapTerrain, gameId, gamePatch, contextGeneration, sessionKey, championId, role, position, gold, champion, items, inventory, team, players, events, timerHistoryComplete, abilities, observedAtUnixMs, evidenceBinding, hud }` (inaktiv exakt `{ inGame: false }`) | Port 2999, 1s-Poll; sessiongebundener LCU-/Loading-Kontext; HUD ausschließlich gelesene Konfiguration und Fenstergeometrie. `mapNumber` bleibt unabhängig vom aufgelösten `mapId` |
| `loading-screen` | `{ active, generation, revision, lifecycle, presentation, reason, mode, mapId, players:[{team,slot,self,championId,name,…}] }`; inaktiv `players:[]` | Sofortiger Roster, danach inkrementelle Stats derselben Generation; Reconnect und Präsentationssuppression sind nicht terminal. GameStart-Event/Late-attach-Evidenz beendet, Spieluhr 0 allein nicht. Gründe u. a. `liveOnly`, `alreadyStarted`, `unsupportedLayout` |
| `move-mode` | `{ on }` | Drag-Modus fürs Gold-Overlay |
| `overlay-hint` | Overlay-Sichtbarkeits-/Ziel-Hinweis | Overlay-Steuerung im Backend |
| `overlay-control` | `{ enabled, revision }`; monotone Revision innerhalb der App-Sitzung | Persistenter Hauptschalter; alle Fenster verwerfen ältere Antworten |
| `scoreboard-geometry` | `{clientWidth?,clientHeight?,panel?,headerSeparatorY?,seamX?,rows?,gameClientRectPx:{x,y,width,height},globalScaleMilli:number|null,cacheKey:string|null}` | Aktuelle Scoreboard-Platzierung oder ohne Geometriefelder ein ausdrückliches Löschen. Erste Erkennung gilt nur im laufenden Spiel; zwei übereinstimmende Erkennungen auf getrennten Tastendrücken speichern sie je Clientgröße/HUD-Skalierung/Spielpatch (major.minor). Spielbeginn, HUD-Wechsel, Spielende und Runtime-Replay senden den aktuellen Stand. Sichtbarkeit bleibt ausschließlich tastengesteuert. |
| `global-key` | Tastenflanken der registrierten Item-Hotkeys (rein lesend) | `hold_keys.rs` |
| `mayhem-tiers` | `{ ready, cached, status:{aram,arena}, error }`; `status` trägt je Modus Quelle, HTML-Datenversion, Abfragezeit/TTL und bekannte bzw. unbekannte Tiers (die Pool-Listen liefert nur der Command `get_mayhem_tiers`) | `mayhem.rs`; derzeit ohne Sender: der Start lädt die Pools nicht mehr vor, der Hub fragt `get_mayhem_tiers` ab dem ersten ARAM-, Mayhem- oder Arena-Modus. Name und Payload bleiben Teil der Naht; allgemeine Modusliste, keine Champion- oder situative Bewertung |
| `augment-selection` | `SelectionState`-Snapshot (schemaVersion 1): Phase, Generation/Revision, Kartenrahmen in Capture-Pixeln, Geometrie, Identität und nullable Bewertung; Rating-Metadatenschema 3 mit Quelle, Population, Patch, Datenversion, Quellen-/Abrufalter sowie `tierId:1…5|null`, `pickRate:number|null` (Arena-Championanteil 0…1) | `augment_overlay.rs`, 4 Hz bei sichtbarer Auswahl; fehlende/abgelaufene Evidenz oder unbewertete Choice erzeugt kein Badge |
| `jungle-tracker` | `{schemaVersion, revision, sessionKey, gameTime, status, reason, config, observedAtUnixMs, geometry, jungler, probability, sighting}`; getrennte Sichtungs- und Schätzbelege, niemals eine beobachtete Position aus der Heatmap | `jungle_tracker.rs`, opt-in; Pixelanalyse bis 6 Hz, Positionsfilter 0,5 s, Snapshot 1 Hz; Spiel-/Geometrie-/Fokuswechsel verwerfen alte Evidenz |
| `augment-picks` | `{ mode, gameId, players: [{ name, champion, championId, local, ids, names }] }` | LCU-EOG nach Partieende; Mayhem `PLAYER_AUGMENT_*`, Arena `augmentPlatformIds`. Keine angebotenen Karten. |
| `match-history` | `{ synced, total, detailBackfilled }` bzw. `{ error }` | LCU-Match-Sync nach Partieende: neu gespeicherte Spiele, Gesamtzahl im Fenster und nachgeladene Details |
| `app-storage-changed` | `{key,value:string|null,sourceId}`; Änderungs-Fanout nach SQLite-Writes, backend-owned Keys mit `sourceId:'backend'`, Settings-Importe mit `sourceId:'settings-import'` | `storage.rs`; alle Fenster resyncen |
| `relic-timers` | `{schemaVersion:1,sessionKey,revision,status,reason,relics:[{id,state,pickupGameTime,nextSpawnGameTime,assumption}],observedAtUnixMs}`; vier `heal:1…4`, nullable Zeiten, `state:present|absent|unknown`, `status:off|waiting|needs_calibration|tracking|unavailable` | Opt-in-WGC-Reliktbeobachtung; Default off/Revision 0/Session null/vier unknown. Nur beobachtetes present→absent erzeugt pickup+92.5 mit `assumption:'wiki-beam-2.5s'`; keine Erstspawnannahme |

`live.players[]` behält `champion/team/position/level/respawn/itemGold` und ergänzt
stabile `key`, `isMe`, nullable `championKey`, `kills/deaths/assists`, nullable
`wardScore`, zwei nullable rohe Spellkeys und `items:[{id,count,slot}]|null`.
`null` heißt unbekannte Quelle, `[]` bekannt leer. `events[]` behält
`id/name/time/dragon/inhib/killerTeam` und ergänzt nullable `inhibTeam:ORDER|CHAOS`
und `inhibLane:top|mid|bot`. Neue Inhibitor-/Relikt-/Routenpfade verlangen
numerisches `mapNumber` und exakt gleiches `mapId`; kein Mapfallback.
Getter, Setter und Events teilen die Revisionsgrenze. Identische/ältere Revision
verlängert keine Frische; Zahlen brauchen sowohl monotones Empfangs- als auch
Unixquellenalter von 0…1200 ms und verschwinden bei Session-/Fokus-/Masterverlust.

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

**Statische Items sind keine Statistik.** `availability(id, context, purpose)`
aus `companion-core` prüft Kartenflags, Championbeschränkungen, Variante, Assetversion und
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

## Commands

| Command | Zweck |
|---|---|
| `set_overlay_move_mode` / `preview_overlay` | Gold-Overlay positionieren/testen (Click-through + `move-mode`) |
| `get_overlay_control()` / `set_overlay_control(enabled)` | Revisionierten Hauptschalter `{ enabled, revision }` lesen bzw. persistent ändern; Aus beendet Vorschau, Verschieben und Augment-Aufnahme und unterdrückt beide nativen Overlayfenster |
| `set_monitored_keys` | Companion-Item-Hotkeys registrieren (read-only Tastenstatus) |
| `set_loadscreen_enabled` / `get_loadscreen_enabled` | Natives Ladebildschirm-Overlay an/aus (persistent) |
| `set_loadscreen_live_enabled` / `get_loadscreen_live_enabled` | Ladebildschirm auch im Live-Tab; Ausschalten löscht die abhängige Nur-Live-Option |
| `set_loadscreen_live_only_enabled` / `get_loadscreen_live_only_enabled` | Nur im Live-Tab anzeigen; erfordert Live-Ansicht, erhält die Einstellung des nativen Overlays |
| `check_game_config` | Prüfen, ob die LoL game.cfg gefunden wird |
| `get_game_window_mode` | WindowMode lesen (0=Fullscreen, 1=Windowed, 2=Borderless); fehlender Wert ist ein Fehler |
| `publish_native_overlay_minimap(frame)` | Nur vom eigenen Overlayfenster: bis zu 32 typisierte Timer-Marker weitergeben, exakt gebunden an die vom Backend gelieferte Live-Beobachtung und deren 1,2-s-Frist. Die Frames erreichen den DX11-Renderer nur, wenn der Pipe-Server mit `COMPANION_NATIVE_BRIDGE=1` gestartet wurde |
| `set_borderless_windowed` / `restore_game_config` | LoL auf Borderless stellen / game.cfg aus Backup wiederherstellen |
| `replay_runtime_snapshot` | LCU-Zustände nach verzögertem SQLite-Boot erneut emittieren |
| `get_profile()` | Beschwörer-Profil (Identität, Rang, Mastery, Matches); Null = Client getrennt |
| `get_match_detail` / `get_match_timeline` | Match-Details bzw. -Timeline (LCU) |
| `search_summoner` / `get_profile_for` | Beschwörer suchen / Profil eines anderen Accounts (Multi-Account-Viewer) |
| `import_runes` / `import_spells` | Runenseite bzw. Beschwörerzauber per LCU übernehmen |
| `get_collection` / `get_collection_asset` | Champion-Kollektion und -Assets (LCU); die Saison-Ränge liefert die Zeile mit `get_season_ranks(puuid?)` |
| `sync_match_history` / `get_match_history` / `get_match_details` | lokale Match-Historie synchronisieren/lesen (SQLite) |
| `get_profile_stats` / `get_rank_history` | Profil-Statistiken und Rang-Verlauf |
| `fetch_recommendations(slug, championId, position, tier?, region?, modeVariant?)` | normalisierte Empfehlungen; Quelle automatisch. `modeVariant` ist ein optionaler String oder `null`: unbekannt bleibt `null`, explizite Varianten benötigen passenden Quellbeleg und getrennte Cacheidentität (tier: emerald/diamond/master/platinum/all, Default emerald). Die Antwort enthält additiv `sources`: Kernitem-Zeilen der kompatiblen Anbieter (höchstens drei IDs je Zeile, mit Kontext und `stale`); bei alten Cacheeinträgen fehlt das Feld |
| `fetch_synergies(slug, position, tier?)` | Duo-Synergien + Counter (op.gg) |
| `fetch_champion_trends` | Modusgeprüfte Champion-Trends: Rift/ARAM OP.GG, Arena Lolalytics-Tagesreihe; Mayhem ausdrücklich nicht verfügbar. `championId` ist Pflicht: ohne sie (oder mit ungültiger ID) antwortet das Backend mit einem Fehler, bevor ein Provider-Abruf startet; einen HTML-Seiten-Fallback gibt es nicht |
| `fetch_tier_list` | Tier-Liste je Modus (Rift/ARAM/Arena), Quelle automatisch (op.gg, Mobalytics, Lolalytics) mit Herkunftsangabe |
| `get_season_ranks(puuid?)` | Saison-Endstände: LCU (aktuell/Vorjahr) + öffentliches Archiv aller früheren Saisons + lokale Snapshots |
| `fetch_probuilds(slug, championId)` | letzte Profi-Matches (probuildstats); die Quelle wird über die Champion-ID abgefragt, `slug` bleibt nur als Teil der Argumentform |
| `fetch_mayhem_augments` / `get_mayhem_tiers` | Bestehender Mayhem-Hub-Abruf bzw. dessen allgemeine Modus-Tiers aus Blitz-HTML; `get_mayhem_tiers` lädt die Pools bei Bedarf (24 h Cache) und wird erst ab dem ersten Nebenmodus gerufen. Die Auswahl-Badges nutzen den getrennten JSON-Datenweg; keine Win-/Pick-Raten |
| `get_jungle_tracker_snapshot()` / `set_jungle_tracker_config(config)` | Revisionierten Jungle-Zustand lesen bzw. Opt-in, Heatmap, lokale Ansagen und Lost-after-Zeit (Backend 10–300 s, UI 10–30 s) persistent setzen; Aus verwirft Aufnahme und alte Positionsbelege |
| `get_relic_timers_snapshot()` | Aktuellen `RelicTimersSnapshot` direkt lesen, kein Envelope |
| `set_relic_tracker_enabled({enabled:boolean})` | Backend-owned `relicTracker_v1:{enabled}` persistieren; Speicher-/Validierungsfehler rejecten ohne Zustandswechsel. Erfolgreicher Wechsel löscht Session/Beobachtungen, erhöht Revision und liefert denselben Snapshot wie `relic-timers` (`off`/`waiting`); identischer Opt-in erhöht nicht |
| `get_jungle_route({championKey,side:'blue'|'red'})` | `JungleRouteResponse:{status:'ok'|'unavailable',source:'blitz-junglePaths',fetchedAtUnixMs:number|null,steps:[{campId,expectedTime}]}`. Öffentlicher Backend-GET, Prozesscache 30 min; Fehler nutzt letzten erfolgreichen Root, nie eine andere Champion-/Seitenroute. Unbekannter/ungültiger Champion → unavailable/leere Schritte, ungültige Side → Rejection. Der Vertrag ist gegenüber der alten Tauri-Shell unverändert (D-22) |
| `detect_jungle_tracker_calibration()` | Einmalige, explizit ausgelöste Fensteraufnahme; liefert `{layoutKey, rect, confidence}` als clientrelativen Minimap-Vorschlag ohne Speicherung. Benötigt aktuelle Partie und verifiziertes Vordergrundfenster |
| `get_augment_selection_snapshot` / `set_augment_overlay_enabled(enabled)` | Aktueller Auswahl-Snapshot fürs Overlay / Spiegel des Schalters „Augmente“; ohne ihn keine Fensteraufnahme |
| `fetch_champion_augment_tiers(championId, mode, modeVariant)` | Champion-/Modus-Basisbewertung aus dem öffentlichen Blitz-JSON, Metadatenschema 3. Echte Champion-ID, Modus, Quellpatch, Quellpopulation, Erzeugungs-/Abrufzeit und exakte Quellen-URL werden gebunden. `modeVariant` darf unbekannt sein: die Quelle behauptet keine Variantenbewertung. Keine Winrate; nullable Arena-Champion-PR als unveränderter Anteil 0…1, Mayhem/allgemeine Population/ungültige Werte null. |
| `get_draft_intel` | Draft-Analyse aus dem Champ Select |
| `get_pick_suggestions` | Pick-Advisor: eigener eindeutiger Rift-Pool gerankt gegen die Gegner-Picks; `ownWins` nullable, `ownWinRate` bei unvollständigen Ergebnissen nicht gesetzt; `poolSize` zählt kompatible Champions |
| `riot_backfill` / `get_match_v5_timeline` | optionale Riot-Web-API: Historien-Backfill und Match-v5-Timeline (Gold-Verlaufskurve; ein vorhandener importierter Alt-Key bleibt nutzbar) |
| `check_update` / `open_release` | Update-Badge gegen GitHub-Releases / Release-Seite öffnen |
| `storage_initialize` / `storage_set` / `storage_remove` | SQLite-Zustand laden, migrieren und fensterübergreifend speichern; `storage_set` nimmt optional `expected: {value}` (Guard gegen fremde Zwischenänderungen, Konfliktantwort exakt `storage-conflict: <key>`) |
| `export_settings` / `import_settings` | Settings-Backup als JSON exportieren/einspielen (Merge oder Ersetzen) |
| `get_item_db(locale?, withStatus?, allowFallback?, version?, fallbackVersion?)` | Item-Datenbank aus Data Dragon plus CommunityDragon, locale-Fallback wie das Frontend; Platten-Cache unter `cache/static/` (die optionale CommunityDragon-Evidenz nur, wenn sie brauchbar ist; fehlende, fehlgeschlagene oder unbrauchbare Evidenz wird nach 60 s erneut geholt). Ohne `withStatus` unverändert die Tabelle bzw. der Fehlertext. Mit `withStatus: true` ein Umschlag `{items, version, manifestVersion, manifestStale, manifestRecheckAfterMs, evidenceComplete, evidenceRecheckAfterMs, fallbackError?, retryAfterMs?}` (geladener Patch, neuester Manifest-Patch, gescheiterte Manifest-Prüfung, nächste Manifest-Prüfung in ms, Evidenz vollständig, Ende der Evidenzprüfung des Patches in ms, Grund eines Vorgänger-Patches, Server-Wartezeit; einen Vorgänger-Patch übernimmt der Leser nur beim Kaltstart; mit `allowFallback: false`, das App und Overlay bei gehaltenem Katalog senden, versucht das Backend den Vorgänger gar nicht erst; `version` ist der Patch, den der vorangegangene `get_data_dragon_version` nannte: der Host lädt genau diesen, ohne das Manifest erneut zu fragen, auch wenn es inzwischen weiter ist oder scheitert; `fallbackVersion` ist der Vorgänger, den derselbe Aufruf nannte (`manifestPrevious`), und der einzige, den eine kalte Ladung mit `version` versucht), und ein Fehler ist ein JSON-Text `{error, manifestVersion, manifestStale, manifestRecheckAfterMs, retryAfterMs?}` (`error` = alter Fehlertext, `manifestVersion` `null`, wenn das Manifest selbst scheiterte) |
| `get_static_meta(locale?, withStatus?, allowFallback?, version?, fallbackVersion?)` | Champion-, Runen- und Beschwörerzauber-Katalog desselben Patches; mit `withStatus: true` zusätzlich `manifestVersion`, `manifestStale`, `manifestRecheckAfterMs`, `fallbackError?`, `retryAfterMs?` (Fehler wie bei `get_item_db`); additives Feld `runeTrees`: die `runesReforged.json` der Locale unverändert (Baum → Slots → Runen in Dateireihenfolge, daneben der flache Index `runes`). Ein Backend ohne das Feld lässt den Schlüssel weg, ein Leser liest auch `null` als „keine Bäume“ (kompaktes Runen-Board); die alte JS-UI lädt die Datei selbst und ignoriert das Feld |
| `get_data_dragon_version()` | Der Manifest-Schritt vor jeder Katalog-Ladung (früher `LolData.loadVersion`): `{manifestVersion, manifestStale, manifestRecheckAfterMs, manifestPrevious?}` (`manifestPrevious`: der Vorgänger-Patch der Liste, den eine kalte Ladung nehmen darf) aus dem Manifest-Fenster des Hosts (`versions.json`, sechs Stunden); scheitert die Prüfung mit bekanntem Manifest, antwortet er dieses mit `manifestStale: true`, ohne eines mit dem JSON-Fehlertext wie bei `get_item_db`. App und Overlay fragen ihn, bevor sie Schlüssel und Kaltstart einer Ladung festlegen; die alte JS-UI lädt das Manifest selbst |
| `get_image(url)` | Bildbytes als Base64; nur https und die CSP-Bildhosts plus `cdn.communitydragon.org`, Cache unter `cache/img/` |
| `get_patch_notes(family, lang)` | Offizielle Patchnotizen zur Familie (z. B. `16.24`) in der UI-Sprache: typisierter Artikel als Textblöcke (`status` fresh/cached/stale/unavailable, `languageFallback`, `unavailable`-Grund); nur `www.leagueoflegends.com`, Platten-Cache |
| `open_patch_notes(family, lang, target)` | Offiziellen Patch-Index (`index`) oder Artikel (`article`, nur mit geprüftem Cache-Eintrag) im Systembrowser öffnen; keine URL als Eingabe |

Source of Truth für beide Tabellen: `crates/companion-ipc/src/commands.rs` und `crates/companion-ipc/src/events.rs` (geprüft von `crates/companion-ipc/tests/names.rs`)
(`CommandName`, `EventName`) — neue Commands dort anlegen, in den Handlern von
`crates/companion-backend` bedienen UND hier pflegen.

## Entwickeln & Bauen

```bash
npm run dev             # wasm-Build (dx) + Vite auf :5173; /?preview=<fixture>, Panel /dev-preview.html
npm test                # Wire-Contract, Grenzen, Live-Suite-Fixture und next-parity (node --test)
npm run verify          # design + test + next:build + standalone + test:next + test:standalone — das Pflicht-Gate

cd crates/companion-app && cargo run            # die App lokal starten (desktop)
cargo test                                      # App-Tests (eigenes Workspace)
cargo test --workspace  # Core-, Backend-, IPC- und Overlay-Tests (Wurzel-Workspace)
scripts/gates.sh rust|win|js|next|supply        # die gesammelten Stufen

npm run live:build      # Release-Build von App und Overlay + scripts/launch-latest.ps1 -Sync → %OUT%\lol-companion.exe
                        # Installer: `dx bundle` aus crates/companion-app (NSIS, Dioxus.toml)
```

## Augment-Tiers über den Auswahlkarten (Arena und Mayhem)

Während der Augment-Auswahl steht der Tier-Buchstabe in einer Platte an der
Unterkante des Beschreibungsbereichs jeder Karte: Die Plattenoberkante liegt
20 % der Plattenhöhe über dieser Kante, 80 % darunter; horizontal ist sie auf
die Beschreibungsmitte zentriert. Blitz liest die Karten aus dem Spielprozess
(DirectX-Hook, UI-Knoten `Cherry/AugmentSelection` bzw. `Kiwi/KiwiAugmentSelection`).
Companion erfasst Auswahl und Bewertungen weiterhin lesend:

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
   lokale Windows-OCR des Namensbands, exakter Abgleich mit Blitz-Metadaten für
   den konkreten Modus, Patch und die Client-Sprache. Eine ID-Grenze bei 1000
   ist unzulässig: der geprüfte Arena-Katalog enthält 38 IDs oberhalb dieser
   Grenze. Nach einem ruhigen Bildwechsel sowie spätestens nach einer Sekunde
   wird die Identität erneut gelesen. So bleiben Rerolls erkennbar, deren
   grobe Bildsignaturen ähnlich sind. Erfolglose OCR wird nach 500 ms wiederholt.
4. **Tier:** Die öffentlichen JSON-Antworten von Blitz werden über Karten-IDs
   verbunden: Champion-Basisbewertung zuerst, sonst die ausdrücklich allgemeine
   Modusliste desselben Providers. `Champion tier` und `Mode tier` bleiben
   sichtbar unterscheidbar. Ein explizit unbewerteter Champion-Eintrag sperrt
   den allgemeinen Rückfall. Quellalter und Abruf-TTL werden getrennt geprüft;
   ein späterer Cacheeintrag verlängert die Frische nicht. Teillisten bleiben
   Teillisten; unbekannte oder
   mehrdeutige Identität erhält keine S-/D-Vorgabe. Leistungstier und
   Silber/Gold/Prismatisch sind verschiedene Angaben. Keine Augment-Winrates;
   Basiswerte sind keine situationsabhängige Upgrade-/Ersetzungsbewertung.
   Fehlt die Spielversion im Live-Client, wird sie begrenzt und ausschließlich
   lesend über LCU `GET /lol-patch/v1/game-version` ergänzt.
5. **Anzeige:** `augment-selection`-Snapshot durch `SelectionState` (Generation,
   Revision, 1,2 s Evidenzfrist). Das durchklickbare Overlay skaliert mit der
   gemessenen Clientgröße nach der belegten Blitz-Formel
   `s = clamp(0.5*(Clientbreite/3840 + Clienthöhe/2400), 0.4, 1.0)`; Tiericon
   `trunc(50*s)`, Schriftgröße, Padding (`0.7*TextHeight`) und Gap
   (`0.5*TextHeight`) folgen daraus. Die League-UI-Skalierung ist ohne neue
   Datenquelle nicht lesbar und bleibt bei `1.0`; Context-/Source-Zeilen fallen
   nie unter 10 CSS-Pixel. Die Beschreibungsunterkante wird aus dem gemessenen
   Kartenrect abgeleitet (`cardTop + 0.85*cardHeight`, Annahme A-3; belegt ist
   nur das Titelband bei 38–62 %; L-27 setzt die Spec-Formulierung „keine
   Desc-zu-Card-Prozentzahl“ dafür außer Kraft). Der Eckenradius bleibt 0 —
   bewusste Abweichung von Blitz (10). Die Platte ist inhaltsbreit
   (`width: max-content`, nur durch den Kartenrand per `max-width` begrenzt),
   nicht mehr 164 px. Sie blendet beim ersten Frame mit weniger als drei
   gültigen Karten aus. Ein einzelner fehlender Frame behält OCR-Identität und
   Layout: Bei unverändertem, noch frischem Cache erscheint die Platte mit dem
   nächsten regulären Beobachtungstick wieder (rund 250 ms). Ausnahmen sind
   eine fällige 1-s-Revalidierung (synchrone OCR bis zum 3-s-Abbruch), ein
   OCR-Nulltreffer oder -Fehler (Identität verworfen, 500-ms-Retry-Backoff)
   sowie ausbleibende frische Frames. Zwei oder mehr aufeinanderfolgende fehlende
   Frames verwerfen die Identität; die nächste sichtbare Karte verlangt frische
   stabile OCR. Keine Animation. Restrisiko:
   Hover vergrößert eine Karte pixelmessbar und kann einen Einzelframe-Miss
   (250-ms-Blink) auslösen; das ist nicht „flimmerfrei“. Unerkannte oder
   unbewertete Angebote und Prismatic-Item-Runden erhalten **kein Badge**, kein
   geratenes Tier. Unverändert bleiben WGC/OCR mit 4 Hz und der Verzicht auf
   Spielspeicher- und Eingabezugriffe. Bei belegter Arena-Championpopulation
   steht die Pickrate als Anteil×100 mit zwei Dezimalstellen
   (z. B. 0.09594457988939763 → 9.59%). Nur der Zahlenwert nutzt die numerische
   Quell-Tier-ID (1/2 türkis, 3 grau, 4/5 rot, null neutral). PR-null lässt ein
   gültiges Tier bestehen; Mayhem/general haben keine PR. Daraus folgen weder
   Winrate, Rang noch situationsabhängige Bewertung (D-67).

**Nativ abweichend (bewusst):** Der native DX11-Renderer
(`native-overlay/src/model.h:181-183`) zeichnet weiterhin 164×36 bei
`cardTop + 8` und kennt weder Desc-Anker noch Auflösungsskalierung. Fullscreen
ist in diesem Auftrag nur Fensteroverlay + Borderless-Hinweis (L-13, D-70); der
native Renderer ist kein ausgelieferter Pfad und wird hier nicht nachgezogen.
Der Backend-Pipe-Server ist ebenfalls standardmäßig aus und wird nur mit
`COMPANION_NATIVE_BRIDGE=1` gestartet.

Das alte, separate Overlay-Augmentlistenpanel ist entfernt. Der Schalter
`mayhemTier_v1` bleibt der Opt-in für den vorhandenen Kartendetektor; gemeinsame
Kataloge, Moduslisten und Champion-Tierquellen bleiben erhalten. Es gibt keinen
zweiten Detektor. Badges dürfen nur auf frischer, sitzungsgebundener
Kartenevidenz stehen; Quelleninformationen gehören außerhalb der Click-through-
Badges in Details. Das Einklappen der Auswahl beweist noch keinen Pick.

Der vertiefte Vergleich einschließlich Hexgate, Quellenverträge, echter
Rerollbilder und nativer Custom-Tests steht in
[Augment-Umsetzung und Abnahme](docs/research/overlays/augment-implementation-validation.md).
Borderless bleibt die verlässliche Einstellung für das externe Companion-Fenster.
Ein Fullscreen-Menülabel beweist keinen exklusiven Präsentationsmodus; Windows
Fullscreen Optimizations können ebenfalls Desktop-Overlays zulassen. Der
Windows-Hinweis meldet daher nur einen möglichen Konflikt. Die im Spiel geprüfte
Konfiguration ist `0=Fullscreen`, `1=Windowed`, `2=Borderless`.

## Inventarwert, Kontrollaugen und statische Route

Der Inventarvergleich ergänzt das Tab-Scoreboard: Itemwerte über den Inventaren,
Differenzen der fünf indexgepaarten Spielerzeilen an der Mittelnaht und Teamsummen
mit Gesamtdifferenz darunter. Er zeichnet keine eigenen Itemslots oder Kills.
Die Position folgt dem League-Fenster; ohne passende Geometrie bleibt die Anzeige aus.
**Getragener Itemwert ist nicht aktuelles Teamgold:** Rechnung ausschließlich
das Item-`gold` aus Data Dragon (`gold.total`)×count; 2419/2421/2424 zählen 0,
2423 zählt 650. Kein `price`-/Bargold-/`itemGold`-Fallback. Unbekannte IDs oder
`items:null` machen die Summe unvollständig und unterdrücken das Delta; `[]` ist
bekannt leer. Die Komposition folgt Blitz, Rechnung und Grenzen D-66.

**Kontrollaugen verbraucht** zählt nur beobachtete Nettorückgänge des Items 2055
seit der ersten Baseline derselben Session: 2→1→0 ergibt 0→1→2. Einkauf allein
zählt nicht. Verkäufe können zählen, Kauf und Verbrauch zwischen Polls können
sich aufheben; das beweist keine Platzierung und keine vollständige Historie.
Unbekannte Inventare sind nicht 0. Die Supportitemliste
`3865,3866,3867,3869,3870,3871,3876,3877` (nicht 3868) sperrt den Spieler dauerhaft
für die Session mit „—“; Sessionwechsel verwirft Baseline und Zähler. Beobachtung
läuft auch bei verborgenem/ausgeschaltetem Panel weiter (OP.GG-Semantik).

Die **eigene statische Jungle-Route** ist vom Gegnertracker getrennt (D-68).
Quelle ist der öffentliche Backend-GET
`https://utils.iesdev.com/static/json/lol/junglePaths`; kein Browserrequest, kein
neuer Event und keine Backendpersistenz. Nur Opt-in + Master, numerische Map11
mit identischem mapId, genau ein eigener Spieler mit stabilen Keys, rohem
`SummonerSmite` und ORDER→blue/CHAOS→red geben sie frei. Nummerierte Marker und
Liste zeigen statische Sollzeiten, **keinen beobachteten Campabschluss**, keinen
Ahead-/Behind-/Stolenbeleg. Fehlende Geometrie erlaubt die Liste mit Hinweis,
aber keine Marker; Nutzeranker haben Vorrang. Livequellen-/Empfangsalter über
1200 ms, Session-/Fokusverlust oder gameTime > letzter Sollzeit+45 blenden aus;
kein Fortschreiben per Wanduhr und kein OP.GG-/GEP-/Spielobjektfallback.

## Minimap-Timer

Die Minimapebene nutzt dieselbe Ereignisquelle wie die bisherige Zeitachse.
Unter **Einstellungen → Overlay → Timer → Minimap und manuelle Timer** öffnet
sich der eigene Verschiebemodus. Ein Rahmen lässt sich über die Minimap ziehen,
skalieren und speichern. Unbekannte Positionen werden über **Position setzen**
kalibriert. Die Speicherung trennt Karte, Terrain, Fenstergröße, HUD-Skalierung
und linke/rechte Minimap. Für das hier vermessene Map12-Layout bei 2560×1440
liegt eine Referenz vor; andere Konfigurationen benötigen eine Kalibrierung.

Inhibitor-Timer haben eine eigene Karte mit eigenem Schalter (`inhibitors_v1`)
und eigener Hold-Taste; der Timer-Schalter steuert nur Drache, Baron und
Champion-Respawns. Inhibitor-, Drachen- und Barontimer stammen aus Live-Ereignissen. Inhibitoren
verwenden normalisiertes `InhibKilled`/EventTime+300 s auf Map11 und Map12;
parsebares `InhibRespawned` beendet den passenden Team/Lane-Timer (tatsächliche
Live-Auslieferung unbestätigt). Unbekanntes Team/Lane oder Mapwiderspruch erzeugt
keine Zahl. OP.GG-Formel/-Stil auf SR und bestehende Map12-Anker sind umgesetzt,
Pixelparität bleibt offen. Unvollständige Drachenhistorie, Sonderqueues und
unbekanntes Terrain erzeugen weiterhin keine geratenen Drachenmarker.

ARAM-Heilrelikte starten **nicht manuell und nicht zum Erstspawn**. Ein lokales,
standardmäßig ausgeschaltetes WGC-Opt-in beobachtet sichtbare Relikticons auf
Map12 mit identischem mapId, passender Kalibrierung und frischer sichtbarer
Aufnahme/Geometrie. Nur present→absent erzeugt pickup+90 s+2.5 s. Die **2.5 s
sind Wikiannahme** (`wiki-beam-2.5s`), kein gemessener Beam-/Riotbeleg. Unknown,
fehlende Anker, Capture-/Fokus-/Session-/Masterverlust und Alter >1200 ms lassen
keine Zahl stehen. Darstellung folgt Blitz-Legacy; echte WGC-Klassifikation,
Colorblind/Fog/HUDvarianten und Map12-Ankerpixel bleiben live offen.

Manuelle **Jungle-Camps** bleiben erhalten: Ziel und Dauer wählen, **Start**
oder dessen Marker anklicken. **M** kennzeichnet einen manuellen Timer.
Die Dauer ist eine ausdrückliche Eingabe von 1–3600 Sekunden. CS- oder
Heilungsänderungen lösen keinen Timer aus. Manuelle Starts gelten nur für die
aktuelle Partie. **Fertig** beendet den Verschiebemodus und stellt Click-through
wieder her. Master, Einzelschalter (Timer bzw. Inhibitor-Timer) und die jeweilige Hold-Taste gelten für beide Ansichten; die Zeitachse zeigt Timer- und Inhibitorzeilen je nach eigenem Schalter und eigener Hold-Taste, das Panel erscheint, sobald eine der beiden Gruppen sichtbar ist; Heilrelikte folgen weiter der Timer-Hold-Taste;
fehlende frische Spieldaten blenden Minimapmarker nach 1,2 Sekunden aus.

Die native DirectX-Ausgabe und ihre getrennten Abnahmegrenzen stehen unter
[native-overlay/README.md](native-overlay/README.md). Sie ist von den weiterhin
lesenden Datenquellen getrennt; die Hauptapp lädt keine DLL in einen Spielprozess.
Der separate Injector verwendet nur ausdrücklich angegebene Ziele und normale
Windows-APIs. Eine Zugriffsverweigerung beendet den Versuch. Wenn der
Pipe-Server mit `COMPANION_NATIVE_BRIDGE=1` läuft, liefert die lokale Pipe
echte Karten und Timer ausschließlich an die PID des aktuellen
League-Spielfensters; andere Clients erhalten einen leeren Auswahlstand.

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

Die Offline-Fixture-Diagnose (früher `tools/augment-probe/run.ps1` und
`augment_probe.exe`) ist **nicht** nach Rust portiert: das Beispiel und der
PowerShell-Wrapper wurden mit `src-tauri/` gelöscht, ihre Fixture-Labels
(`tools/augment-probe/fixtures-2026-09-23.json`) bleiben als Referenz. Die
Bilderkennung selbst lebt in `crates/companion-backend/src/augment_vision.rs`
und `augment_capture.rs` und wird dort gegen Fixtures getestet; die manuelle
Aufnahme am laufenden Spiel (`-ObserveLeague`, gelber Windows-Rahmen bewusst
sichtbar) ist bis zu einem neuen Probe-Wrapper nicht verfügbar. Die seit Build 26 verfügbare
Minimapebene verwendet den vermessenen Map12-Bezug oder eine ausdrücklich
gespeicherte Kalibrierung; `game.cfg` allein liefert kein Inhaltsrechteck.

## Abnahme und Grenzen dieses Overlay-Auftrags

Die historische [T4.1-Integrationsmatrix](docs/research/overlays/2026-10-16/tickets/T4.1.md)
(Planungsticket von 2026-10-16; die dort referenzierte JS-Testmatrix existiert
nicht mehr) ordnete Featurefälle den damals vorhandenen Tests zu; der
[VERIFY-LOG](docs/research/overlays/2026-10-16/VERIFY-LOG.md) hält die realen
Vorwellen-PASS bis T3.5 und Gate B GO ohne Produktfindings fest. Das ist weder
ein Gesamtgate dieses Endstands noch eine neue native oder Live-Abnahme.
Alle folgenden Previewdaten sind synthetisch, kein Beleg echter Erkennung.

| Feature → Vorlage (historisch, Pfade der gelöschten JS-UI) | Datenquelle / reale Previewroute | Automatischer Nachweis / verbleibende Grenze |
|---|---|---|
| Grid → Terminal-Karten | Dashboard-Vorschau (`/?preview=dashboard`), 11 Module/12 Kinder/8 Holdzeilen/11 Disclosures | `tests/preview/settings-previews.spec.js`, `tests/preview/interaction-contract.spec.js`; en/de/es/ko, Keyboard/Pointer, 1080×720 und 1568×1029. Win32-Effekte nicht bewiesen |
| Inventar → Blitz-Komposition | Live-Items×DD, Overlay-Szenario `overlay-w2-items` (nativer Preview-Lauf: `cargo run -p companion-overlay -- --preview overlay-w2-items`) | `crates/companion-overlay/tests/panel_item_diff.rs`, `crates/companion-core/tests/overlay_item_diff_view.rs` (Golden), `crates/companion-overlay/tests/scenarios.rs` (`overlay_w2_items`); kein aktuelles Teamgold |
| Wards → OP.GG | Live-Inventarrückgang 2055, Overlay-Szenario `overlay-w2-wards` | `crates/companion-overlay/tests/panel_wards.rs`, `crates/companion-overlay/tests/scenarios.rs` (`overlay_w2_wards`); keine Platzierungs-/Historiegarantie |
| Inhib → OP.GG | Riot-Events, Overlay-Szenarien `overlay-w2-inhib-sr`, `overlay-w2-inhib-aram` | `crates/companion-overlay/tests/panel_timers.rs`, `crates/companion-overlay/tests/panel_minimap_layer.rs`, `crates/companion-overlay/tests/scenarios.rs` (`overlay_w2_inhib_sr`, `overlay_w2_inhib_aram`); InhibRespawned-Auslieferung und Pixelparität offen |
| Heal → Blitz-Legacy | Sichtbare WGC-Icons, synthetisch Overlay-Szenarien `overlay-w2-relic`, `overlay-w2-relic-unknown`, `overlay-w2-relic-stale` | `crates/companion-overlay/tests/panel_minimap_layer.rs` (Heal-Golden), `crates/companion-overlay/tests/scenarios.rs` (`overlay_w2_relic`, `overlay_w2_relic_unknown`, `overlay_w2_relic_stale`); echte Aufnahme/Klassifikation, Map12-Anker und 2.5-s-Annahme live offen |
| Augments → Quellen-PR | Öffentliche Blitz-Championstatistik + sichtbare WGC/OCR, Szenarien `ingame-augment-choice` (Arena), `ingame-aram-mayhem` (Mayhem) | `crates/companion-overlay/tests/panel_augment_badges.rs`, `crates/companion-core/tests/overlay_augment_selection.rs` (Golden); 9.59%, PR-null, unbewertet ohne Badge; reale Reroll-Latenz offen |
| Loading → Design unverändert | LCU/Live, Szenarien `loadscreen`, `loading-roster`, `loading-live`, `loading-ended` | `crates/companion-overlay/tests/panel_loadscreen.rs`, `crates/companion-core/tests/loadscreen.rs` (Golden); synthetische Szenarien beweisen kein LCU-/Z-Order-/NoActivate-Timing |
| Eigene Route → Blitz-Legacy | Öffentlicher statischer GET, Overlay-Szenarien `ingame-jungle-route`, `ingame-jungle-route-red` | `crates/companion-overlay/tests/panel_jungle_route.rs`, `crates/companion-overlay/tests/scenarios.rs` (`ingame_jungle_route`, `ingame_jungle_route_red`); echte Route im Spiel offen; kein Campfortschritt. Gegnertracker (Szenario `ingame-jungler`) bleibt separat |
| Fullscreen → Fenster + Hinweis | Dashboard-Vorschau (`/?preview=dashboard`) → Overlay → Fullscreeninfo | `tests/preview/fullscreen-card.spec.js`, `crates/companion-app/tests/overlay_ssr.rs` (Fullscreen-Karte); nur explizite bestehende Proxies, kein League-Fullscreen-PASS |
| Ult → nur Planung | [proposed D-69](docs/research/overlays/2026-10-16/ult-memory-read-plan.md) | Kein Produkt, kein Command, kein Schalter, kein Memory-Read oder WGC-Ersatz in diesem Auftrag |

**Endstand-Gates:** npm-/Playwright-Ergebnisse werden im unveröffentlichten
Auftragseintrag des CHANGELOG getrennt von den Vorwellenbelegen protokolliert.
`runtime-contract.spec.js` führt beide Mockdispatcher funktional aus (Relic,
Route, Loading/Live-Shapes, Idle-Selection). Das ersetzt keinen Smoke der
**generierten** Standalone-HTMLs. Keine Snapshotregeneration durch T4.1.


**Live weiterhin offen:** WGC-Aufnahme/-Klassifikation über HUD/Fog/Colorblind,
Map12-Ankerpixel, 2.5-s-Annahme, parsebare InhibRespawned-Events, Anbieter-
Pixelparität, Win32-/Loadscreen-Timing, Augment-Reroll-Latenz und echte Route.
Historische Harness-/Custom-Befunde oben sind keine neue Auftragsevidenz.
T4.1 führt weder League-Start/-Fokus/-Input noch Memory/Injection/Bypass aus.

## Manueller Test (mit LoL, Trainingsmodus reicht)

Die folgende Nutzeranleitung ist **keine Agentfreigabe**, League zu starten oder
zu fokussieren. Die automatisierten Auftragstests verwenden synthetische Daten
ohne League; ein neuer nativer Auftragssmoke ist noch nicht erfolgt.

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
- [ ] Phase 4: Code-Signing (Auto-Update per Entscheidung D-05 nicht geplant; NSIS-Installer über `dx bundle` vorhanden)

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
