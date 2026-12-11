# Ultimate Timers — Planungsdokument zur gewünschten Memory-Read-Grenzänderung

**Datum:** 2026-10-16 · **Status:** Planung / ADR-Entwurf, keine Implementierungsfreigabe · **Entscheider:** Michel

## 1. Entscheidung, Reichweite und aktueller Auftrag

Michel hat zunächst **„Spielspeicher (blitz_league.dll, Spell-Offsets) für Allies“** gewählt und auf die gezielte Rückfrage **„Grenze ändern: Memory-Read erlauben“** bestätigt. Maßgeblich sind [DECISION-LOG.md, L-12 und L-15](DECISION-LOG.md) (aktuell Zeilen 37 und 40). L-15 begrenzt die Folge ausdrücklich auf dieses separate Planungsdokument mit Risikoanalyse: **keine Implementierung in diesem Auftrag, keine Änderung von CLAUDE.md/D-01 und keine Ult-Karte im Overlay-Tab**.

Damit ist die **Absicht einer künftigen projektspezifischen Ausnahme für verbündete Ult-Cooldowns** dokumentiert. Nicht beschlossen oder hier freigegeben sind ein konkreter Prozesszugriff, Injection, der Einsatz fremder Blitz-Komponenten, Schutzumgehung, ein League-Test oder ein Release. Michels Projektentscheidung ist insbesondere **keine Riot-Genehmigung** und kann deren Regeln oder Vanguard nicht außer Kraft setzen.

**Dieser Auftrag schreibt ausschließlich diese Datei.** Keine Code-, Settings-, Build-, Agentenregel- oder sonstigen Dokumentänderungen; keine Programme/Binaries/Tests ausgeführt, keine neue Binäranalyse und kein League-/Clientzugriff. Bereits vorhandene statische RE-Befunde werden nur auf Architekturebene zusammengefasst. Es folgen bewusst keine kopierbaren Speicheradressen, konkreten Offsets, Aufrufsequenzen oder Loaderanleitungen.

## 2. Was Blitz technisch tut — Architekturebene

Grundlage: [spec-ult-timers.md, §2 / B1–B6, N1–N5 und F1](spec-ult-timers.md). Die ursprüngliche Untersuchung betraf den vorhandenen Blitz-3.0.9-Snapshot, nicht eine während dieses Planauftrags ausgeführte App. Die dortigen Quellenbelege bleiben die technische Referenz; ihre Adressen werden hier nicht reproduziert.

### 2.1 Beobachteter Datenweg

```text
Electron-Spielhandler
  ├─ liest Nutzeraktivierung für Ultimate Timers
  ├─ wählt nativen League-Modulpfad
  └─ übermittelt versionsabhängige dynamische Offsets per IPC-Nachrichtentyp „1000“
        ↓
Native Integration im League-Prozess: blitz_league.dll (Flutter-Pfad)
  ├─ liest Spielobjekte über dynamisch aufgelöste Memberpositionen
  ├─ folgt Spell-Slot-Pointern und nachgelagerten Fähigkeitsobjekten
  ├─ erzeugt Spell-Snapshot mit baseCooldown / expireCooldown
  └─ liest Teamframe-HUDobjekte und deren Geometrie/Sichtbarkeit
        ↓
Snapshot-/Feature-Bridge
        ↓
Flutter-Modelle, Cooldownprovider und Ultimate-Timer-Widgets
```

