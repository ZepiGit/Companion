# Companion-Ist · Feature 2 `augments`

Stand: 2026-10-16. Ziel dieses Dokuments ist die belastbare Änderungslandkarte für ein Blitz-nahes Augments-Stats-Overlay in ARAM Mayhem und Arena, **keine Implementierung und keine erneute native Abnahme**. Pfade sind relativ zur Repository-Wurzel; Zeilen beziehen sich auf den gelesenen Arbeitsbaum. Vorgaben: `BRIEF-IST.md:1-22`, `README.md:72-84` in diesem Ordner; Produktgrenzen und Konventionen: `CLAUDE.md:9-24,90-118,155-190`.

## 1. Ist-Stand bestätigt

### 1.1 Kernbefund

- Es gibt bereits einen durchgehenden Produktpfad: Live-/LCU-Kontext → verifizierte Arena-/Mayhem-Sitzung → Windows Graphics Capture → Kartenrahmen → lokale OCR → exakte Modus-/Patch-Katalog-ID → Champion-/Modus-Basistier → `augment-selection` → drei durchklickbare Badges. Einstieg: `src-tauri/src/live_client.rs:152-160`, Sitzungsstart `src-tauri/src/augment_overlay.rs:498-582,616-746`, Capture/Erkennung `src-tauri/src/augment_overlay.rs:1194-1356`. **D-55** schreibt genau diesen Beobachtungsweg und lokale OCR statt Spielprozess-Auslesen vor; D-59 behält ihn ausdrücklich bei (`docs/DECISIONS.md:284-294,381-398`).
- Die alten Diagnosefehler „Championindex unbenutzt“, „unbekannte Variante sperrt Championdaten“ und „Arena 1740/Mayhem 3270 ohne Bewertung“ beschreiben den **Build-23-Vorstand**, nicht den heutigen Code. Heute lädt `load_sources` Champion und Modus parallel; `tier_supported` umfasst 1700/1710/1740 sowie 2400/3270. Quellenvarianten bleiben ausdrücklich `null` (`src-tauri/src/augment_overlay.rs:724-727,786-795`; `src-tauri/src/augment_provider.rs:412-419`). Gegenquelle: `docs/research/overlays/augment-companion-diagnosis.md:81-122`; dokumentierter Cutover: `docs/research/overlays/augment-implementation-validation.md:42-79`, D-63 `docs/DECISIONS.md:474-486`.
- **Heute sind es Tier-Badges, keine Prozent-Statistikplatten.** Die Produktnormalisierung liest ausschließlich `data.augments[id].tier` bzw. `stats.tier`; 1/2/3/4/5 → S/A/B/C/D. Weder Winrate noch Pickrate wird übernommen oder im `Rating` transportiert (`src-tauri/src/augment_provider.rs:329-420`; `src-tauri/src/augment_selection.rs:116-143`). Browsertests verlangen ausdrücklich keine WR-/PR-/%-Texte (`tests/preview/augment-source.spec.js:3-19,94-104`).
- Im WebView ist die Platte maximal **164 × 36 CSS-px**, zentriert **8 CSS-px innerhalb der oberen Kartenkante**; Tier 24 px, Kontext 12 px, Quelle „Blitz“ 11 px. Bei wenig Platz bleibt nur das Tier (`ui/overlay.js:755-810`; `ui/overlay.html:268-302`). Kein Augmentname, keine Beschreibung, kein Symbol, keine Winrate/Pickrate, kein Rang und kein Rerollknopf werden in diesem Badge erzeugt (`ui/overlay.js:774-810`).
- Die Auswahl-Evidenz gilt höchstens **1.200 ms**; OCR-Identitäten werden spätestens nach einer Sekunde auf stabilem Band exakt neu gelesen, Nulltreffer/Fehler erhalten 500 ms Backoff ab Versuchsschluss (`src-tauri/src/augment_selection.rs:5,340-344`; `src-tauri/src/augment_overlay.rs:1358-1453`). **Eine eigenständige feste 950-ms-Ausblendkonstante ist hier nicht vorhanden**; die Restfrist ergibt sich aus 1.200 minus Evidenz-/Transportalter (`ui/augment-selection.js:88,104-115`).
- WebView- und native Fullscreen-Ausgabe sind **nicht visuell gleich**. Die native Ausgabe verwendet dieselben Selection-Snapshots, aber eigene Breiten-/Koordinatenregeln, englisch/deutsche feste Scope-Texte, farbiges Tier, abgerundete blau-schwarze Platte und keine Quellenzeile (`native-overlay/src/model.h:160-186`; `native-overlay/src/game_hook.cpp:160-177`). Darstellungsangleichung muss beide Ausgaben ausdrücklich besitzen oder native Parität beim Fullscreen-Integrationsauftrag verankern.

### 1.2 Bestätigungsweg und Evidenzgrenze

Die Hauptstellen wurden direkt gelesen; reine Fleißsuche zu Settings, Tests, Mocks und Manifest wurde zusätzlich an `flash-scout` `IstAugments.AugmentSearch` vergeben. Dessen Bestätigung ist unten in §3/§4 integriert. Der vorhandene Graph-Bericht führt `augment-selection.test.mjs` und die Vertragsgruppe `AugmentRating`/`AugmentSelectionSnapshot`/`ChampionAugmentTiers` (`graphify-out/GRAPH_REPORT.md:155,385`); aktuelle Quelldateien sind maßgeblich.

Keine Builds, Tests, Formatter, Provider-GETs, Capture-Starts oder League-Interaktionen wurden für diese Ist-Analyse ausgeführt. Historische Prüfungen sind **Berichtsbelege**, kein Ergebnis dieses Auftrags: Build 25 bestätigt einen echten Lucian-Reroll; Build 26 zeigt Olaf B/C/A mit „For Olaf“/Blitz (`docs/research/overlays/augment-implementation-validation.md:156-199`). Derselbe Bericht trennt eigenen DXGI-Harness von nicht bestätigter League-Fullscreen-Ausgabe (`…/augment-implementation-validation.md:8-15,202-233,255-278`).

## 2. Betroffene Dateien/Funktionen, Verträge, Einstellungen und Darstellung

### 2.1 Modulkarte und Ablauf

