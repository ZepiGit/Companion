# Maßnahmen am Overlay-System

Stand: 10. Oktober 2026. Ausgangspunkt sind die installierten Anwendungen und
der Quellcode dieses Arbeitsordners. Nachweise stehen in den drei App-Berichten
und im [Companion-Audit](companion-audit.md). Beobachtungen in einer laufenden
League-Partie fehlen; reproduzierbare Zustandsprüfungen werden als Simulation
ausgewiesen.

## Reihenfolge

| Priorität | Maßnahme | Nutzen und Aufwand | Daten, Risiko und Wartung | Entscheidung |
|---|---|---|---|---|
| P0 | Neue Skill-Reihenfolge sofort übernehmen | Korrigiert reproduzierbar veraltete Hinweise; kleiner Eingriff | Bestehende Empfehlung und Storage-Event; keine neue Quelle, keine zusätzliche Dauerarbeit | Umsetzen; Cache muss Reihenfolge berücksichtigen, Event muss Neuzeichnen auslösen |
| P1 | Ein Hauptschalter für alle nativen Overlays | Einmal abschalten, individuelle Modulwahl behalten; mittlerer Eingriff | Backend-Zustand steuert Fenster und Aufnahme; konkurrierende Starts und verspätete Events müssen abgesichert sein | Umsetzen; umfasst Spieloverlay, Augment-Badges und Ladebildschirm |
| P1 | Augment-Tiers nach Abruffehler erholen | Eine vorübergehende Störung soll nicht bis Partiende wirken; mittlerer Eingriff | Bestehender Cache, bestehende Herkunfts- und Frischeprüfung; begrenzte Wiederholung, keine neue Datenquelle | Umsetzen; Ergebnisse nur in dieselbe aktive Generation übernehmen |
| P2 | Größenwahl für einzelne Panels | Bessere Lesbarkeit je Monitor; mittlerer Eingriff | Vorhandene Geometrie, aber zusätzliche DPI-/Layoutmatrix erforderlich | Zurückstellen; Kartenanker und Ladebildschirmkalibrierung nicht pauschal skalieren |
| P2 | Eigene CS/min- und Kill-Participation-Anzeige | Aus vorhandenen Live-Daten möglich | Erst prüfen, ob die Information im vorhandenen Live-Tab genügt; Vergleichsbenchmarks brauchen belastbare Populationen | Zurückstellen, um das Overlay nicht mit redundanten Werten zu füllen |
| P3 | Jungle-/ARAM-Relikttimer und weitere Cooldownanzeigen | Konkurrenz bietet umfangreichere Daten | Für die beobachteten Implementierungen werden native Spielinformationen/GEP benötigt; gleichwertige zulässige Quelle hier nicht nachgewiesen | Nicht implementieren; gegnerische Ultimate-Tracker sind auch manuell ausdrücklich ausgeschlossen |
| P3 | Zusätzlicher Augment-Detektor | Kein zusätzlicher Nutzen belegt | Companion besitzt bereits WGC/OCR, Angebotsgenerationen, Reroll- und Frischeprüfung | Keine Doppelentwicklung |

## Verhaltensvertrag

- Der Hauptschalter startet aus Gründen der Kompatibilität eingeschaltet.
  Gespeicherte Einzelmodulschalter bleiben unverändert.
- Aus bedeutet: kein natives Spieloverlay, keine Augment-Badges, keine
  Augment-Aufnahme und kein nativer Ladebildschirm. Die Datenansichten im
  Hauptfenster bleiben nutzbar.
- Vorschau und Verschieben werden beim Abschalten beendet und sind im
  ausgeschalteten Zustand nicht aktivierbar.
- Nach dem Wiedereinschalten benötigen Augment-Badges neue sichtbare Evidenz.
  Ein verspätetes Start- oder Tierergebnis darf weder die alte Auswahl wieder
  anzeigen noch den neuen Start überschreiben.
- Ein Tier-Refresh verändert keine Beobachtungszeit. Veraltete, fremde oder
  unvollständig belegte Bewertungen bleiben unbewertet.
- Keine zusätzlichen Hintergrundprozesse, keine neuen Dependencies und keine
  Änderung von League-Dateien, Spielspeicher oder Spieleingaben.

## Architektur

Der persistente Hauptschalter folgt dem bestehenden Muster aus `settings.rs`
und `AppState`: kleine JSON-Persistenz, eine autoritative Laufzeitquelle.
Frontend und native Fenster beziehen denselben versionierten Zustand. Der
Frontend-Consumer registriert den Event-Listener vor dem initialen Snapshot
und verwirft ältere Antworten. Fehler beim Speichern werden sichtbar; die UI
behauptet keinen erfolgreichen Wechsel.

Fenster prüfen die Freigabe im tatsächlich ausgeführten UI-Auftrag, auch im
Foreground-Hook und beim Ladebildschirm. Die Aufnahme prüft dieselbe Freigabe.
Augment-Starts erhalten eine eindeutige Attempt-/Epoch-Identität, damit
Aus/An in derselben Partie keinen alten Start wieder gültig macht.
Laufende OCR prüft den Abbruch im bestehenden Statuswait; Abschalten wird
außerdem vor Capture-Start, zwischen Karten und vor der Übernahme geprüft.
Die Aufnahme wird beim Abbruch freigegeben.

Der Tier-Refresh verwendet `MayhemTiers` mit dessen bestehender Begrenzung.
Er läuft außerhalb des Capture-Threads und übernimmt Ergebnisse nur bei
passender aktiver Generation. Beobachtung, Moduszuordnung und Kartenposition
bleiben bei der vorhandenen Zustandsmaschine.

## Abnahme

Vor Umsetzung: unabhängige Prüfung von Befunden und Plan. Nach Umsetzung:
erneuter unabhängiger Review der tatsächlichen Änderungen.

Gezielte Regressionen: Empfehlungswechsel bei unveränderten Skillpunkten;
Aus/An, Neustart und fehlgeschlagene Persistenz; ältere Events/Snapshots;
Vorschau/Verschieben beim Abschalten; verzögerter Augment-Start derselben
Partie; Tiererholung, Sessionwechsel während eines Abrufs und Begrenzung
gleichzeitiger Abrufe.

Pflichtprüfungen: `npm run verify`, `cargo check`,
`cargo test --all-targets --all-features`,
`cargo clippy --all-targets --all-features -- -D warnings` und
`cargo fmt --all -- --check`. Danach lokaler Tauri-Build und Prüfung der
tatsächlich erzeugten Anwendung. Kein automatischer Commit, Push oder Release.

Der unabhängige Vorabreview hat den Skillfehler separat reproduziert und diese
Architektur mit den genannten Race-/Abbruchbedingungen zur Umsetzung empfohlen.
Ein ergänzender Evidenzreview hat fünf statische Fundstellen sowie die relevanten
Blitz-/U.GG-Screenshots abgeglichen. Dies ist keine Abnahme der Implementierung.

Ergebnisse und noch offene native Spielszenarien werden in
[validation.md](validation.md) festgehalten.