- **JS-Konfiguration und Modulwahl:** `2026-10-16/Blitz/readable/src/gameHandlers/lol/index.js:84-106,231-235,335-355` sowie `readable/src/injection-manager.js:17-20` belegen Injektionsauswahl, Offsetbeschaffung und Versand. `generateJson("1000", await offsetsData)` bezeichnet die IPC-Nachricht; **1000 ist kein Spell-Slot oder Speicheroffset**. Der Flutter-Pfad verwendet `blitz_league.dll`, der andere Overlaypfad eine andere native DLL. [Spec B5/B6.]
- **Spell-Slot-/Objektzugriff:** Der native Snapshot folgt Slot-Pointern, liest rangbezogene Werte und serialisiert `baseCooldown` sowie `expireCooldown`. Gettermember werden über dynamisch nachgeschlagene Positionen aufgelöst. Das ist keine Live-Client-REST-Antwort und keine Bildschirmerkennung. [Spec N1/N2.]
- **Teilnehmerkontext:** Die Snapshotlogik iteriert Objekte und transportiert unter anderem Team und Spellslot. Ein breiter Snapshot ist **nicht** bereits der Nachweis, dass die UI gegnerische Ults anzeigt. [Spec N3.]
- **HUD und Darstellung:** Native Logik sucht den Teamframe-Ultindikator im HUD-Objektbaum, prüft Sichtbarkeit und erstellt ID-/Rechteckdaten. Ein aktiviertes Feature veröffentlicht diese Daten an die nachgelagerte Darstellung. Auch diese Geometrie stammt aus Objektspeicher, nicht WGC. [Spec N4/N5.]
- **Hook-/Injection-Kette:** Die JS-Injektionsauswahl bindet das native Spielmodul in die Overlay-/Spielintegration ein; Hook-/Renderintegration und Spieldatenabgriff sind dabei **getrennte Funktionen**. Die vorliegenden Stellen beweisen keinen bestimmten Spell-Cast-Hook. Nicht aus der Existenz eines DirectX-Hooks auf eine konkrete Cooldown-Erhebungsmethode schließen. [Spec B5/B6, N1–N5; ergänzend [spec-fullscreen.md](spec-fullscreen.md), §§3/9.]
- **Flutter:** Snapshot-, Ult-Cooldownprovider- und Timerwidgetnamen sind im AOT-Paket belegt. Der vollständige Dart-Datenfluss, der genaue Ally-Filter, Rundung, Sonderfälle und Surrender-Verhalten wurden nicht rekonstruiert. [Spec F1.]

**[INFERENCE]:** Blitzs beobachteter Integrationsweg kann echte Spielobjektwerte und deren HUD-Anker zusammenführen und ist deshalb semantisch etwas anderes als ein aus Basis-CD und angenommenem Cast berechneter Timer. Dass Daten unmittelbar gelesen werden, garantiert aber weder Vollständigkeit noch aktuelle Gültigkeit oder eine erlaubte Erhebung.

**Unbekannt:** tatsächliche heutige Riot-Zulassung/Übergangsberechtigung des konkreten Blitz-Builds, aktuelle Laufzeitqualität und ein für Companion unterstützter Integrationsvertrag. Ein ausgeliefertes und signiertes Fremdprogramm ist kein Nachweis, dass ein anderes Produkt dieselbe Zugriffsmethode verwenden darf.

## 3. Riot-Regeln und Risikoanalyse

Quellen wurden für diesen Dokumentauftrag aus den folgenden Primärseiten gelesen. Zitate bleiben im englischen Original; Bewertungen werden davon getrennt.

### 3.1 Aktuelle Speicherzugriffsregel: Block ab 06.10.2026