| Station | Bestehende Verantwortung / Änderungsanker |
|---|---|
| Live-Integration | `src-tauri/src/live_client.rs:152-160` ruft `augment_overlay::on_live` mit Rohmodus, Championname, sprachunabhängigem `rawChampionName` und Kontext auf; bei Spielende `:253` → `on_game_end`. Kein neuer Detektor im Watcher erforderlich. |
| Admission | `augment_overlay.rs:482-496,498-548`: Queue entscheidet vor Rohmodus; Master + Modulopt-in + nichtleerer `sessionKey`; Wechsel beendet alte Sitzung vor asynchronem Start. `augment_selection.rs:15-22` akzeptiert Arena 1700/1710/1740 + CHERRY, Mayhem 2400/3270 + KIWI/ARAM, nicht normales ARAM. |
| Start/Identität | `augment_overlay.rs:584-614,616-746`: Champion aus `ChampMap`, LCU `GET /lol-gameflow/v1/session`, verifizierte Game-ID/Queue und weiterhin derselbe verbundene Client. `session_variant` bewahrt beobachteten Wert, widersprüchliche Quellen werden abgelehnt. Session-ID ist `<gameId>:<championId>` (`:706-716`). |
| Patch/Katalog | `augment_overlay.rs:650-669,798-828`: Livepatch zuerst, sonst LCU `GET /lol-patch/v1/game-version` mit 800-ms-Grenze, erst danach Providerpatch-Fallback. Spielpatch und Katalogpatch sind getrennt; ohne belegten Patch kein Start. Modus-/Patchkatalog englisch + Clientlocale, bei Localeabrufausfall englischer Katalog. |
| Statistiken | `augment_overlay.rs:754-930`: asynchroner generationsgebundener Refresh, kein Netzwerk im Capture-Tick; `load_sources` parallel Champion und allgemeiner Modus; `index_for_patch` verwirft falschen Katalogpatch. `TierIndex` `:105-251` und `rate` `:442-480` verbinden numerische ID, Quellenfrische, Ticket und Scope. |
| Capture | `augment_capture.rs:100-140` prüft Klasse `RiotWindowClass`, Titel und Dateipfad, nur `PROCESS_QUERY_LIMITED_INFORMATION`. `:214-272` WGC genau dieses Fenster, BGRA8, Framepool 2, Cursor aus; Borderless-Rahmenfreigabe nur mit Windows-Zustimmung (`:404-409`). Kein Desktopfallback/kein Bild-Upload im Capturevertrag (`:1-6`). |
| Observer | `augment_overlay.rs:1108-1168` eigener WinRT-/DPI-bewusster Thread; `tick` `:1194-1356` schließt Capture bei Fokusverlust, baut bei Fenster-/Geometrie-/Localewechsel neu, verarbeitet nur neues Bild und emittiert sichtbare Beobachtung. `hide` `:1170-1192` erzeugt `Obscured`, keine bestätigte Auswahl. |
| Bildanalyse | `augment_vision.rs:23-42` ROI, `CardScanner::frames` `:154-265`, `title_rect/title_scale` `:279-295`, Signatur `:297-352`, Layoutstabilität `:356-362`, exakter Katalogmatch `:416-437`. Bildfunktionen erhalten fertige Pixel und kennen keine Spielprozessdaten (`:1-3`). |
| OCR-/Identitätscache | `augment_overlay.rs:1045-1105,1358-1475`: pro Slot letztes Band, zuletzt gelesenes Band, ID, letzte exakte Verifikation, Retrydeadline. Veränderung oder Verifikationsfrist verwirft alte ID **vor** Neu-OCR; zwei stabile Bandmessungen vor Lesen. |
| Reiner State | `augment_selection.rs:304-486` Generation, monotoner Beobachtungszähler, Offer-/Ratingrevision, Visible/Hidden/Obscured/Resolved/Unknown. `:524-713` Ratingtickets und Kontext-/Frischeprüfung. Ein Quellenupdate verlängert keine Auswahlevidenz (`augment_overlay.rs:327-354`). |
| Frontend-Consumer | `ui/augment-selection.js:49-148`: Listener zuerst, Getter danach; Generation/Revision/Frische/Geometrie und Quellenvertrag validieren; Hintergrund/TTL verborgen, Angebot dabei nicht als gewählt erfinden. `sourceMatches` `:11-35` und `rating` `:129-134` erlauben nur geprüfte Tierlabels. |
| WebView-Ausgabe | `ui/overlay.js:724-900`: Ursprung/DPI, Layout, DOM, Signatur zur Vermeidung unnötiger Neubauten, Event-/Getteranschluss, Storage-/Resize-/Move-/Scaleänderungen. CSS/Layer `ui/overlay.html:264-302,341`. |
| Weitere Consumer | `ui/main.js:3404-3468` Championbasis-Liste, bis neun Zeilen; `:4971-5014` zuletzt beobachtetes Angebot im Live-Tab einschließlich verstecktem Angebot und Quellen-Details. Diese Ansichten sind keine Quelle angebotener Karten. |
| HTML-Hub separat | `src-tauri/src/mayhem.rs:15-18,168-218,325-346,361-420` lädt/persistiert allgemeine HTML-Tierlisten mit Schema 2, 24-h-Cache und 60-s-Fehlerretry. Parser `augment_tiers.rs:22-72,145-179`. Dieser Weg ist **nicht** der heutige `load_tiers`-Badgepfad (`augment_overlay.rs:786-795`). |

### 2.2 Zeitkonstanten und Sichtbarkeitsautomat

| Konstante/Regel | Wert und genaue Bedeutung | Quelle |
|---|---|---|
| Observer-Zielintervall | 250 ms / 4 Hz; Restschlaf nur wenn die Arbeit schneller war. Langsame OCR kann den Takt überschreiten; keine Zusage „250 ms p95“. | `augment_overlay.rs:31-39,1117-1168` |
| Idle / Capturefehlerretry / Startfehlerbackoff | 500 ms / 1 s / 15 s je SessionKey. | `augment_overlay.rs:33-35,550-556,1129-1163` |
| Detektor-Misses | Erst zwei aufeinanderfolgende Frames ohne drei Karten → `hide`; ein Fehlframe wird toleriert. Das ist keine feste 950-ms-Verzögerung. | `augment_overlay.rs:38-39,1296-1304` |
| Evidenz-TTL | 1.200 ms seit offener/sichtbarer/identifizierter Beobachtung; Watchdog macht `pending_hidden`, löscht sichtbare Rechtecke, behält unbekanntes offenes Angebot. | `augment_selection.rs:5,340-344,358-378,488-521` |
| Frontend-Restfrist | `min(1200,evidenceTtlMs) - freshnessAgeMs - transportAge`; zweite Frist verwendet `max(visibilityAgeMs,identityAgeMs)`. Timer nimmt frühere Deadline. | `ui/augment-selection.js:88,104-115` |
| 950 ms | Der explizite 950-ms-Timer steht in der **Hexgate-Fremdreferenz**: leere OCR-Zeilen starten die Ausblendung; die Featurematrix ordnet ihn ebenfalls Hexgate zu, nicht Companion oder Blitz. Companion hat stattdessen TTL minus Alter. **[INFERENCE: ausschließlich Rechenbeispiel]** Bei 250 ms altem Snapshot und 0 ms zusätzlichem Transport bleiben 1.200 − 250 = 950 ms. Keine eigene Companion-Konstante/garantierte Pick-Ausblendzeit daraus ableiten. | `docs/research/overlays/hexgate.md:63`, `docs/research/overlays/feature-matrix.md:99`; Companion-Rechenweg `ui/augment-selection.js:104-105`, `augment_selection.rs:5` |
| Namenscache | Stabiles Band, dann exakte OCR; Verifikation spätestens nach 1 s. Signatur 16 × 4 Helligkeitszellen; mittlere Differenz strikt >10 gilt als geändert. | `augment_overlay.rs:1368-1412`; `augment_vision.rs:297-352` |
| Null/Fehlerbackoff | 500 ms **ab OCR-Abschluss**, alter ID-Wert wird nicht weiter verwendet; echter Bandwechsel darf Retry neu freigeben. | `augment_overlay.rs:1395-1451` |
| OCR-Warten | Lokaler Versuch nach >3 s abbrechen; alle 5 ms auf Opt-out prüfen. Drei Karten werden sequenziell gelesen. | `augment_capture.rs:520-542`; `augment_overlay.rs:1372-1453` |
| Frame-Watchdog | Nach ≥3 s ohne neues WGC-Bild Fehler → Drop/Neustartpfad; derselbe Pixelpuffer wird ohne frisches Bild nicht als neue Evidenz verarbeitet. | `augment_overlay.rs:953-965,1267-1277`; `augment_capture.rs:281-305` |
| Provider-Refresh | Frühestens 60 s nach Abschluss des vorigen Refresh, maximal ein In-flight pro aktiver Sitzung. HTTP-Cache kann trotzdem 1 h gültige Daten wiedergeben. | `augment_overlay.rs:36-37,72-84,754-784`; `augment_provider.rs:14,87-111` |
| Quellenfrische | Abruf-TTL ≤3.600 s; Quellenzeit <172.800 s alt; Zukunft abgelehnt. 12-s-HTTP-Timeout, 4-MB-Body, 32 Cachekontexte, 2 Netzwerk-Futures parallel. | `augment_provider.rs:11-15,87-128,145-154,238-258,350-356,443-497` |
| Katalog / Hub | Katalog HTTP 10 s, Cache nach Modus/Patch/Locale, ab 24 Einträgen geleert; HTML-Hub 24 h, Retry 60 s, HTTP 20 s. | `augment_catalog.rs:69-131,164-173`; `mayhem.rs:15-18,168-218,348-358` |

Zustandsübergänge des tatsächlich verdrahteten Capturepfads:

