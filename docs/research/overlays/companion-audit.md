# Companion: Overlay-Bestandsaudit

Stand: 10. Oktober 2026. Grundlage ist der lokale Quellcode. Dieser Audit enthält
keine neue native In-Game-Abnahme und keine Änderungen am Produktcode. Zeilenangaben
beziehen sich auf den untersuchten Stand vor der Umsetzung.

## Bestand

| Funktion | Tatsächlich implementiert | Steuerung und Daten | Grenze |
|---|---|---|---|
| Item-Fortschritt | Zielitem, Komponenten und fehlendes Netto-Gold; Name oder Icon | `live`-Events, gespeicherte Builds, Item-Metadaten; eigener Schalter, Position und Deckkraft | Fehlender oder unbekannter Item-Kontext bleibt unverifiziert. |
| Skill Order | Nächster Skill aus einer gespeicherten vollständigen Empfehlung | Hauptfenster lädt die Empfehlung; `skillOrder_v1` verbindet beide Fenster; eigener Schalter | Neue Reihenfolgen werden bei gleichem Punktestand nicht sofort gezeichnet, siehe P0. |
| Item-Wert-Differenz | Getragenes Item-Gold beider Teams und Differenz | `allPlayers[].items[].price`; CLASSIC/ARAM; eigener Schalter | Kein Gesamtgold, keine Arena-Teamannahmen. |
| Timer | Dragon/Elder, Baron, Inhibitor und Respawnzeiten toter Spieler | Live-Client-Events und Respawnfelder; CLASSIC/ARAM; eigener Schalter | Keine Jungle-Camp-, Ward- oder ARAM-Heilrelikt-Erkennung. |
| Augment-Badges | Drei Badges über gemessenen Auswahlkarten | Windows Graphics Capture, lokale OCR, CommunityDragon-Katalog, öffentliche Modus-Tiers; eigener Aufnahme-Opt-in | Fehlende Identität, Quelle oder anwendbare Variante ergibt keine erfundene Tierstufe. |
| Ladebildschirm | Rang, Winrate, Form und Champion-Mastery; natives Fenster und optional Live-Tab | LCU, sessiongebundene Generation/Revision; eigene Schalter und Kalibrierung | Native Geometrie, Mehr-DPI-Verhalten und vollständiger In-Game-Ablauf bleiben gesondert zu prüfen. |

Belege: `ui/overlay.js:279–362,364–421,477–486,580–694,744–862`,
`src-tauri/src/live_client.rs:127–154`,
`src-tauri/src/loadscreen_manager.rs:12–137,190–410`.

Die vier verschiebbaren Panels besitzen bereits individuelle Always/Hold-Modi
mit frei wählbaren Tasten; Default ist Tab. Augment-Badges sind bewusst kein
fünftes Hold-Panel: Sie folgen der erkannten Kartenauswahl. Ein globaler
Overlay-Master und individuelle Panelgrößen fehlen.

Belege: `ui/shared.js:947–1037`, `ui/main.js:6422–6593`,
`ui/overlay.js:132–165`. Die Hauptfenster-Skalierung lässt Overlays und
Ladebildschirm ausdrücklich unverändert (`ui/index.html:1023–1026`). Die
vorhandene Ladebildschirm-Kalibrierung ist davon unabhängig.

## Architektur und Zustand