**R1 — Riot Support, 29.09.2026:** [Game Memory Access Removed for Third Party Apps](https://support.riotgames.com/en-us/riot/performance/game-memory-access-removed-for-third-party-apps).

> Starting October 6, 2026, Riot will begin proactively preventing **game memory access by default for all unknown third-party applications,** for all titles, including League, TFT, and VALORANT. For known and currently approved tools, we will have an extended grace period until April 2027, after which time, they will need to have switched to the official APIs.

Die Seite beschreibt als Ziel:

> […] by preventing memory access universally and moving all remaining 3rd party applications onto the official API as the only allowed mechanism for retrieving game data.

**Bewertung:** Für Companion ist weder der Status als „known and currently approved“ noch eine konkrete Übergangsberechtigung belegt. Deshalb **nicht bis April 2027 als frei nutzbare Frist planen**. Die Regel betrifft Memory-Read als Erhebungsmethode unabhängig davon, ob die gewünschte Anzeige nur Verbündete betrifft. Für diese Produktplanung ist die Quelle stärker als die Annahme „Allies sind sichtbar, also darf der Speicher gelesen werden“. [R1.]

**Präzision:** R1 sagt selbst, dass Riot früher manche Memory-Nutzungen für Tracker/Overlays/Mods zuließ. Daher wäre die rückwirkende Aussage „jeder Memory-Read war immer ausnahmslos verboten“ unzutreffend. **Jetzt** folgt aus der aktuellen Regel jedoch kein zulässiger neuer Companion-Memorypfad; eine spezifische Ausnahme ist nicht belegt. [R1.]

### 3.2 DevRel 2024: keine Vanguard-Allowlist als Beschaffungsstrategie

**R2 — Riot Developer Relations, aktualisiert 18.04.2024:** [Vanguard](https://support-developer.riotgames.com/hc/en-us/articles/28021427366163-Vanguard); gleicher Inhalt unter [Developer FAQ / Vanguard](https://developer.riotgames.com/docs/faqs#vanguard).

> External tools reading memory will no longer work, and you’ll need to change methods.

Auf die Frage nach einer Allowlist:

> No - There is absolutely no allow list for Vanguard. If you expect your tool will be impacted, it is up to you to redevelop it to account for Vanguard’s restrictions. If this isn’t possible, this means the tool is unfortunately not something that will be allowed.

**Einordnung der Chronologie:** R1 aus 2026 beschreibt eine engere, befristete Gruppe bekannter und bereits genehmigter Tools; R2 aus 2024 ist deshalb nicht als Beweis zu verwenden, dass eine solche Übergangsgruppe niemals existieren könne. Umgekehrt belegt R1 **keinen offenen Zulassungsweg für einen neuen Memory-Reader**. DevRel weist außerdem darauf hin, Beziehungen anderer Riot-Teams nicht beurteilen zu können. Keine der Seiten verleiht Companion ein Zugriffsrecht oder eine Ban-Garantie. [R1/R2.]

### 3.3 Game Integrity: Ally-Funktion ist nicht gleich erlaubte Erhebungsmethode

**R3 — Riot Developer Portal:** [LoL / Game Integrity](https://developer.riotgames.com/docs/lol#developer-api-policy_game-integrity).

> Products must not use or incorporate information not present in the game client that would give players a competitive edge (e.g., automatically or manually allowing tracking enemy ultimate cooldowns), especially when such data is not already accessible through regular gameplay.

> Products cannot create an unfair advantage for players, like a cheating program or giving some players an advantage that others would not otherwise have.

**Beobachtung:** Der spezifische Ult-Timerbeispielsatz nennt **Enemy**, nicht Allied. Daraus darf weder ein explizites Ally-Timerverbot noch eine ausdrückliche Genehmigung von Ally-Memory-Read konstruiert werden. Die Fragen sind getrennt:

1. **Inhalt:** Was weiß bzw. sieht der Spieler regulär über verbündete Ultimates?
2. **Erhebung:** Darf Companion es über Spielspeicher statt der vorgesehenen Schnittstellen beziehen?
3. **Verarbeitung:** Fügt eine exakte Zahl, Fortschreibung oder Sonderfallauswertung unbekannte Informationen hinzu?

R1 begrenzt die Methode; R3 begrenzt Inhalt und Vorteil. Michels Zustimmung kann nur die **interne Projektregel** betreffen. Gegnerische Ult-Timer bleiben auch nach einer etwaigen Ally-Ausnahme ausgeschlossen, automatisch wie manuell; siehe [spec-ult-timers.md §4 / P1–P3](spec-ult-timers.md).

### 3.4 Third-Party-Richtlinien und Account-Risiko

**R4 — Riot Support:** [Third Party Applications](https://support.riotgames.com/en-us/riot/events/third-party-applications), Seitenstand 10.02.2025.

> We only take issue with applications that **impede the competitive nature of our games** or **violate any of our terms of service or policies**.

> If an application offers any unauthorized services, continuing to use it may still result in the loss of your account.

R4 nennt absichtliche Policyverstöße als Grund für eine Untersuchung bis hin zur Abschaltung einer App; Sanktionen bei schädlichen Anwendungen können bis zur dauerhaften Accountsperre reichen. Das ist **keine** gemessene Ban-Wahrscheinlichkeit für diesen noch nicht existierenden Ally-Reader.

Zugleich sagt die neuere R1 ausdrücklich:

> No. This change does not result in bans by itself—it just blocks unauthorized tools from interacting with the game client.

**Bewertung:** **Blockierung allein ≠ Ban.** Eine pauschale Aussage „ein fehlgeschlagener Zugriff bannt den Account“ wäre unbelegt. Ebenso unbelegt wäre „Ally-only / read-only / Custom Game / Testaccount ist bansicher“. Es gibt keine verifizierte Account-Sicherheitszusage für eine neue, nicht genehmigte Companion-Memoryintegration. Ein Testaccount begrenzt allenfalls den beabsichtigten Kontoeinsatz; er erteilt keine Riot-Erlaubnis und ist keine nachgewiesene Sicherheitsisolation. [R1/R4.]

**R5 — Riot, 22.08.2024:** [/dev: Vanguard x LoL Retrospective](https://www.leagueoflegends.com/en-us/news/dev/dev-vanguard-x-lol-retrospective/), Abschnitt „Click Lag or FPS Drops“:

> […] now that the game is protected by Vanguard, these operations will inevitably fail. We outright don’t want things interfering with the game, so the blocking behavior is 100% intended.

Der Absatz betrifft Read-Handles und Notification-Hooks fremder Apps. Er warnt auch vor aggressiven Wiederholungen fehlgeschlagener Windows-Zugriffe. **Folgerung für den Plan:** Ein Zugriffsblock ist eine Stopbedingung, kein Auftrag, eine andere Zugriffsmethode zu entwickeln. [R5.]

### 3.5 Projektvertrauen und Wartung

| Risiko | Konkrete Grundlage | Konsequenz / empfohlene Behandlung |
|---|---|---|
| **Bruch des Vertrauensversprechens** | `CLAUDE.md:9-14`: „Vanguard-sichere“, „Strikt read-only“, „Kein Memory-Read“, „nicht verhandelbar“. `README.md:783-786`: speicherlesende PRs werden abgelehnt; Vanguard-Sicherheit vor Features. `AGENTS.md:3-8` verweist auf CLAUDE und wiederholt die Grenze. | Die technische Bedeutung „liest nur“ darf das bestehende Produktversprechen nicht umdefinieren: Dort ist Memory-Read ausdrücklich ausgeschlossen. Eine spätere Ausnahme müsste offen und konsistent kommuniziert werden; „Vanguard-sicher“ wäre keine belastbare Zusicherung für den neuen Pfad. |
| **Erweiterung eines Rendererprivilegs** | `docs/DECISIONS.md:521-532`, D-65 erlaubt nur begrenzte Darstellungssnapshots und unveränderte Quellen, keine verborgenen Zustände oder Schutzumgehung. L-13 wählt inzwischen Fenster/Borderless statt weiterem League-Renderer. | D-65 nicht als stillschweigende Ally-Memory-Read-Erlaubnis verwenden. Eigenständige ADR nötig; Fullscreenentscheidung nicht wieder öffnen. |
| **Patch-/Layoutabhängigkeit** | Blitz fordert dynamische Offsets an und übermittelt sie nach der Injection; N1–N4 lesen aufgelöste Spiel-/HUDmember. [Spec B5, N1–N4.] | **[INFERENCE]:** Wartung pro unterstütztem Build und Änderungen an Objekt-/Spell-/HUDmodellen; falsche Zuordnung kann plausible, aber falsche Timer erzeugen. Keine Schätzung als stiller Fallback; unbekannt muss leer bleiben. Aufwand und Ausfallrate sind ungemessen, keine Aufwandstage erfinden. |
| **Sonderfälle und Wahrheit der Anzeige** | Vollständiger Flutter-Filter, Zeitbasis, Rang-/Recast-/Resetbehandlung unbekannt; Live Client liefert diese Restwerte nicht. [Spec §2, §4.] | Die bloße Erreichbarkeit eines Zahlenfeldes ist keine End-to-End-Abnahme. D-04 bleibt auch bei gewünschter Datenquellenausnahme erhalten. |
| **Native Instabilität / zusätzlicher Integrationsumfang** | Blitzs Lösung umfasst Prozessintegration, native Modelle und Bridge, nicht nur ein UI-Modul. [Spec B5/B6, N1–N5.] | **[INFERENCE]:** Zusätzliche Crash-/Kompatibilitäts- und Supportfläche. Kein Copy/Paste fremder DLLs; ein funktionierender eigener Harness würde keine Riot-Kompatibilität beweisen. |
| **Policy-Lebensdauer** | R1 fordert selbst für die Übergangsgruppe die Migration zu offiziellen APIs bis April 2027. | Eine neue Memory-Lösung wäre selbst bei technischer Machbarkeit kein nachgewiesen tragfähiger Produktpfad. Keine Übergangsausnahme eines Wettbewerbers übertragen. |

### 3.6 WinError-5-Befund: bekannte Grenze, kein neuer Versuch

`native-overlay/README.md:76-103` dokumentiert den **einzigen** League-Versuch vom 10.10.2026 und diese Ausgabe:

```text
native League operation stage=module-enumeration WinError=5 (DLL remains resident after stop)
```

Gesichert laut Dokumentation: `OpenProcess` war erfolgreich; danach trat im Abschnitt `module-enumeration` eine Zugriffsverweigerung auf. Dieses Stage-Label wird mehrfach vor und nach möglichem DLL-Laden bzw. bei der Exportauflösung verwendet. **Nicht gesichert:** welcher Einzelaufruf scheiterte, ob eine DLL geladen wurde oder ob Vanguard die konkrete Ursache war. Hookstart und native League-Ausgabe wurden nicht bestätigt; der resident-Hinweis ist generischer Stoptext. Der eigene Fullscreen-Harness ist ein getrennter Nachweis.

**[INFERENCE]:** R1/R5 sind mit einer Anti-Cheat-bedingten Verweigerung vereinbar; sie beweisen die Kausalität dieses Logs nicht. Ein Memory-Reader ist hier ebenfalls nicht getestet. **Kein erneuter Zugriff zur Bestätigung**, keine erweiterten Rechte, kein alternativer Loader, kein Ausweichpfad über Treiber, Tarnung, früheren Zugriff oder Änderung von Vanguard. Diese Beschränkung wird durch L-15 nicht aufgehoben.

## 4. ADR-Entwurf — D-69 „Ult-Timer“

**Status:** proposed, nur in diesem Planungsdokument; **nicht** in `docs/DECISIONS.md` übernommen.  
**Datum:** 2026-10-16. **Entscheider:** Michel; Implementierung und Tests benötigen einen separaten Auftrag.

### Kontext

Michel wünscht nach L-12/L-15 verbündete Ultimate-Cooldowns aus Spielspeicher. Die bisherige Produktgrenze schließt Memory-Read aus; D-65 autorisiert nur Darstellung. Blitz zeigt einen nativen Integrationsweg, aber keine auf Companion übertragbare Riot-Genehmigung. R1 blockiert unbekannte Memory-Tools bereits und fordert API-Migration selbst für bekannte genehmigte Übergangstools.

### Dokumentierte Absicht und vorgeschlagene Entscheidung

**Absicht:** Michel möchte eine eng begrenzte Projektregel-Ausnahme für **Ally-Ult-Cooldowns**, keine allgemeine Öffnung aller Spieldatenquellen.

**Empfehlung des Analysten:** **Diese Ausnahme derzeit nicht operationalisieren.** D-01-/D-65-Grenze in Kraft lassen, exakte Ally-Memory-Timer zurückstellen und als Gegenvorschlag einen separat beauftragten **Ally-Ult-Status aus sichtbaren Teamframes per WGC** anbieten. Keine numerische Restzeit aus Farbe/Ringwinkel oder theoretischer Basis-CD erfinden. Einen API-Datenbedarf kann der Produkteigner über Riot klären; das ist keine Zusage, dass Riot neue Daten oder eine Ausnahme bereitstellen wird. [R1–R5; Spec §11.]

Die Empfehlung dokumentiert einen begründeten Gegenvorschlag, **keine stillschweigende Rücknahme von Michels gewünschter Richtung**. L-15s geltende Folge bleibt zunächst ausschließlich Planung.

### Optionen und Abwägung

| Option | Nutzen | Nachteile / Entscheidungsvorbehalt |
|---|---|---|
| **A — Gewünschter Ally-Memory-Read** | **[INFERENCE]:** Könnte bei korrektem, zulässigem Integrationsweg echte numerische Cooldownwerte statt Schätzungen liefern; nahe an Blitz-UX. | Aktuell kein belegter zulässiger Zugriffsweg; R1-Block und Migrationserfordernis, WinError-5-Vorbefund, Patchwartung, Vertrauensbruch. **Nicht zur Implementierung empfohlen; kein technischer Umsetzungsplan hier.** |
| **B — Ally-Status per WGC** | Bereits sichtbares „bereit / nicht bereit / ungelernt“ wiedergeben, ohne Objekt-/Prozessspeicher. Passt zum bisherigen Quellenmodell und zur Portrait-UX. | Kein exakter universeller Sekundentimer; visuelle Referenzen, Zuordnung und Fehlersicherheit müssen erst in einem getrennten Auftrag belegt werden. **Empfohlen als Alternativangebot**, keine pauschale Riot-Zertifizierung. |
| **C — Offiziellen Datenvertrag abwarten / Datenbedarf bei Riot anfragen** | Vermeidet eine neue nicht unterstützte Memory-Abhängigkeit; entspricht R1s Migrationsrichtung. | API-Verfügbarkeit, Umfang und Zeitpunkt unbekannt; heute keine exakten Ally-CDs im dokumentierten Live-Client-Vertrag. **Empfohlen für numerische Parität**, bis dahin keine solche Funktion versprechen. |
| **D — Feature weiterhin nicht anbieten** | Keine neue Risiko-/Wartungsfläche, ehrlicher Produktumfang. | Keine Blitz-Parität. Sachgerechter Zustand, solange B nicht beauftragt oder A/C nicht legitimiert sind. |

### Nichtoptionen

- Gegnerische Ult-Timer, auch manuell/OCR-basiert, bleiben ausgeschlossen [R3; Spec §4 / P3].
- „Eigene/verbündete Basis-CD + Haste + angenommener Cast“ ist kein gleichwertiger Exakttimer [Spec §6/§11; D-04].
- Schutzumgehung, fremde Identität/Signatur nachahmen, unbekannte Drittloader oder Wiederholung des verweigerten League-Zugriffs sind keine zulässigen Implementierungsalternativen [R1/R2/R5; D-65].

### Folgen einer später ausdrücklich angenommenen Ausnahme

Eine rein interne Annahme von A würde **nur** die Projektregel ändern, nicht Riot-Regeln oder Zugriffsrechte. Sie wäre klar auf verbündete Ultwerte zu begrenzen; keine zusätzliche Gegner-/Fog-/Camp-/sonstige Spielzustandsquelle. Der Schutzumgehungsausschluss bleibt unverändert. Ohne bestätigten zulässigen Integrationsweg bleibt der technische Status **no-go**. Aussagen über Risikofreiheit, Ban-Sicherheit oder Wettbewerberparität wären weiterhin unzulässig.

## 5. Welche Dateien eine echte Grenzänderung betreffen würde — hier unverändert

| Datei / Stelle | Erforderliche spätere Klarstellung |
|---|---|
| `CLAUDE.md:9-24` | Nicht verhandelbare Quellen-/Memory-Regel, pauschales „Vanguard-sicher“ und Renderer-Ausnahme gegeneinander abgrenzen. Ggf. enge D-69-Ausnahme und verbleibendes Verbot festhalten; keine offene Generalvollmacht. |
| `AGENTS.md:3-8` | Verweis auf CLAUDE sowie Kurzfassung derselben Grenze konsistent halten. Keine still abweichende Agentenfreigabe. |
| `docs/DECISIONS.md`, D-01 `:14-19` | Historische Read-only-Entscheidung erhalten, eine spätere angenommene Ausnahme ausdrücklich referenzieren; nicht die Entstehungsgeschichte umschreiben. |
| `docs/DECISIONS.md`, D-65 `:521-532` | Rendererprivileg bleibt von Datenquellenausnahme getrennt. Kein „D-65 erlaubt nun allgemein Spielspeicher“. L-13s Fenster-/Borderlessentscheidung nicht überschreiben. |
| `docs/DECISIONS.md`, neuer D-69-Eintrag | Erst nach ausdrücklicher Entscheidung aus dem Entwurf einen angenommenen oder abgelehnten ADR machen, Bedingungen und Datum dokumentieren. D-04s Ehrlichkeitsregel bleibt bestehen. |
| `README.md:783-786`, Sicherheits-/Overlayhinweise | Öffentliches „Speicher lesen wird abgelehnt“ mit tatsächlichem Umfang vereinbaren; bei einer Änderung verbleibende Risiken und keine Riot-/Vanguard-Garantie offenlegen. |
| `docs/research/overlays/2026-10-16/DECISION-LOG.md`, L-12/L-15 und spätere Entscheidung | Planungszustimmung nicht mit Implementierungsfreigabe vermischen. Einen neuen Folgeentscheid ergänzen statt L-15 rückwirkend als Implementierungsauftrag umzudeuten. |
| `spec-ult-timers.md` und spätere Umsetzungstickets | Eine spätere Änderung des **Projektstatus** klar ergänzen; Binärbefunde und Riot-Regeln dadurch nicht verändern. Kein Code-/UI-Ticket aus diesem Planauftrag ableiten. |

**Diese Liste ist eine Auswirkungsanalyse, keine Erlaubnis, diese Dateien jetzt zu ändern.** Ausführbare Code-/Dateischnittstellen werden absichtlich nicht entworfen.

## 6. Voraussetzungen vor jeder möglichen Implementierung

Alle Bedingungen sind vorgeschlagene **Gates**, nicht erledigte Schritte. Einige sind zurzeit nicht erfüllt. „Weiter planen“ darf nicht automatisch „League ausprobieren“ bedeuten.

1. **Ausdrückliche schriftliche Freigabe des endgültigen D-69-Textes durch Michel:** konkrete Auswahl A/B/C/D, ausschließlich Ally-Scope, bekannte Risiken, keine Gegner-/Zusatzdaten, kein Schutzbypass. L-15 reicht nur für dieses Planungsdokument; es ersetzt diese Freigabe nicht.
2. **Belegter zulässiger Anbieter-/Riot-Integrationsweg:** Für A muss eine auf Companion und den tatsächlichen Datenweg anwendbare schriftliche Riot-Klärung oder ein dokumentierter unterstützter Mechanismus vorliegen. Weder API-Key, Code-Signing, Custom Game noch eine vermutete Wettbewerberausnahme erfüllen das. Ohne solchen Nachweis und angesichts R1 **keine Implementierung am League-Prozess**. Falls Riot die Daten nicht freigibt, B/C/D wählen, keinen Umweg suchen.
3. **Getrennter, expliziter Folgeauftrag:** Eigentümer, zulässige Arbeiten, Abnahme, betroffene Dateien und harte Stopgrenzen festlegen. Kein automatisches Erweitern des jetzigen Overlay-Auftrags oder Wiedereinführen der Fullscreen-Injection entgegen L-13.
4. **Vertrauens-/Regelwerk konsistent ändern, bevor Code darauf basiert:** die einschlägigen Dateien aus §5 im ausdrücklich autorisierten Folgeauftrag anpassen; insbesondere keine „Vanguard-sicher“-Zusicherung für einen nicht genehmigten Prozesszugriff. D-04 bleibt unverändert maßgeblich.
5. **Zunächst nur eigenes, nicht Riot gehörendes Testprogramm bzw. offline bereitgestellte Daten:** Datenvertrag, fehlende/falsche/alte Werte, Teamzuordnung und UI ohne League-Kontakt konzipieren und prüfen. Das wäre ein separater Testauftrag, keine Aufforderung zur Ausführung jetzt. Ein Erfolg ersetzt Gate 2 nicht.
6. **Separater Testaccount und punktgenaue Testautorisierung vor jedem eventuell zulässigen Riot-Laufzeittest:** rechtmäßig eigener Account, keine geteilten/gekauften Konten; kein Hauptaccount, keine Ranked-/öffentliche Partie. Ort, Spielmodus, betroffene Teilnehmer, Version und Aktion müssen ausdrücklich autorisiert sein. **Testaccount/Custom Game macht unerlaubte Software nicht erlaubt und garantiert keine Isolation oder Ban-Sicherheit.** Ohne Gate 2 überhaupt kein solcher Test.
7. **Zugriffsverweigerung beendet den Lauf:** kein erneuter League-Versuch zur Reproduktion des bekannten WinError 5, keine alternativen Rechte-/Loader-/Schutzmaßnahmen. Ein etwaiger neuer autorisierter Unterstützungsweg müsste zuerst dokumentiert sein; dieses Dokument erlaubt keinen weiteren Probezugriff.
8. **Kein Release allein nach lokalem Funktionieren:** vor Verteilung erneuter Policy-/Vertragsabgleich, klare Nutzerinformation und ausdrücklich freigegebene Abnahme. Keine öffentliche Freigabe und keine Kontozugriffszusage aus einem erfolgreichen Einzeltest ableiten.

## 7. Ergebnis und offene Voraussetzungen

**Ergebnis:** Die gewünschte Grenzänderung ist nachvollziehbar dokumentiert, aber **nicht umgesetzt**. Blitzs Architektur ist auf hoher Ebene beschrieben; ein unterstützter Companion-Zugang ist daraus nicht ableitbar. Die aktuelle Riot-Regel spricht gegen einen neuen Memory-Reader; die historische Allowlist-Aussage und die neuere Übergangsgruppe wurden nicht unzulässig gleichgesetzt. Blockierungs- und Bannrisiko sind getrennt behandelt, ohne Wahrscheinlichkeiten zu erfinden.

**Offen:** endgültiger D-69-Entscheid nach Risikoabwägung, produktspezifischer zulässiger Integrationsnachweis, separater Folgeauftrag und ggf. ausdrücklich autorisierte Testbedingungen. Für den Gegenvorschlag fehlen aktuelle autorisierte visuelle Referenzen und ein beauftragter WGC-Quellenvertrag. Keine dieser Lücken wird durch zusätzliche Speicheradressen oder einen neuen Zugriffstest gelöst.

**Empfehlung:** Ally-Status per sichtbarem WGC-HUD als Alternative anbieten; numerische Parität nur über einen tatsächlich genehmigten/offiziellen Datenvertrag weiterverfolgen. Bis dahin bleibt der Produktpfad für Memory-Read **nicht freigegeben**.