| Auslöser | Ergebnis |
|---|---|
| Neue gültige Partie/Champion | `begin_session`, neue Generation; vorherige Tickets/Angebote entwertet. `augment_selection.rs:304-335`. |
| Drei valide Kartenrechtecke | `Visible` → `pending_visible`; erstmalig neue `offerId`, bei Identitätswechsel höhere `offerRevision`; unveränderte Karten können Frische fortlaufend erneuern. `augment_selection.rs:395-451`. |
| Neue/gererollte ID | Alte Slotbewertung nur bei gleicher Identität und ≥0,99 Confidence erhalten; altes Ratingticket ungültig. `augment_selection.rs:431-448,542-636`. |
| Fokusverlust, Capturefehler, zwei Detektormisses | `Obscured` → `pending_hidden`, keine Geometrie, keine Behauptung „Spieler hat gewählt“. `augment_overlay.rs:1170-1192,1220-1236,1296-1304`; `augment_selection.rs:358-370,470-473`. |
| Kein Transport / kein neues Bild | Frontenddeadline oder Backendwatchdog verbirgt; spätes Rating erzeugt keine neue Sichtbarkeit. `ui/augment-selection.js:59-70,104-115`; `augment_overlay.rs:343-354`. |
| Neuer sichtbarer Beleg nach Verdeckung | Offenes Angebot bleibt möglich; Geometrie/ID müssen neu beobachtet sein. `augment_selection.rs:395-451`; Test `:826-854`. |
| Modul/Master aus oder Spielende | Stop, Cancel-Flag, Sessionende, neue Generation, Snapshot; Capture-/OCR-Resultate werden verworfen. `augment_overlay.rs:375-387,938-950,748-752`; `main.rs:121-138`. |

`Evidence::Resolved` und bestätigtes `Hidden{unchanged_options:true}` existieren im reinen State (`augment_selection.rs:234-254,452-481`), **werden aber vom oben gelesenen Produkt-`tick`/`hide` nicht als Pick-Signal erzeugt** (`augment_overlay.rs:1170-1356`). Sichtbares Verschwinden nach Pick ist damit heute keine zuverlässige Auswahlbestätigung für weitere Spiellogik. Die getrennten EOG-`augment-picks` sind keine Auswahlliste (dokumentiert `README.md:272`).

### 2.3 Geometrie und Platzierung

1. `WindowGeometry.frame` ist der physische DWM-Rahmen, `.client` der Clientbereich in Bildschirmkoordinaten (`augment_capture.rs:143-189`). ROI: `x = client.x-frame.x + floor(client.width/5)`, `y = client.y-frame.y + floor(0,12*client.height)`, `width=floor(0,60*client.width)`, `height=floor(0,58*client.height)` (`augment_vision.rs:23-42`). Negative Monitorursprünge sind zulässig, außerhalb des Frames liegender Client nicht.
2. `CardScanner::frames` verlangt genau drei nicht überlappende, ähnlich ausgerichtete Rahmen mit positiven, ungefähr gleichen Abständen. Rahmenhöhe 30–75 % der Clienthöhe, Breite/Höhe 0,40–0,85; Ausrichtungstoleranzen relativ zur mittleren Karte (`augment_vision.rs:212-263`). Keine drei fest eingebrannten Bildschirmrechtecke.
3. OCR-Titelband liegt bei x+5 %, y+38 %, Breite90 %, Höhe24 % der Karte; Vergrößerung 3× bei Bandhöhe<100, sonst2× (`augment_vision.rs:279-295`). `match_card` normalisiert Kleinschreibung/Whitespace, akzeptiert auch zwei zusammengehörige OCR-Zeilen, aber kein Fuzzy-Matching und keine mehrdeutige ID (`:76-81,416-437`).
4. `choice` addiert ROI-Offset und subtrahiert Client-gegen-Frame-Offset. `cardRectPx` ist danach **Client-Capturepixel**, nicht ROI- oder Bildschirmkoordinate. `Geometry.captureWidthPx/HeightPx` sind Clientabmessungen, `gameClientRectPx` enthält absoluten Clientursprung, `coordinateSpace="capture_px"`, DPI-Metadatum `scaleMilli` (`augment_overlay.rs:1477-1533`).
5. Frontendanker: `left = (client.x + (card.x+card.width/2)*client.width/captureWidth - overlayOrigin.x)/overlayScale`; `top` entsprechend mit `card.y` (`ui/augment-selection.js:40-47`). `refreshOverlayOrigin` nimmt `innerPosition` und `devicePixelRatio || scaleFactor`, nicht Hauptfensterzoom (`ui/overlay.js:735-752`).
6. Layout: seitlicher Innenabstand und Viewportrand jeweils8 CSS-px, top=Anker+8, unten8. Wenn sichtbare Kartenbreite<44 oder verfügbare Höhe<36: kein Badge. Bei Breite<112 kompakt max56, sonst max164; immer36 hoch; horizontale Zentrierung wird auf sichtbare Karte/Viewport geklemmt (`ui/overlay.js:755-771`). Keine Minimap-/HUD-Scale-Annahme.
7. Ursprung wird bei Resize/Visibility/Move/Scale und Move-Modus aktualisiert, nicht mehr mit zwei Window-IPCs je 4-Hz-Snapshot (`ui/overlay.js:844-900`). Identische Geometrie/Tier/Scope/Champion baut Badge-DOM nicht erneut (`:822-839`).

### 2.4 Datenmodell und Provider-Endpunkte

**Begriffe nicht vermischen:** Quellmetadaten sind `metadataSchema:3`, Selection-Transport ist `schemaVersion:1`; ein Typ/Feld `SourceSchema` ist im gelesenen Badgevertrag nicht definiert (`augment_provider.rs:412`; `augment_selection.rs:194-225`; `ui/tauri-types.d.ts:280-328,388-432`). HTML-Hub führt weiterhin `metadataSchema:2` (`mayhem.rs:400-409`).

| Quelle | Exakter Produktendpunkt / Nutzung |
|---|---|
| Arena Champion | `https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_champion?champion_id=<id>` |
| Mayhem Champion | gleiche Basis + `aram_mayhem_champion?champion_id=<id>` |
| Arena/Mayhem allgemein | gleiche Basis + `arena_augments` bzw. `aram_mayhem_augments` |
| Modus-/Patch-/Sprachkatalog | `https://utils.iesdev.com/static/json/lol/arena/<patch>/augments_<locale>` bzw. **`mayham`** statt `mayhem` |
| Getrennter historischer Katalog | `https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/<folder>/v1/cherry-augments.json`; nicht für heutige Modus-ID-Grenzen verwenden. |
| Getrennter HTML-Hub | `https://blitz.gg/lol/arena-augments`, `https://blitz.gg/lol/aram-mayhem-augments`. |

Endpunktbelege: `augment_provider.rs:46-71`; `augment_catalog.rs:69-95,178-215`; `mayhem.rs:15-16`. Providerabruf verlangt nach Redirect exakt dieselbe URL, passende `meta.game/query`, konsistenten Patch, richtige Championzeile und gültige numerische IDs; join nur gegen Katalog desselben Modus/Patches (`augment_provider.rs:342-420,443-497`).

**Envelope** (`augment_provider.rs:412-419`):

- `source="blitz.gg"`, `sourceUrl`, `mode`, `metadataSchema=3`, `sourcePopulation="champion-mode"|"mode"`, `scope="champion-base-only"|"mode"`, `applicability="base-only"`.
- `championId/championName/slug` bei Champion, sonst null; `modeVariant=null`, `sourceVariant=null`, `region=null`; unbekannte Spieler-Variante wird nicht zu `standard` erklärt.
- `sourcePatch`, `sourceGeneratedAtUnixSeconds`, `retrievedAtUnixSeconds`, `evaluatedAtUnixSeconds`, `sourceMaxAgeSeconds`, `ttlSeconds`, `dataVersion`, `coverage="published-subset"`, `status="available"`.
- `augments:[{id,tier}]`; nach Katalogjoin zusätzlich `name`. **Keine WR/PR/Games-/Rangfelder.** Doppelte numerische Identität → Tier null; ungültiger Quellenwert bleibt explizit unbewertet (`augment_provider.rs:368-407,480-497`).

**Auswahl-Snapshot** (`augment_selection.rs:194-225`): Sitzungs-/Angebotsgeneration und Revisionen; `matchSessionId/offerId`, Modus/Queue/Variante/Champion/Patch, Phase/Sichtbarkeit, Beobachtungssequenz und drei Alter plus TTL, Foreground/Minimized, Geometrie, Choices, `uncertaintyReason`.

