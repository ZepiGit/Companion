# In-Game-Overlays — Implementierungsstrategie

> Kritische Review (Fable 5) der vorgeschlagenen 8 Overlay-Features.
> Leitprinzip von LoLCompanion: **read-only, Vanguard-safe, es wird nichts
> erfunden.** Ein Overlay, das geschätzte/falsche Werte als „Timer" ausgibt,
> verletzt dieses Prinzip — deshalb steht Machbarkeit vor Optik.
>
> **Status:** Diese Machbarkeits-Review stammt vom Beginn der Overlay-Arbeit; die Wellen unten sind umgesetzt bzw. erledigt, und der Architekturabschnitt beschreibt den heutigen Weg (Backend-Event → Pipe → egui-Overlay-Prozess). Spätere Entscheidungen gehen den Einzelverdicten unten vor: D-55 (Augment-Angebot per Fensteraufnahme), D-66 (Relikte/Inhibitoren über sichtbare Wechsel bzw. Live-Events), D-68 (statische Jungle-Route), D-71 (Rust-Cutover). Der #7-Ult-Timer bleibt nicht baubar (D-69 nur proposed).

## Datenquellen (faktisch verfügbar)

Die App pollt bereits **`GET https://127.0.0.1:2999/liveclientdata/allgamedata`**
(Backend: `crates/companion-backend/src/live_client.rs`). Diese eine Antwort
enthält alles, was die Live-Overlays brauchen — kein zweiter Endpunkt nötig:

| Block | Felder | Nutzbar für |
|-------|--------|-------------|
| `activePlayer` | `currentGold`, `level`, `abilities.{Q,W,E,R,Passive}.abilityLevel`, `championStats` | Skill-Order, Item-Planer |
| `allPlayers[]` | `championName`, `team` (ORDER/CHAOS), `level`, `items[].{itemID,count,price}`, `respawnTimer`, `isDead`, `scores`, `position` | Item-Wert-Differenz, Death-Timer |
| `events.Events[]` | `EventName`, `EventTime`, plus z.B. `DragonType`, `KillerName` | Objektiv-/Inhibitor-Timer |
| `gameData` | `gameMode`, `gameTime`, `mapName` | Modus-Gating |

**Wichtig — was die API NICHT liefert** (und daher nicht baubar ist ohne
Memory-Read = verboten):
- Ability-**Cooldowns** (auch nicht die eigenen) → kein Ult-Timer
- Spieler-**Koordinaten** für präzises Minimap-Overlay
- **Jungle-Camp**-Respawns (kein Event beim Clearen)
- **Health-Relic**-Aufnahme in ARAM (kein Event)
- Die im **Augment-Auswahlbildschirm** angebotenen Augmente liefert die API
  nicht — sie werden über die sichtbare Fensteraufnahme gelesen (D-55:
  Windows Graphics Capture + lokale OCR + exakter Katalogabgleich), nicht per
  Memory-Read

## Feasibility-Matrix (kritische Korrektur der Priorisierung)

| # | Feature | Verdikt | Begründung |
|---|---------|---------|------------|
| 2 | **Skill-Order** | ✅ voll baubar | `abilities.*.abilityLevel` + gespeicherte Build-Skillreihenfolge |
| 3 | **Item-Wert-Differenz** | ✅ voll baubar | `items[].price` ist in der Payload — exakt, kein Schätzen |
| 6 | **Inhibitor-Timer** | ✅ voll baubar | `InhibKilled`-Event + fixe 300 s Respawn |
| 4 | **Objektiv-Timer** (Drache/Baron/Herald) | ✅ baubar (Teil) | `DragonKill`/`BaronKill`/`HeraldKill`-Events + fixe Respawns |
| 4 | …Jungle-Camps + Minimap-Positionierung | ⚠️ **nur statische Route** | keine Camp-Events/Koordinaten für einen Fortschrittsnachweis; die statische Route wird über die kalibrierte Minimap gezeichnet (D-68) |
| 1 | **ARAM Health-Timer** | ✅ über sichtbaren Wechsel baubar | Start nur nach sichtbarem present→absent mit ausgewiesener Annahme (D-66); kein Aufnahme-Event nötig |
| 5 | **ARAM Augment-Tierliste** | 🟡 schon vorhanden | Mayhem-Overlay deckt das ab; „angebotene" Augmente werden per Fensteraufnahme/OCR gelesen (D-55), nicht aus der API |
| 8 | **Arena Augments** | 🟡 schon vorhanden | wie #5; Auswahlbildschirm-Daten kommen aus der Fensteraufnahme (D-55), nicht aus der API |
| 7 | **Teammate Ultimate-Timer** | ❌ **nicht baubar** | API liefert keine Cooldowns/Cast-Events → nur via Memory-Read (verboten) |