```mermaid
flowchart LR
  LCU["LCU REST / WebSocket"] --> GW["game_watcher + lcu_client\nGameflow, Queue, Sitzung"]
  LIVE["Live Client Data :2999\nread-only, etwa 1 Hz"] --> LC["live_client\nIdentität, Kontext, Inventar, Events"]
  GW --> STATE["AppState\nLaufzeitzustand"]
  LC --> STATE
  LC --> EV["Tauri Events\nlive / gameflow / loading-screen"]
  GW --> LM["loadscreen_manager\nGeneration + Revision"]
  LM --> EV

  SQL["SQLite storage\nAppStorage + Fenstersynchronisierung"] <--> MAIN["Hauptfenster\nSettings / Empfehlungen / Builds"]
  SQL --> OV["overlay.html + overlay.js\nItems / Skills / Itemdiff / Timers"]
  EV --> MAIN
  EV --> OV

  LC --> AO["augment_overlay\nSessiongebundener Observer"]
  AO --> WGC["Windows Graphics Capture\nLeague-Fenster, ROI, lokale OCR"]
  WGC --> SEL["SelectionState\nGeneration / Offer / Revision / TTL"]
  TIERS["MayhemTiers\nÖffentliche Blitz-Moduslisten"] --> SEL
  SEL --> AE["augment-selection Event"]
  AE --> CONSUMER["ui/augment-selection.js\nFrische, Kontext und Herkunft"]
  CONSUMER --> BADGES["Drei durchklickbare Karten-Badges"]
  CONSUMER --> MAIN

  KEYS["hold_keys\nTastenzustand nur lesen"] --> KEYEV["global-key"]
  KEYEV --> OV
  KEYEV --> MAIN
  STATE --> NATIVE["overlay_window + win_overlay\nForeground, Topmost, DPI/Monitor"]
  NATIVE --> OV
  NATIVE --> LM
```

Tauri 2 erzeugt separate transparente, nicht fokussierbare Topmost-Fenster für
Overlay und Ladebildschirm. Die WebViews laden Vanilla-JS über die geordnete
Skriptkette in `ui/storage.js:9–11,286`. Laufzeitzustand liegt in `AppState`;
kleine native Einstellungen liegen in `settings.json`, Frontend-Konfiguration
und Match-Historie in SQLite. Das Backend sendet Events, während das Hauptfenster
Arbeit über registrierte Commands auslöst. Die vorhandene Trennung sollte für
Erweiterungen erhalten bleiben.

Die vier Panelpositionen, Deckkraft, Modulschalter und Hold-Konfiguration liegen
in stabilen SQLite-Keys. `hold_keys` fragt Tastenzustände rein lesend ab, bildet
Flanken und sendet `global-key`; es erzeugt keine Spieleingaben. Der Poller wird
außerhalb einer Partie beziehungsweise ohne konfigurierte Tasten gedrosselt
(`src-tauri/src/hold_keys.rs:133–169`).

## Augment-Lifecycle

Der vorhandene Detektor ist vollständig verdrahtet. Er benötigt keinen zweiten
Observer und keine Übernahme fremder Hooks:

- Die Session wird aus Live-Kontext und LCU-Gameflow gebunden. Bekannte Queues
  sind Arena 1700/1710/1740 und Mayhem 2400/3270. Die Queue allein erfindet keine
  Spieler-Variante (`augment_overlay.rs:277–333,419–471`).
- Sessionwechsel entwerten alte Karten vor dem asynchronen Neustart. Commit und
  Sitzungsende teilen einen kurzen Guard; verspätete Quellenantworten werden
  generationgebunden übernommen (`augment_overlay.rs:330–333,368–384,474–530`).
- Windows Graphics Capture beobachtet ausschließlich das verifizierte
  League-Fenster. Klasse, Titel und Prozesspfad werden geprüft. Der Prozess wird
  nur mit `PROCESS_QUERY_LIMITED_INFORMATION` geöffnet, ohne Speicherlesezugriff
  (`augment_capture.rs:100–155`). Es gibt keinen Desktop-Fallback.
- Die Beobachtung läuft mit 4 Hz. OCR wird erst nach stabilem geändertem
  Namensband ausgeführt. Ein Reroll löscht zuerst die alte Identität; alte
  Bewertungen und Tickets passen danach nicht mehr
  (`augment_overlay.rs:807–852`, `augment_selection.rs:380–405,486–527`).
- Alt-Tab, Opt-out und Aufnahmefehler geben die Capture-Session frei. `Drop`
  schließt Session und Frame-Pool. Geometrie- und Sprachwechsel bauen `Vision`
  neu auf (`augment_overlay.rs:690–705,748–768`, `augment_capture.rs:204–208`).
- Frontend und Backend prüfen Generation, Revision, Angebot, Kontext und
  Frische. Nach 1,2 Sekunden ohne frische Evidenz verschwinden die Badges.
  Verbergen oder Einklappen beweist keinen Pick
  (`augment_selection.rs:274–341`, `ui/augment-selection.js:25–100`).