**Choice** (`augment_selection.rs:82-97`; Adapter `augment_overlay.rs:1484-1516`): `slot`, stringifizierte numerische ID als `key` oder leer, `rawSourceKey=null`, `localizedName` oder „–“, `rarity=null`, `actionKind=unknown`, `currentLevel/offeredLevel=null`, `cardRectPx`, Confidence1 oder0, nullable `rating`. Der Name allein belegt kein Neuangebot/Upgrade/Ersetzen/Level.

**Rating** (`augment_selection.rs:116-143`; Konstruktion `augment_overlay.rs:179-212`): Status `loading|available|unavailable|stale`, `label`, Skala als `S/A/B/C/D`, `provider`, `championId`, `mode`, `scope="champion"|"mode"` plus vollständige Provenienz/Frischefelder. Kein eigener numerischer Score und keine Win-/Pickrate.

Championtier hat Vorrang; allgemeines Tier nur bei tatsächlich **fehlender** Champion-ID. Existiert Champion-ID mit null/mehrdeutigem Tier, bleibt sie gesperrt (`augment_overlay.rs:105-111,213-242`). Ratingticket bindet Session/Generation/Champion/Modus/Queue/Patch/Variante/Offer/OfferRevision (`augment_selection.rs:256-268,524-638`). Unterschiedlicher Provider oder unterschiedliche Skala innerhalb eines Angebots werden abgelehnt (`:670-684`; `ui/augment-selection.js:129-134`). Erweiterte Statfelder dürfen daher nicht nur im Renderer „dazuerfunden“ werden.

**Vorhandene Typdoku-Abweichung:** `AugmentTierEntry` fordert `icon/description/topChampions/provider/scope` (`ui/tauri-types.d.ts:331-340`), der neue JSON-Provider erzeugt `{id,tier,name}` (`augment_provider.rs:406-419,485-492`). `ModeAugmentSource` ist Schema2, `AugmentRating` Schema3 (`ui/tauri-types.d.ts:280-302,353-369`). Ein Vertrags-Ticket muss diese Populationen sauber halten, nicht Schema2 zum Badgefallback umetikettieren.

### 2.5 Events und Commands

| Schnittstelle | Payload / Richtung / Registrierung |
|---|---|
| `augment-selection` | Backend→Frontend vollständiger `Snapshot` (siehe oben), z.B. Start, Beobachtung, Verbergen, Ratingrefresh, Stop. Name `augment_overlay.rs:30`, Emits `:580,740,781,1190,1353`; Masterstop zusätzlich `main.rs:136-138`. Consumer Overlay `ui/overlay.js:867-870`, Live `ui/main.js:4971-4975`. |
| `get_augment_selection_snapshot` | Ohne Argumente → aktueller JSON-Snapshot, Watchdog beim Lesen. Command `augment_overlay.rs:931-934`, registriert `main.rs:451`, Typ `ui/tauri-types.d.ts:522`. Listener wird vor Hydration registriert (`ui/augment-selection.js:117-127`). |
| `set_augment_overlay_enabled` | `{enabled:boolean}` → void; RAM-Opt-inspiegel, Aus beendet Sitzung/emittiert Stop. `augment_overlay.rs:936-950`, `main.rs:452`, Typ `ui/tauri-types.d.ts:523`. Persistiert **nicht** eigenständig Settings. |
| `fetch_champion_augment_tiers` | `{championId,mode,modeVariant?}` → Schema3-Envelope oder Fehler. `augment_provider.rs:511-539`, `main.rs:450`, Typ `ui/tauri-types.d.ts:521`. `modeVariant` bleibt Beobachtung, kein Quellenfilter (`augment_provider.rs:25-44`). |
| `mayhem-tiers` | Preload-Notification `{ready,cached,status:{aram,arena},error}` (`mayhem.rs:333-346`). **Achtung bestehende Doku-/Typabweichung:** README/Typ behaupten vollen Poolsnapshot (`README.md:269`; `ui/tauri-types.d.ts:617`). Frontend behandelt Event als Invalidierung und ruft Getter (`ui/main.js:6560-6562`). |
| `get_mayhem_tiers` | Voller separater HTML-Hubcache `{updated,aramUpdated,arenaUpdated,aram,arena,metadata,status}` oder Fehler, `mayhem.rs:28-36,146-155,325-331`; registriert `main.rs:480`. |
| `overlay-control` | Master `{enabled,revision}`; Aus beendet Augments und invalidiert nativen Transport, Modulpräferenz bleibt. `state.rs:276-292`, `main.rs:111-138`; Overlay-Consumer `ui/overlay.js:875-892`. |
| Native Pipe | Bestehender Snapshot als `augmentSelection` im protokollierten Packet, kein zweites Auswahl-Event. Nur passender League-PID-Peer erhält Liveauswahl; sonst Idle (`native_overlay_bridge.rs:462-505,531-545,574-600`). |

### 2.6 Settings, Persistenz, i18n

- Schalter ist `#mayhem-toggle`, `role=switch`, Beschriftung `overlay.panel.mayhem` („Augmente“), statische illustrierende Drei-Karten-Vorschau und `#mayhem-status` (`ui/index.html:908-928`; Übersetzung `ui/i18n.js:650`).
- Persistenz ausschließlich stabiler **AppStorage/SQLite-Key `mayhemTier_v1`**, `"1"` an, ansonsten aus (`ui/shared.js:1004-1011`). Hauptfenster liest beim Boot, ruft Command und schreibt bei Change (`ui/main.js:6540-6558`). Storage bootet Skripte nach Init (`ui/storage.js:1-12`).
- Backend hat dafür eigenes `AugmentOverlay.enabled:AtomicBool` default false, **kein Augmentfeld in `AppState`/`settings::OverlayPos`** (`augment_overlay.rs:260-289`; `settings.rs:13-47`; `state.rs:156-160`). Dort liegt nur die gemeinsame Masterfreigabe `OverlayPos.overlays_enabled` / `AppState.overlay_control` (`settings.rs:21-22,40`; `state.rs:276-292`). Keine zweite unabhängige Persistenz hinzufügen.
- Badges sind keine frei bewegbaren `OVERLAY_PANELS`: eigenes Kartenlayout, nicht Tab/Hold-gated; Move-Modus blendet sie aus (`ui/overlay.js:46-47,151-158,813-818`; Kommentar `ui/overlay.html:264-267`). `overlayPanelPos_v1` und allgemeiner Deckkraftregler `overlayOpacity_v1` steuern ihre Kartengeometrie bzw. Badgefläche nicht (`ui/overlay.js:32-48`; `.aug-badge` nutzt eigene Fläche `ui/overlay.html:277-283`).
- Zu pflegende vorhandene Keys: `overlay.augments.badgeChampion`, `.badgeForChampion` (`{champion}`), `.badgeGeneral`, `.badgeUnrated`, `.baseTierShort`, `.championTierShort`, `.modeTierShort`, `.baseTier`, `live.augments.offer`, `.hidden`, `.picked`, `overlay.panel.mayhem`, `settings.preview.augments`, `settings.preview.augment`, `mayhem.status.*` (`ui/i18n.js:142-154,218-224,591,650`; UI-Aufruf `ui/overlay.js:795-807`, `ui/main.js:4994-5014,6551`). Sämtliche neuen sichtbaren Texte in **en/de/es/ko**; fr ist der vorhandene Easter-Egg-Modus, keine normale fünfte Übersetzungspflicht (`CLAUDE.md:184-186`).
- Bestehender toter/alter Text `settings.mayhemDesc` beschreibt noch allgemeine Liste/Klick im Live-Tab (`ui/i18n.js:612-613`); der aktuelle Schalter nutzt ihn nicht (`ui/index.html:909`). Bei UI-Cutover nur wirklich obsoleten, nach Callsiteprüfung ungenutzten Text entfernen, nicht Katalog-/Hubtexte pauschal löschen.

### 2.7 Was zeigt ein Badge heute genau?

**WebView:**