### Konsequenz für die Priorisierung

Die ursprüngliche Reihenfolge (1, 4, 5, 7 zuerst) trifft zur Hälfte
nicht-baubare bzw. bereits erledigte Features. **Revidierte Reihenfolge nach
Nutzen × Machbarkeit:**

1. **Welle 1 — Objektiv- & Death-Timer** (#4-Teil + #6): rein aus `allgamedata`,
   universell nützlich, keine Fremdabhängigkeit. → *zuerst umgesetzt*
2. **Welle 2 — Skill-Order** (#2): braucht persistierte Skillreihenfolge im
   Overlay-Scope.
3. **Welle 3 — Item-Wert-Differenz** (#3): braucht erweiterte Spielerliste.
4. **Welle 4 — Augment-Tierliste anreichern** (#5/#8): Pickrate nur aus der
   belegten Arena-Population der Blitz-API (D-67), keine erfundene Winrate.
5. **Nicht umsetzen:** #7 (Ult-Timer) — technisch unmöglich ohne verbotene
   Methoden (D-69 bleibt proposed). Der Minimap-/Jungle-Teil von #4 ist nur als
   statische Route umgesetzt (D-68), #1 nur über den sichtbaren Wechsel (D-66).

## Architektur

```
allgamedata (1×/s)  ──poll──▶  Backend (live_client.rs)
                                   │  Event "live" { …, players[], events[], abilities }
                                   ▼
                  Hauptprozess  ──pipe──▶  Overlay-Prozess (egui)  ──▶  render panels
```

- **Eine Quelle, ein Poll.** Die Overlays sind reine Konsumenten des bereits
  vorhandenen `live`-Events — das Backend pusht es an Hauptfenster und
  Overlay-Prozess; keine zusätzlichen HTTP-Calls, keine neue Last.
- **Keine Rate-Limit-Probleme**, da localhost und nur 1 Request/s bereits etabliert.
- **Fallback:** fehlt ein Feld in der Payload (alte Patches, fehlende Werte),
  blendet das jeweilige Panel sich aus statt Platzhalter zu erfinden.
- **Toggle pro Overlay** in den Einstellungen; Default-Sichtbarkeit konservativ.

## Endpunkt-Dokumentation

| Zweck | Endpunkt | Hinweis |
|-------|----------|---------|
| Live-Spieldaten | `https://127.0.0.1:2999/liveclientdata/allgamedata` | nur im laufenden Spiel, self-signed Cert |
| Statische Item-Gold/Icons | Data Dragon `item.json` / `img/item/` | pro Patch gecacht |
| Augment-Tiers (ARAM/Arena) | öffentliche Blitz-JSON-API (`data.v2.iesdev.com`, D-63) | best-effort, Cache + Fallback |

## Vanguard-/Policy-Konformität

- Ausschließlich HTTP-GET zu `127.0.0.1`, statische CDNs und — für die
  Augment-Auswahl — die sichtbare Fensteraufnahme (D-55). Kein Memory-Read,
  keine Injection, keine Eingabe-Automation.
- Kein Enemy-Ultimate-Tracking (Riot-DevRel-Verbot seit 03/2025) — die App zeigt
  generell keine gegnerischen Cooldowns, da die API diese gar nicht hergibt.
- Death-Timer/Objektiv-Timer = identisch zur Information auf dem Tab-Scoreboard
  bzw. aus dem öffentlichen Event-Feed → unbedenklich.