Der aktuelle Runtime-Pfad `load_tiers` nutzt die allgemeine Modusliste;
`TierIndex` enthält zusätzlich die Infrastruktur für Champion-Basisbewertungen.
Bei expliziter Variante liefert dieser Lader derzeit bewusst keinen unpassenden
Standardpool (`augment_overlay.rs:535–552`). Historische EOG-Picks sind ein
separater Datenpfad und belegen nicht die zuvor angebotenen Karten.

Es wurde kein neuer reproduzierter Fehler bei Reroll-Tickets, Sessionwechseln
oder der Capture-Freigabe gefunden. Das ersetzt keine native Abnahme: Der
bisher dokumentierte WGC-Probelauf hatte Frames, aber keine erkannte
Drei-Karten-Auswahl; Geometrie, Click-through, Fokus, Mehr-DPI-Verhalten und
In-Game-p95 sind weiterhin nicht vollständig belegt (`README.md:53–61,425–431`).

## Maßnahmen

### P0: Aktualisierte Skill-Empfehlungen sichtbar übernehmen

`ui/main.js:1595` schreibt neue Skill-Reihenfolgen nach `skillOrder_v1`.
`ui/overlay.js:603–606` cached jedoch nur Champion und vergebene Skillpunkte.
Die Reihenfolge fehlt in der Signatur; der Storage-Listener in
`ui/overlay.js:732–736` reagiert ebenfalls nicht auf `skillOrder_v1`.

Reproduzierte Inputfolge mit der tatsächlichen `renderSkills`-Funktion:

1. Akali, Champion-ID 84, laufende Partie, Q/W/E/R jeweils 0 Punkte;
   Empfehlung `Q,W,E`: Die Markierung zeigt Q.
2. Empfehlung auf `W,Q,E` ändern und mit demselben Abilitystand erneut rendern:
   Die Markierung zeigt weiter Q. Erwartet ist W.

Read-only Reproducer aus der Repository-Wurzel; benötigt die vorhandene
jsdom-Entwicklungsabhängigkeit:

```powershell
@'
const fs = require('fs');
const vm = require('vm');
const { JSDOM } = require('jsdom');
const source = fs.readFileSync('ui/overlay.js', 'utf8');
const start = source.indexOf('const SK_CAP');
const end = source.indexOf('// ---- Item-Wert-Differenz', start);
const dom = new JSDOM('<div id="skills"></div>');
let order = ['Q', 'W', 'E'];
const context = vm.createContext({
  document: dom.window.document, moving: false, I18N: { t: key => key },
  LolData: {
    champs: { 84: {} }, champId: () => 84,
    getSkillOrder: () => ({ order }), getSkillsEnabled: () => true,
    normalizeContext: () => ({ mode: 'RIFT', modeVariant: null }),
  },
  payload: { inGame: true, champion: 'Akali', abilities: { Q: 0, W: 0, E: 0, R: 0 } },
});
vm.runInContext(source.slice(start, end), context);
vm.runInContext('renderSkills(payload)', context);
const before = dom.window.document.querySelector('.sk-key.next').textContent;
order = ['W', 'Q', 'E'];
vm.runInContext('renderSkills(payload)', context);
const after = dom.window.document.querySelector('.sk-key.next').textContent;
console.log({ before, expected: 'W', after, stale: after !== 'W' });
'@ | node
```

Beobachtet: `{ before: 'Q', expected: 'W', after: 'Q', stale: true }`.
Dies ist eine simulierte Zustandsprüfung, kein Live-Spieltest. Der kleine Fix
ist eine vollständige Empfehlungssignatur plus Neuauswertung bei
`skillOrder_v1`-Änderungen. Ein Regressionstest sollte die Aktualisierung ohne
zwischenzeitlichen Level-up abdecken.

### P1: Persistenter globaler Overlay-Master

Der Master soll alle nativen Overlays einschließlich Ladebildschirm deaktivieren,
Preview und Move-Modus beenden beziehungsweise blockieren, die Live-Tab-Daten
weiterlaufen lassen und individuelle Modulentscheidungen erhalten.