| Eigenschaft | Ist und Quelle |
|---|---|
| Inhalt | Groß S/A/B/C/D oder typografisches „–“. Darunter/seitlich zweizeilig Kontext „For <Champion>“ / „Champion“ / „General“; bei Unrated nur „Unrated“. Bewertete Karte bekommt Quelle „Blitz“. Deutsche Texte „Für <Champion>“, „Allgemein“, „Ohne Bewertung“. `ui/overlay.js:774-810`; `ui/i18n.js:145-148`. |
| Layout | Flex horizontal, gap7, padding3px6px, 36px hoch, Tier28×28 mit24px/800, Kontext12px/600/14px Zeile, Quelle11px/12px, Ellipsis. Kompakt zeigt nur Tier. `ui/overlay.html:268-302`. |
| Rahmen/Fläche | Eckige Platte ohne Badge-Radius, 1px `--line-strong`, links2px `--aug-tone`; Fläche `color-mix(--card 96%,transparent)`, Text `--text`, Quelle `--muted`. Nur linker Akzent ist tierabhängig, Tiertext selbst `--text`. `ui/overlay.html:268-300`. |
| Farben, tatsächlich geladene Basis | `overlay.html:1-9` lädt tokens/themes, **kein terminal.css** und am `<html>` kein `data-theme`. `theme.js:1-8` setzt das feste Theme nicht nachträglich. Somit aus dem statischen WebViewpfad: Fläche `--card=#16161f`, Text `#ededf2`, Quelle `#a0a0b0`, Rahmen `#34343f`; Arena-Akzent S `#9a6cff`, A `#6e7bff`, B `#3fcf8e`, C `#a0a0b0`, D `#6c6c7c` (`ui/tokens.css:22,39,42-43,89-90`). Mayhem links S `#ffce47`, A `#2bc96e`, B `#3b9bf0`, C `#ff9a3c`, D `#ef5b52` (`:204-208`). **Keine Behauptung einer aktuell gemessenen Screenshotfarbe.** Die Terminaldefinition ist separat `themes.css:7-10` und die zweifarbige Tierpalette `terminal.css:7-22`; diese nicht ungeprüft als Overlay-Ist zitieren. |
| Interaktion | Gesamte Ebene und Kinder `pointer-events:none`, Layer `aria-hidden=true`; keine Buttons/Links/Inputs. Sofortiges hidden/DOM-Leeren bei ungültiger Sichtbarkeit; keine Badge-eigene Fadeanimation in CSS/JS. `ui/overlay.html:266-267,341`; `ui/overlay.js:813-839`. |

**Native Fullscreen-Consumer (zusätzliche Konfliktfläche):** `native-overlay/src/model.h:160-186` berechnet maximale Breite164 physische Backbufferpixel, 36 hoch, top=Karten-y skaliert+8, Mindestbreite>24; kein WebView-Compact-/Viewportclamp. Erzeugt `tier` oder ASCII `-` plus `Champion`/`Allgemein`/`Ohne Daten`, **ohne Championname/Blitzzeile**. `game_hook.cpp:160-177` zeichnet Radius8, Fläche RGBA(12,20,32,238), Rahmen(83,104,128,230), Tier24px farbig S(243,184,89), A(165,139,250), B(80,183,242), C(98,195,153), sonst(169,180,194); Scopetext(222,230,239). Sourceguard prüft ebenfalls Schema3/Frische/Champion/Patch (`model.h:86-110`) und eigene TTL/Geometrie (`:197-241`). Nicht durch Änderung von `overlay.html` behoben.

## 3. Tests, Manifest, Fixtures und Mocks

Die folgende Tabelle benennt **vorhandene Testverträge**, nicht ausgeführte Ergebnisse.

| Datei / Bereich | Relevanter Bestand und Konsequenz einer Angleichung |
|---|---|
| `ui/tests/augment-selection.test.mjs:19-26,28-155,156-284,285-305` | Generation/Master-Aus/An, Variante/Population, Scope, Reroll, Identität, Capture/DPI, drei Clickthrough-Badges, TTL/Alt-Tab/Hydration. Erwartet heutige Label/DOMstruktur; Vertragserweiterung beidseitig ergänzen, keine Frische-/Identitätstests entfernen. |
| `ui/tests/augment-badge-layout.test.mjs:9-15,28-67` | Extrahiert echte Funktionen **per Markerstrings** aus `overlay.js`; max164×36, top+8, negative Ursprünge, DPI einmal, Compact/Clipping. Modul-Auslagerung bricht Extraktionspfad und muss Tests auf neues Modul umstellen. |
| `ui/tests/augment-source.test.mjs:9-68,71-126` | Schema3-Quelle/URL/Champion/Variante/Patch/Zeit, keine erfundene Tierstufe, echter Live-Renderer aus `main.js` extrahiert; Kontextwechsel unter verspätetem Fetch. Bei zusätzlichen Statfeldern exakte Null-/Einheiten-/Quellen-Tests ergänzen. |
| `tests/preview/augment-source.spec.js:3-38,40-92,94-104` | S/B/A + Blitz + Champion/General, fehlende Population/falscher Patch/null Tier → Unrated; drei Viewport/DPIkombinationen (1080×720@1,1568×1029@1,5,1920×1080@2), Schrift24, Höhe36, Maxbreite164, Kartenrand8, Ellipsis/Clickthrough, Live-Championliste. Explizite Keine-WR/PR/%-Assertions wären bei belegter Arena-Pickrate bewusst zu ersetzen, nicht still zu löschen. |
| `tests/preview/overlay-control.spec.js:11-54` | Masteraus verbirgt Badges, Modulpräferenz bleibt, alte Generation kommt nicht zurück; wichtig bei Integrationsänderung. |
| `tests/preview/settings-previews.spec.js:106-123` | Tastaturtoggle schreibt `mayhemTier_v1`, illustrierende SVG-Badges; Caption/Sprachtests. Neue Einstellungsdarstellung beim Overlay-Tab-Integrationsauftrag nachziehen. |
| `tests/preview/interaction-manifest.js:29` | `overlay-settings` enthält `#mayhem-toggle` neben gemeinsamen Overlaycontrols, erwartete Anzahl24. Badge ist passiv und erhält nicht künstlich einen interaktiven Manifest-Eintrag. Neue echte Settingscontrols zentral klassifizieren. |
| `augment_overlay.rs:1592-1782` | Echter ähnlich signierter Reroll, transienter Nulltreffer, Fehler entwertet ID, 500-ms-Retry ab langsamem Abschluss. Bewahren. |
| `augment_overlay.rs:1784-1959,1982-2187` | Framewatchdog, Startup-Patch/LCU-Version, Generation/Capture-Neuaufbau, abgebrochener Start, 60-s-Refresh, Stop/alte Generation/abgelaufene Evidenz, OCR-Opt-out. |
| `augment_overlay.rs:2236-2450,2541-2600` | Echte Jinx-S-vs-allgemein-A-Regressionsdaten, 1740/3270, Championvorrang, null/duplizierte ID, Patch/Schema/Variante, Karten-ID und Reroll. |
| `augment_selection.rs:724-1115` | Reiner Zustandsautomat: Alt-Tab/TTL, versteckte/erneut geöffnete Auswahl, viele Offers/Upgrades, alte Tickets/Generation/Clock, keine Quellenauffrischung durch Rating. |
| `augment_provider.rs:558-846` | Bounded Cache/TTL/Single-flight, Kontext/URLs/JSON/ID/UTC, null/dupliziert, keine Winrate im Normalisat; Live-Netztests `:596-616` explizit `#[ignore]`, separat. |
| `augment_catalog.rs:227-275`, `augment_vision.rs:459-719`, `augment_capture.rs:546-568` | Arena-IDs>1000, Katalog-IDgleichheit/Locale, ROI/negative Ursprünge/Stride/Karten-/Titel-/Match-/Hoverregeln, OCR-Cancel. |
| `augment_tiers.rs:613-793`, `mayhem.rs:457-568` | Separater HTMLparser/Hub: keine geborgten Tiers, Klartextbeschreibungen/Topchampions, Cache/Teilausfall. Nicht als Badge-JSONtests ausgeben. |
| `native-overlay/tests/model_tests.cpp:22-40,71-121` | Native164×36/y+8, 1.200ms + Transportalter, keine Verlängerung durch gleiche Beobachtung, Generation/Source/Scope/Geometrie; native Modell-/Renderparität separat ergänzen. |

