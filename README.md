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

- **Build-Empfehlungen** (live, patch-aktuell, 1 h Cache): Runen-Seiten,
  Beschwörerzauber, Skill-Priorität + Level-Matrix (Q–R × 1–18), Item-Builds
  (Start/Core/Stiefel/Spät) mit Winrates. Datenquellen werden automatisch gewählt.
  Champion-Suche oder automatisch per Champ Select,
  Lane aus `assignedPosition` oder manuell. **Fokus Ranked Solo/Duo:**
  einheitliche SoloQ-Queue über alle Provider, Rang-Filter wählbar
  (Gold+ bis Challenger/Alle), Default Emerald+.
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
  Item-Suche mit Icons (Data Dragon), Umsortieren, Abwahl pro Position,
  Empfehlung per Klick als Build übernehmen, Text-/Item-Set-JSON-Import.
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
- **Champion Trends**: Verlauf über Patches und Spiellängen (op.gg) im
  Champions-Bereich, mit Rang- und Regions-Kontext, Deep Links und Cache.
- **Continuous-Scroll Champions-Ansicht**: Durchgehende Seite mit direkten
  Sprung-Ankern (Build, Runen, Spells, ProBuilds, Matchups) und separatem Trends-Panel.
- **Regionsauswahl**: Regionsfilter wählbar (GLOBAL, EUW, NA, KR, EUNE, JP, BR,
  LAN, LAS, OCE, TR, RU, SG) in den Settings für alle OP.GG-Daten.
- **Offline-Stale-Cache**: Bei vorübergehenden Provider-Störungen zeigt die App
  automatisch zwischengespeicherte Daten mit `[Offline-Cache]`-Kennzeichnung.
- **Tier-Listen**: leben im Champions-Tab links persistent (modusabhängig:
  Rift/ARAM/Arena zeigen die Tier-Liste mit Map- und Rollenfiltern, der
  Mayhem-Modus den Augment-Hub mit champion-spezifischen ARAM-Mayhem-Augments).
- **Automatische Datenquellen**: op.gg, blitz.gg, deeplol.gg, Mobalytics und
  Lolalytics laufen ohne Key. Das Backend wählt je Anfrage die frischeste
  vollständige Quelle mit geordnetem Fallback. Die Oberfläche zeigt Patch,
  Region, Rang und Cache-Zustand ohne Anbieternamen; interne Herkunft und
  Originaldiagnosen bleiben erhalten. Keine Provider-Auswahl in den Einstellungen.
- **Frühere Ränge**: dezent oben im Profil, genau ein höchster belegter Rang
  pro abgeschlossenem Jahr aus Solo/Duo, Flex und Splits. Fehlende historische
  Flex-Daten werden nicht erfunden; aktuelle Ränge bleiben separat.
- **Lokaler Multi-Account-Viewer**: merkt sich lokal geöffnete Accounts, zeigt
  zwischengespeicherte Profile offline mit Stale-Kennzeichnung und lässt sie
  wieder vergessen. Wechselt **nie** den Riot-/League-Account.
- **Item-Hotkeys im Spiel**: durch die offenen Build-Ziele blättern, Tasten frei
  belegbar, read-only und Companion-only.