Ein einzelnes Frontend-Gate reicht nicht: Native Wiedereinblendung erfolgt in
`live_client.rs:80–88`, `overlay_window.rs:61–76`, `win_overlay.rs:247–276` und
`loadscreen_manager.rs:117–137`. Auch der Augment-Observer muss den zentralen
Laufzeitzustand beachten. Frontend-Gates müssen verspätete Events abfangen.
Persistenz und Laufzeit dürfen dabei keine unabhängig schreibbaren Wahrheiten
werden.

Prüfbare Fälle: Ausschalten während sichtbarer Karten, Ausschalten während
laufender Quellen-/Aufnahmearbeit, Alt-Tab und Rückkehr, Ladephase, Neustart,
schnelles Aus-/Einschalten sowie Erhalt der einzelnen Opt-ins.

### P1: Augment-Tiers innerhalb derselben Partie erneut laden

Statisch nachvollziehbare Zuverlässigkeitslücke: `augment_overlay.rs:505–519`
lädt Tiers einmal pro Session und übernimmt auch einen leeren Index. Weitere
Live-Ticks mit identischem SessionKey kehren in `augment_overlay.rs:322–329`
sofort zurück. Die OCR wertet anschließend ausschließlich gegen diesen Index
aus (`augment_overlay.rs:245–272`).

`MayhemTiers::pool` liefert bei fehlenden frischen Daten `null`
(`mayhem.rs:212–219`). Der vorhandene 60-Sekunden-Retryschutz
(`mayhem.rs:17–18,161–176`) hilft dem Overlay ohne Folgeabfrage nicht. Auch ein
später erfolgreicher allgemeiner Cache-Refresh ersetzt `Active.tiers` nicht.
Ein kontrollierter Live-Netzwerkausfall wurde nicht durchgeführt.

Empfehlung: Bestehenden Retryschutz nutzen und erneuerte Tiers generationgebunden
übernehmen. Fehlende oder alte Quellen bleiben bis dahin unbewertet. Regression:
erster Quellenversuch leer, später erfolgreicher Refresh, identische Session;
keine Übernahme in eine inzwischen andere Partie.

### P2: Größensteuerung je verschiebbarem Panel

Begrenzte persistente Größenfaktoren für Items, Skills, Itemdiff und Timer ergänzen
die vorhandene Positionierung. Karten-Badges behalten ihre separate
Client-Geometrie; die Ladebildschirm-Kalibrierung wird weiterverwendet.
Positionen müssen mit der tatsächlich skalierten Panelgröße im sichtbaren
Bereich bleiben. Kein neuer Hintergrundprozess und keine zusätzliche
Datenquelle sind erforderlich.

## Verifikation und offene Evidenz

- Der Ausgangslauf bestand mit 355 Node-Tests und HMR. Die Browser-Suite bestand
  128 von 129 Fällen; der einzige Fehler war `net::ERR_NO_BUFFER_SPACE` bereits
  beim Dokument-GET auf `/?preview=degraded-backend`, vor der ersten
  Produktassertion (`tests/preview/preview.spec.js:342`).
- Der gezielte Wiederlauf dieses Browserfalls bestand in 4,4 Sekunden. Das
  belegt diesen Flow im Preview, ersetzt keinen vollständigen erneuten
  Pflichtlauf nach Änderungen.
- `cargo check` bestand im Ausgangsstand. Weitere vollständige Backend-Gates
  wurden für diesen reinen Dokumentationsaudit nicht erneut ausgeführt.
- Der Skill-Cache-Fehler wurde zusätzlich mit dem oben angegebenen isolierten
  Reproducer bestätigt. Der Audit selbst änderte keine Produktdatei.
- Vorhandene Tests prüfen Augment-Rerolls, alte Generationen, Sequenz- und
  Uhrregressionen, Frische, fremde Patches/Varianten, Alt-Tab, langsame Hydration,
  Dispose, Panelgrenzen und Hold-Defaults. Der neue Skill-Cache-Fall fehlt.
- Vollständige native In-Game-Abnahme, Mehrmonitor-/Mehr-DPI-Verhalten,
  tatsächliche Ressourcenmessung und kontrollierte Fehlererholung bleiben offen.

Nach Produktänderungen gelten unverändert `npm run verify` sowie `cargo check`,
`cargo test --all-targets --all-features`,
`cargo clippy --all-targets --all-features -- -D warnings` und
`cargo fmt --all -- --check`. Es erfolgt kein Push ohne Freigabe.