### Fixtures / Same-shape

- `tools/preview/fixtures.js:74-143`: `augmentSelectionSnapshot(revision,stage,mode,generation)`, konstante1920×1080, drei Karten323×530 bei y180; Rating-Schema3; Zustände visible/unknown/reroll/hidden/reopened/resolved/late/upgrade/alt-tab. `resolved` ist hier **explizite Testsimulation**, kein Beleg eines produktiven Pick-Signals. Szenarien `ingame-aram-mayhem` und `ingame-augment-choice` (`:598-610`), Export `:1078-1080`.
- `tools/preview/mock-bootstrap.js:218,583-606`: Opt-in für Augmentszenarien gesetzt; Getter aus Szenario oder Idle, Setter noop im Browser, Championcommand liefert deterministische Schema3daten. Form/Nullbarkeit neuer Felder hier exakt mit Produktvertrag mitziehen.
- `tools/standalone/backend.js:71,401-402,418-420`: Opt-inseed vorhanden, Snapshot nur Idle, Championquelle bewusst null/unavailable; **keine echte Karten-/Quellenprobe**. Same-shape heißt fehlende Daten ehrlich repräsentieren, nicht Fake-Stats hinzufügen. Für neue Felder/Commands auch diese Ausgabe bewusst berücksichtigen.
- `src-tauri/src/fixtures/blitz-json-regressions.json`, verwendet durch `augment_provider.rs:742-782`, `augment_overlay.rs:2236-2266`, `augment_catalog.rs:227-251`: öffentliche Regression Jinx Champion S gegen Modus A und expliziter Arena-Moduskatalog >1000.
- `tools/augment-probe/fixtures-2026-09-23.json:1-52`: sechs vorhandene echte Bildfälle, Rerolls/Hover/Itemkarten/Mayhem. Reproducer `tools/augment-probe/check-fixtures.mjs`; historische Offlineergebnisse stehen `docs/research/overlays/augment-companion-diagnosis.md:133-170` und `augment-implementation-validation.md:75-79`. Bilder liegen extern; kein neu erfundener Screenshot im Repo.
- Native Modelltests lesen `valid-snapshot.json` (`native-overlay/tests/model_tests.cpp:15`); bei erweitertem Vertrag auch native Fixturepfad aktualisieren, nicht JSON nur im Browser ergänzen.

## 4. Gemeinsam genutzte Dateien / Konfliktliste

**Vorschlag: ein Integrationsbesitzer für folgende gemeinsamen Stellen; featureeigene Daten-/Layoutarbeit getrennt halten.** „Bedingt“ bedeutet keine automatische Erweiterung des Auftrags.

| Gemeinsame Datei | Genaue Berührungsfläche bei Darstellungs-/Datenangleichung |
|---|---|
| `ui/overlay.js` | `refreshOverlayOrigin/augmentBadgeLayout/augmentBadge/renderAugmentBadges` und Bindings `:724-900`; Geometrieorigin wird auch von Minimap/Jungle verwendet (`:748-750`). Nur Augmentteil auslagern, gemeinsame Originquelle nicht duplizieren. |
| `ui/overlay.html` | Augment-CSS `:264-302`, Layer `:341`, ggf. Stylesheetimport `:6-8`. Keine Timer-/Itemdiffregeln im selben Integrationsdiff anfassen. |
| `ui/main.js` | Livebasisliste `:3404-3468`, Selectionconsumer `:4971-5014`, Settings-/Capturemirror `:6540-6572`. Providerfeldänderung betrifft Live-Ratingguard mit; bloßes Badgestyling braucht Liste nicht neu gestalten. |
| `ui/index.html` | Augmentswitch und SVG/Caption `:908-928`; Abstimmung mit Feature `overlay-tab`, kein konkurrierender Umbau des gesamten Grids. |
| `ui/i18n.js` | bestehende Augmenttexte `:142-154,214-224`, Preview `:591`, Panelname `:650`; en/de/es/ko gemeinsam. Neue PRtexte nur nach Quellen-/Produktauswahl. |
| `ui/tauri-types.d.ts` | Rating/Champion/Entry `:280-340`, Selection `:388-432`, Commands `:521-523`, Events `:616-617`. Pflicht bei neuem Datenfeld; bestehende Schema2/3-Trennung erhalten. |
| `ui/storage.js` | Nur bei neuem Renderer-Modul: Overlay-ENTRYPOINTS `:11`, ggf. Main `:10`. Kein neuer Bootloader/ES-Modulpfad. |
| `ui/shared.js` | Bestehendes Opt-in `:1004-1011` erhalten; Änderung nur wenn zusätzliche fachlich beschlossene Präferenz benötigt wird. Kein Keyrename. |
| `src-tauri/src/main.rs` | Bestehende Registrierung `:450-452`, Managed State `:425-427`, Observerstart `:562-565`, Masterstop `:121-138`. **Für reine Darstellung und neue nullable Ratingfelder keine neuen Commands erforderlich**; nur neue tatsächlich nötige Schnittstelle dort zentral ergänzen. |
| `src-tauri/src/live_client.rs` | `:152-160` bleibt vorhandener Kontextadapter; keine neue Datenquelle für Pickrate. Nur bei geändertem Aufnahme-/Kontextvertrag berühren. |
| `src-tauri/src/state.rs`, `settings.rs` | Masterlaufzeit `state.rs:156-160,276-292`, Persistenz `settings.rs:13-47`. Kein Augment-Innenzustand hierher verschieben, kein zusätzliches Settingsfeld für bereits persistierten `mayhemTier_v1`-Schalter. |
| `src-tauri/src/native_overlay_bridge.rs` | Typed Snapshotpacket `:462-505`, Peer-/Snapshotread `:531-600`; neue Felder serialisieren im Snapshot automatisch, aber Protokoll-/Fullscreengates beim Fullscreenbesitzer halten. |
| `native-overlay/src/model.h`, `game_hook.cpp` | Augmentvalidierung/layout `model.h:86-110,160-241`; Badgefarben/Textzeichnen `game_hook.cpp:160-177`. Gemeinsame Ausgabefläche mit Fullscreen; nicht unabhängig von dessen Vertrag/Abnahme ändern. |
| `tests/preview/interaction-manifest.js` | Nur bei geänderten Controls `:29`; passiver Badge bleibt passiv. |
| `tools/preview/fixtures.js`, `mock-bootstrap.js`, `tools/standalone/backend.js` | oben §3 exakte Snapshot-/Provider-/Seedanker. Ein Integrationsdiff für beidseitigen Feldvertrag. |
| `README.md`, `CHANGELOG.md` | Events/Commands `README.md:269-272,407-409`, Capturebeschreibung `:453-469`; nach Produktänderung Changelog gemäß `CLAUDE.md:80-84`. In diesem Read-only-Auftrag unverändert. |

**Modularisierbarkeit:** `ui/augment-selection.js` ist schon der eigene unveränderte Zustands-/Sourceconsumer. Der Badge-DOM-/Layoutteil `overlay.js:755-839` lässt sich in ein klassisches globales Featuremodul auslagern, das `snapshot`, gültiges `rating`, Origin, Viewport und Übersetzer bekommt; bestehende Origin-/Master-/Storagebindungen bleiben beim einen Integrator (`storage.js:9-12`; `CLAUDE.md:155-163`). Das ist eine **Ticketoption**, kein bereits vorhandenes Modul. Der Backendpfad ist bereits sauber auf Capture/Vision/Selection/Provider/Katalog getrennt; kein zweiter Detektor und kein neuer Mega-AppState nötig (`augment_overlay.rs:15-22`; `augment_selection.rs:1-2`).

## 5. Clean Cutover: was wegfällt, was bleiben muss

### Darstellungsangleichung