- **Pick-Advisor** (Champ Select, vor dem eigenen Pick): reiht den eigenen
  Champion-Pool nach eigener Winrate (lokale Historie), Matchup-Heuristik und
  op.gg-Matchup-Konsens gegen die bekannten Gegner-Picks; Klick lädt den
  Champion direkt in die Empfehlung.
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
| `champ-select` | `{ championId, name, enemies, position, mode }` (`mode`: `""` / `ARAM` / `ARENA`; Arena via `QUEUE_MODE`=`CHERRY`) | LCU WS, dedupliziert |
| `locale` | `{ locale }` | LCU region-locale (Item-DB-Sprache) |
| `live` | `{ inGame, gameTime, gameMode, gold, champion, items, inventory, team, players, events, abilities }` (bei Spielende nur `{ inGame: false }`) | Port 2999, 1s-Poll |
| `loading-screen` | `{ players: [{team, championId, name, tier, ...}] }` | LCU bei GameStart |
| `move-mode` | `{ on }` | Drag-Modus fürs Gold-Overlay |
| `overlay-hint` | Overlay-Sichtbarkeits-/Ziel-Hinweis | Overlay-Steuerung im Backend |
| `global-key` | Tastenflanken der registrierten Item-Hotkeys (rein lesend) | `hold_keys.rs` |
| `mayhem-tiers` | Augment-Tiers (blitz.gg, mit Cache) | `mayhem.rs`, beim Update |
| `augment-selection` | `SelectionState`-Snapshot: Phase, Generation/Revision, Kartenrahmen in Client-Pixeln, Identität und Tier je Karte | `augment_overlay.rs`, 4 Hz solange die Auswahl sichtbar ist |
| `augment-picks` | `{ mode, gameId, players: [{ name, champion, championId, local, ids, names }] }` | LCU-EOG nach Partieende; Mayhem `PLAYER_AUGMENT_*`, Arena `augmentPlatformIds`. Keine angebotenen Karten. |
| `app-storage-changed` | Änderungs-Fanout nach SQLite-Writes (alle Fenster resyncen) | `storage.rs` |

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
| `fetch_recommendations(provider, slug, championId, position, tier?)` | normalisierte Empfehlungen (tier: emerald/diamond/master/platinum/all, Default emerald) |
| `fetch_synergies(slug, position, tier?)` | Duo-Synergien + Counter (op.gg) |
| `fetch_champion_trends` | Champion-Trends über Patches und Spiellängen (op.gg) |
| `fetch_tier_list` | Tier-Liste je Modus (Rift/ARAM/Arena), Quelle automatisch (op.gg, Mobalytics, Lolalytics) mit Herkunftsangabe |
| `get_season_ranks(puuid?)` | Saison-Endstände: LCU (aktuell/Vorjahr) + öffentliches Archiv aller früheren Saisons + lokale Snapshots |
| `fetch_probuilds(slug, championId)` | letzte Profi-Matches (probuildstats) |
| `fetch_mayhem_augments` / `get_mayhem_tiers` | Mayhem-Hub-Abruf bzw. allgemeine Modus-Tiers (auch Rückfall der Karten-Badges) |
| `get_augment_selection_snapshot` / `set_augment_overlay_enabled(enabled)` | Aktueller Auswahl-Snapshot fürs Overlay / Spiegel des Schalters „Augmente“; ohne ihn keine Fensteraufnahme |
| `fetch_champion_augment_tiers(championId, mode, modeVariant?)` | Neuer getrennt gecachter Champion-Basis-Tierabruf für `mayhem`/`arena`; numerische Champion-ID wird im Backend aufgelöst, unbekannte Varianten werden abgewiesen. Liefert veröffentlichte Teilmenge, Quellenfingerabdruck und unbekannten Quellpatch ausdrücklich als `null`; keine Win-/Pick-Raten. |
| `get_draft_intel` | Draft-Analyse aus dem Champ Select |
| `get_pick_suggestions` | Pick-Advisor: eigener Pool gerankt gegen die Gegner-Picks |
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
4. **Tier:** Champion-Tierseite des Modus, sonst die allgemeine Modusliste
   (dann als „Modus-Tier“ gekennzeichnet). Keine Win-/Pickraten, weil die Quelle
   keine liefert.
5. **Anzeige:** `augment-selection`-Snapshot durch `SelectionState` (Generation,
   Revision, 1,2 s Evidenzfrist). Das durchklickbare Overlay setzt je Karte ein
   Badge direkt über die Oberkante. Unerkannte Karten und Prismatic-Item-Runden
   bekommen „–“ bzw. keinen Namen, nie ein geratenes Tier.

Nach Spielende liefert `augment-picks` die tatsächlich gewählten IDs aus dem
EOG-Block (Mayhem `PLAYER_AUGMENT_1..6`, Arena `augmentPlatformIds`).

Nachweis an echten 2560×1440-Aufnahmen vom 2026-09-23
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