- Wird die bisherige Platte ersetzt, müssen `augmentBadgeLayout/augmentBadge`, die `.aug-badge*`-Regeln und ihre konkreten 164×36/top+8-Tests **gemeinsam** umgestellt werden, nicht neue Platte über alter weiterzeichnen (`ui/overlay.js:755-810`; `overlay.html:268-302`; `ui/tests/augment-badge-layout.test.mjs:28-67`).
- Weder das alte separate Ingame-Augmentlistenpanel noch ein zweiter Provider-/Bilddetektor wird wieder eingeführt; D-59/D-63 verlangen beobachtete Karten und Quellenkontext (`docs/DECISIONS.md:381-398,474-486`). Liveangebot und HTML-Hub sind weiterhin eigenständige Ansichten und werden bei bloßer Badgeänderung nicht gelöscht (`ui/main.js:3404-3468,4971-5014`; `mayhem.rs:325-346`).
- Der Schalter `mayhemTier_v1`, Master-Aus/An, Session-/Offer-Tickets, genaue IDzuordnung, OCR-Rerollnachprüfung, Nullable-/Unrateddarstellung, Clickthrough und kein Fokusdiebstahl bleiben erhalten (`ui/shared.js:1004-1011`; `augment_overlay.rs:327-387,1358-1453`; `augment_selection.rs:524-713`).

### Datenangleichung

- Falls die finale Blitzspec für Arena Pickrate fordert, reicht UI/CSS nicht: `augment_provider::envelope` → `TierIndex` → `Rating` → `AugmentSelection` → WebView/native Modell → Mocks/Typen/Tests müssen denselben belegten nullable Feldervertrag übernehmen (`augment_provider.rs:342-420`; `augment_overlay.rs:179-212`; `augment_selection.rs:116-143`; `ui/augment-selection.js:11-35`; `native-overlay/src/model.h:86-110`).
- Kein künstliches WR-/PR-Feld aus Championgesamtraten/Items/stage/top_champion gewinnen. Der jetzige Provider schließt diese Modelle ausdrücklich aus (`augment_provider.rs:340-341`); bestehender HTMLparser enthält ebenfalls keine WR/PR (`augment_tiers.rs:20-21,659-672`).
- Provenienzprüfung und getrennte Champion-/Moduspopulation nicht aus Bequemlichkeit entfernen. Eine fehlende allgemeine Pickrate wäre unbekannt/null, keine 0-Prozent-Schätzung; konkrete zukünftige Feldnamen/Einheiten legt erst das Quellen-/Datenticket fest.
- Die alte globale ID<1000/>=1000-Modustrennung darf nicht in die Runtime zurückkehren (`augment_vision.rs:365-374`; `augment_catalog.rs:18-19,66-72`). Historische Hilfsfunktionen nur nach echter Callerprüfung entfernen.

## 6. Risiken und erwartbar betroffene Regressionen

1. **Optische Parität ist doppelt:** Native ImGui- und WebViewplatte haben bereits abweichende Tokens, Texte, Radius, DPIeinheit und Clampregeln. Nur DOMänderung liefert keine gleiche Fullscreenausgabe (`native-overlay/src/model.h:160-186`; `game_hook.cpp:160-177`; `ui/overlay.js:755-810`).
2. **Quellenvertrag ist strenger als „Quelle hat einen Wert“:** Envelope, TierIndex, RustState, JS und native Modell validieren separat Provider/URL/Patch/Scope/Frische; Erweiterung nur an einer Seite kann Daten verlieren oder unzulässigen Fallback zulassen (`augment_provider.rs:342-420`; `augment_overlay.rs:134-176`; `augment_selection.rs:549-638`; `ui/augment-selection.js:11-35`; `native-overlay/src/model.h:86-110`).
3. **Kein Pick-Event aus Verschwinden erfinden:** WGC kennt keine bestätigte Kartenwahl; Drop/Alt-Tab/Einblendungswechsel sind Obscured. Timingparität „wie Blitz“ bleibt an diesem Beobachtungsweg begrenzt (`augment_overlay.rs:1170-1356`; `augment_selection.rs:234-254`).
4. **950 ms ist bislang kein Istwert:** Eine neue feste Hidefrist wäre eine Verhaltensänderung, nicht Wiederherstellung einer gelesenen Konstante. TTL und transportbedingte Restfrist getrennt testen (`ui/augment-selection.js:88,104-115`; `ui/tests/augment-selection.test.mjs:285-305`).
5. **Takt ist kein Latenzbeleg:** Sequenzielle OCR bis3s je Versuch kann 4Hz überschreiten; 1s-Revalidierung ist Cachepolicy, keine gemessene Reroll-p95. Bestehende native Aufnahmen zeigen Erfolg, keine präzisen Zeitmessungen (`augment_capture.rs:520-542`; `augment_overlay.rs:1372-1453`; `augment-implementation-validation.md:112-116,162-174`).
6. **Lock-/Asyncgrenzen erhalten:** Runtimezustand nicht in einen Sammelmutex legen; kein Lock über await, `emit` nach Guardfreigabe. Start-/Stop-/Refresh teilen bewusst kurze Commitguards (`CLAUDE.md:105-118`; `augment_overlay.rs:327-354,408-438,680-733`). Kein Quellenabruf im Capturetick.
7. **Tests hängen an heutigen Detailwerten und Textmarkern:** Auslagerung bricht nicht nur Assertions, sondern Source-Slicing. Tests gezielt umstellen, nicht aus Auswahl/Frische entfernen (`ui/tests/augment-badge-layout.test.mjs:12-15`; `ui/tests/augment-source.test.mjs:87,114`; `tests/preview/augment-source.spec.js:63-73`).
8. **Ehrliche Testlücke:** Previewfixture erzeugt künstlich `resolved`/Upgrade; Standalone liefert Idle/null. Das ist kein WGC-/nativer DPI-/Pick-Timingbeleg (`tools/preview/fixtures.js:120-135`; `tools/standalone/backend.js:401-402,418-420`).
9. **Dokumentations-/Theme-Drift beachten:** Native/HTML/JSONquellen nicht vermischen; `mayhem-tiers` Eventdoku und `AugmentTierEntry` entsprechen nicht exakt ihren Erzeugern (§2.4/2.5). Overlay lädt nicht dieselben festen Themeattribute/-styles wie die Hauptapp (§2.7). Das ist beobachtete Codeform, keine in diesem Auftrag reproduzierte UIfehlermeldung.

## 7. Ticketentwurf-Skizze für den Orchestrator

Dies sind **3 getrennte Entwurfsskizzen**, keine bereits freigegebenen Implementierungstickets. Finale Pixelwerte/Stats aus `spec-augments.md` und deren Freigabe einsetzen, nicht vom Implementer erfinden lassen. Alle nicht aufgeführten Dateien bleiben je Ticket tabu; gemeinsame Integrationsstellen genau einem Besitzer geben.

### AUG-DATA · Belegten Statsvertrag erweitern (nur falls Spec mehr als Tier verlangt)

- **Besitz:** `src-tauri/src/augment_provider.rs` (`envelope/fetch`, :342-497), `src-tauri/src/augment_overlay.rs` (`TierIndex/rate`, :105-251,442-480), `src-tauri/src/augment_selection.rs` (`Rating/apply_rating`, :116-143,542-713), vorhandene `src-tauri/src/fixtures/blitz-json-regressions.json`; Rusttests in denselben Dateien. Kein Touch an Capture/Vision, main/state/settings, UI/Mockdateien.
- **Vertrag vor Ticketstart festschreiben:** Exakte JSONquelle, Pfad, Nenner und Einheit einer Arena-Pickrate; Population Champion vs Modus; Patch/Frischebindung; null für fehlend/ungültig. Noch keine finalen Feldnamen in diesem Ist behauptet. Schema-/Kompatibilitätsentscheidung gehört dem Orchestrator.
- **Arbeit:** Quelle ausschließlich anhand belegten Modells normalisieren; Wert und Herkunft bis nullable Rating transportieren; Championfallbackregeln/Tickets nicht lockern. Vorhandenes Tierverhalten bewahren. Kein Winratefeld ohne getrennten Quellenbeleg.
- **Tests:** Prozentbasis/Range/Null/ungültig/Scopefallback, realer Quellenfixture-Join, kein Altangebot nach Reroll/Stop; vorhandene Jinx-S-vs-A-Fälle unverändert erhalten.
- **Gezielte Checks nach Umsetzung:** aus `src-tauri/` `cargo test augment_provider`, `cargo test augment_overlay`, `cargo test augment_selection`; öffentliche `live_*source*` nur separat und explizit erlaubt. Kein Testlauf in dieser Analyse.
- **Akzeptanz:** (1) Jeder ausgegebene Wert stammt aus dem freigegebenen Feld derselben ID/Population. (2) Fehlende Werte sind null/unbekannt, nie erfundene0. (3) Alte Generation/Offer/TTL können durch Datenantwort nicht wieder sichtbar werden. (4) Kein WR-/PR-Surrogat aus Champion-/Itemwerten. (5) Tier-/Queue-/Fallbackregressionen erhalten.
- **Nichtziele:** Aufnahme, OCRmatching, Timer, Fullscreenhook, Settingsgrid, native Deployment.

### AUG-VIEW · Eigene Badge-Visualisierung mit festgelegtem Zielvertrag

- **Besitz:** `ui/augment-selection.js` (nur die mit Daten-/Darstellungskontrakt nötigen Verbraucher), `ui/tests/augment-selection.test.mjs`, `ui/tests/augment-badge-layout.test.mjs`, `ui/tests/augment-source.test.mjs`, `tests/preview/augment-source.spec.js`; falls Modularisierung beschlossen genau ein neues klassisches Badge-Renderer-Modul. Shared-Integration bleibt AUG-INTEGRATE.
- **Voraussetzung:** Orchestrator fixiert aus Spec Tier/PR je Modus, Texte, Logo/Iconverwendung und Nutzungsrecht, Kartenanker statt geratenem Fremd-App-UI-Knotenanker, Abmessungen, Farben, DPI-/Viewportverhalten, Ein-/Ausblendzustände. Aktuelle Rahmenquelle ist §2.3; ein Fremd-App-Text-/Beschreibungsrechteck ist nicht automatisch dieselbe Geometrie.
- **Arbeit:** Ausgabemodell/Sourceguard und Renderer auf festes Ziel aktualisieren, unbekannte Daten getrennt behandeln; keinen Capture-/Providerabruf vom Renderer. `el()/svgEl()` gemäß `CLAUDE.md:177-179`; alle sichtbaren Texte als Keys.
- **Tests:** Neue exakte Pixel-/Inhaltserwartungen plus Reroll/Alt-Tab/TTL/Masteraus/negative Monitore/DPI/Clickthrough und en/de/es/ko. Keine reine Snapshotkosmetik ohne Zustandsprüfungen.
- **Gezielte Checks nach Integration:** `node --test ui/tests/augment-*.test.mjs`; `npm run test:ui -- tests/preview/augment-source.spec.js`. Finale Produktgates beim Integrator.
- **Akzeptanz:** (1) Drei beobachtete Slots werden korrekt an ihre Karten gebunden. (2) Kein veraltetes Badge beim Slotwechsel/TTL. (3) Tier/zusätzliche freigegebene Stats exakt je Modus und Population. (4) Clickthrough/keine Focuscontrols. (5) Alle Zielgeometrien bei genannten Viewports/DPI ohne Nachbarkartenüberlauf. (6) Keine erfundenen Winrates.
- **Nichtziele:** Fullscreeninstallation, neuer Detektor, neue APIbefugnisse, separate Listenpanel-Rückkehr.

### AUG-INTEGRATE · Einmaliger Shared-Cutover und native Paritätsübergabe

- **Besitz:** exakt die benötigten Bereiche der gemeinsamen Dateien aus §4: `ui/overlay.js/.html`, `ui/main.js`, `ui/index.html`, `ui/i18n.js`, `ui/tauri-types.d.ts`, optional `ui/storage.js`, `tests/preview/interaction-manifest.js`, `tools/preview/fixtures.js`, `tools/preview/mock-bootstrap.js`, `tools/standalone/backend.js`, `README.md`, `CHANGELOG.md`. `src-tauri/src/main.rs/state.rs/settings.rs/live_client.rs` **unverändert**, solange bestehende Commands und Kontext ausreichen.
- **Native Übergabe:** Ein einziger mit Fullscreen abgestimmter Besitzer nimmt `native-overlay/src/model.h:86-110,160-241`, `game_hook.cpp:160-177`, native Modelltests/Fixture in Besitz. Kein paralleles Editieren des nativen Ausgabeprotokolls durch AUG-VIEW.
- **Arbeit:** Alten Badge-DOM/CSSpfad ersetzen, neue Modulbindung nach Storageinit, bestehende Originquelle/Settingskey erhalten; Previewcaptions und Sprachtexte synchron; Provider-/Selectionshape in allen Mocks/Typen; Liveangebot nicht versehentlich als Ingamebadge löschen. Event-/Typdokumentationsabweichungen im selben berührten Vertrag korrigieren.
- **Manifest/Tests:** Controls/Counts nur bei tatsächlicher Interaktionsänderung; Previewfixture passiv/statistisch ehrlich. `overlay-control.spec.js`, `settings-previews.spec.js` sowie native `model_tests.cpp` mitziehen. Finale verpflichtende Gates aus `CLAUDE.md:28-55,65-84`: `npm run verify`, Rust check/test/clippy/fmt bei Ruständerungen; native eigene Harnessabnahme getrennt vom Leagueergebnis.
- **Akzeptanz:** (1) Kein alter paralleler Badgepfad. (2) Stabile Opt-inpräferenz bleibt; Masteraus stoppt Capture und beide Ausgaben. (3) Produkt/Preview/Standalone/Typdoku haben vereinbarte Shapes bzw. ehrliche Idle/null-Fälle. (4) Alle normalen Sprachen und Previewcaption stimmen. (5) WebView/native Unterschied ist entweder beseitigt und belegt oder als ausdrücklich getrennter Fullscreenticketumfang beschlossen, nicht still ignoriert. (6) Ausgeführte Checks und native Beweisgrenzen einzeln dokumentiert.
- **Nichtziele:** Eigenmächtiger League-Start, Riot-/Vanguard-Freigabe behaupten, Autopick/Reroll, Spieldateischreiben, Änderung fremder Overlayfeatures.

## 8. Offene Fragen an den Orchestrator

1. **Zielmodus/Stats:** Soll die endgültige Blitzreferenz Arena Tier **plus Pickrate**, Mayhem nur Tier festlegen? Heutiger Companionpfad hat ausschließlich Tier. Winrate hat hier weder Datenfeld noch belegte Darstellung (§1.1/§2.4). Finale Entscheidung gegen `spec-augments.md`, nicht gegen den allgemeinen Featuretitel treffen.
2. **Ankerdefinition:** Companion misst ganzen Kartenrahmen. Falls die finale Blitzspec ein separates Text-/Beschreibungsrechteck als Anker belegt, müssen Zieloffset und gewünschte visuelle Lage explizit festgelegt werden; keine ungesicherte Umrechnung Textrect→Karte (§2.3).
3. **950 ms:** Ist dies eine neue Sollfrist oder nur erwartetes Restalter? Aktueller Code belegt1.200ms TTL minus Alter, nicht feste950ms (§2.2). Eine neue Konstante benötigt eigenständiges Akzeptanzkriterium.
4. **Ausgabenparität:** Ist native Darstellung verbindlicher Teil desselben visuellen Tickets oder besitzt Feature9 `fullscreen` die gemeinsame native Parität? Momentaner Unterschied ist konkret in §2.7 belegt.
5. **Genauigkeit vs Latenz:** Welches prüfbare Verzögerungsziel gilt für erste Auswahl, OCR-Revalidierung/Reroll und Verschwindeverhalten, ohne aus Kartenverdeckung eine bestätigte Wahl zu erfinden? Die vorhandenen Aufnahmen liefern keinen p95-Wert (§6.3–5).

**Erstellt:** ausschließlich diese Ist-Datei; **Ticketentwürfe:**3; **Produkt-/Test-/Manifeständerungen:**keine; **in diesem Auftrag ausgeführte Verifikation:**keine (read-only Analyse).
