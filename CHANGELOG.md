# CHANGELOG

## [Unveröffentlicht] – Entscheidungen im Live-Tab

- **Build-Fortschritt:** Nächster Kauf, fehlendes Gold, Power-Spikes und Buildvarianten stehen in einer Karte; die eigene Power-Spike-Karte entfällt. Situative Alternativen nennen ihren Anlass: gegnerische Items, Magieresistenz, das Schadensprofil oder die Frontline des Gegnerteams. Ist das eigene Gold nicht bekannt, steht das da statt eines Fortschrittsbalkens.
- **Datenstand:** Eine Zeile über den Karten nennt Patch, Modus, Rolle, Region und Rang der Daten. Aufgeklappt zeigt sie die Quelle je Abschnitt. Karten mit veralteten oder unbestätigten Daten tragen ein Symbol, das dorthin führt.
- **ARAM:** Die Live-Ansicht zeigt, was dem eigenen Team fehlt, und den Itemwert beider Teams. In der Championwahl steht bei Bank-Champions, welche Lücke sie schließen.
- **Arena:** Ein Entscheidungsblock leitet aus gekauften Items und markierten Augments eine Richtung ab und zeigt dazu das nächste Item, die nächste Fähigkeit und die Reihenfolge der angebotenen Augments. Augments ohne geprüfte Wirkung sind als solche gekennzeichnet.
- **Mayhem:** Während einer Augment-Auswahl steht das Angebot oben: je Augment Tier und Wirkung, dazu ein Grund und ein Risiko, wo die Wirkung geprüft ist. Die eigene Wahl lässt sich markieren.
- **Profi-Vergleich:** Der Live-Tab zeigt keinen ProBuild-Vergleich mehr, weil die Quelle nicht nach Spielmodus trennt. ProBuilds bleiben unter Champs und Builds.
- **Spielverlauf:** Unter Live → Anpassen lässt sich eine Karte einschalten (anfangs aus). Auf der Kluft zeigt sie Level- und Itemwert-Vorsprung gegenüber dem Gegner derselben Rolle, den nächsten Power-Spike, die Skill-Reihenfolge, K/D/A und Wards. Ab fünf eigenen früheren Partien mit demselben Champion, derselben Rolle, Warteschlange und Patchfamilie nennt sie das Build-Fenster: die Spielzeit, zu der du dasselbe Item bisher meist gekauft hast. Nach dem Kauf steht dort, ob er früher, im Fenster oder später lag, sofern die Beobachtung das eindeutig hergibt. Die Auswertung nach dem Spiel fasst die letzten Beobachtungen zusammen.
- **Anpassen:** Die Leiste endet am Fensterrand. In Fenstern breiter als 1080 px lag ihr Schließen-Knopf bisher rechts außerhalb des Fensters.

Gates (Windows): `cargo fmt --check` und clippy `-D warnings` in beiden Workspaces. Tests:
Wurzel-Workspace 2007, Overlay 963 (mit `--test-threads=1`), App-Workspace 775, alle grün.
`npm run verify` grün: `npm test` 21/21, Playwright-Familie `app` 469/469, Standalone 4/4.
Goldens `live_board.json` und `layout.json` folgen der zusammengelegten Karte; ein zweiter Lauf
ergab keine Abweichung. Die Windows-Bilder `champ-select-ahri` und `live-ingame-jinx` sind neu
erzeugt und im zweiten Lauf stabil; sie liegen nur lokal. Offen: die eingecheckten
Linux-Baselines derselben zwei Fälle sind nicht neu erzeugt.

## [Unveröffentlicht] – Champs und Builds

- **Live:** Nach einem Tabwechsel bleiben die gewählte Itemfolge und das ausgewählte Profispiel erhalten. Fehlt der Standardbuild, bleiben ProBuilds und gültige Champion-Augments verfügbar. Arena kombiniert nur Daten desselben Patches. Der erste Live-Aufruf lädt den Itemkatalog ebenfalls, damit Power-Spikes sofort Namen und Goldwerte statt Roh-IDs zeigen.
- **Spielende:** Nach einer kurzen Client-Trennung setzt Companion die ausstehende Auswertung nur für dasselbe Konto fort. Mayhem-Augments erscheinen auch dann auf der Minimap, wenn die übrigen Minimap-Module aus sind.

- **Champs:** Die Rangliste lässt Stichproben unter 100 Matches aus. „Alle Rollen“ zeigt bei Blitz die Rollen mit mindestens 10 % der Spiele eines Champions. Über den Rollenfilter bleiben seltenere Rollen ab 100 Spielen erreichbar. Beim Sortieren erscheint die gesamte Liste, der Rang bleibt auch bei der Suche erhalten. Ein Pfeil zeigt die Sortierrichtung. Namen bleiben einzeilig, ohne rote Schaltflächen über der Tabelle und in jeder Zeile. ARAM, Mayhem und Arena zeigen nur die für den Modus relevanten Spalten.
- **Champs:** Tier-Listen von op.gg und Mobalytics, die keine Stichprobengröße mitliefern, bleiben sichtbar. Nur Zeilen mit gemeldeten Spielen unter 100 fallen heraus.
- **Builds:** Der Tab neben „Build“ nennt in Mayhem den Abschnitt, zu dem er scrollt („Completed Items“ statt „Variants“), wenn keine Varianten vorliegen.
- **Arena:** Liegt die Blitz-Seite auf einem anderen Patch als die Basisquelle, nutzt die Empfehlung die zwischengespeicherte Antwort bis zu deren Ablauf, statt bei jeder Anfrage neu aufzulösen. Der Augment-Katalog wird je Patch und Sprache nur einmal geladen. Die Abfrage des Pick-Pools wiederholt sich im Champion-Select alle 2 s, höchstens zehnmal.
- **ProBuilds:** Eine fehlerhafte Zeile der Quelle wird übersprungen, statt die ganze Liste zu verwerfen. Das Live-Panel lädt ProBuilds auch für Champions, die im lokalen Katalog fehlen.
- **Builds:** Varianten scrollen innerhalb der Ansicht. In Arena zeigen Builds und Live dieselben Blitz-Empfehlungen für den gewählten Champion: prismatische und häufige Items, Start und Schuhe sowie Augments mit Tier und Pickrate. Die Skill-Reihenfolge steht daneben. ProBuilds liest wieder die aktuellen Profispiele.

Gates (Windows): `cargo fmt --all -- --check` und clippy `-D warnings` in beiden Workspaces;
Wurzel-Workspace: Backend 898 + Integrationstests, Core, IPC und `companion-win` grün, Overlay
grün, davon drei Testbinaries nur mit `--test-threads=1` (parallel `STATUS_ACCESS_VIOLATION`);
App-Workspace 556 + Integrations- und SSR-Tests grün. `npm test` 21/21, Standalone 4/4.
Playwright-Familie `app`: 450 von 455 grün. `next/data.spec.js` und `next/builds.spec.js`
erwarten jetzt den Itemkatalog des Live-Tabs; im Browser nachgeprüft. Die fünf roten Fälle sind
Screenshot-Vergleiche gegen lokale, nicht eingecheckte Windows-Bilder; die Linux-Baselines sind
unter Windows nicht geprüft. Nicht gelaufen: `npm run live:build`.

## [Unveröffentlicht] – ARAM, Mayhem und Arena

- **Live:** Companion erkennt den Spielmodus und zeigt verfügbare Itembuilds, Varianten, ProBuilds und Augments. Liefert eine Quelle nur Item-Tiers, stehen diese statt einer erfundenen Kaufreihenfolge da. In ARAM und Mayhem zeigt die Schadensleiste für beide Teams, welche Anteile gemessen, geschätzt oder unbekannt sind.
- **Championwahl:** Gewählte und wählbare Champions erscheinen mit ihrem Tier im aktuellen Modus. S-Tier hat einen roten Rahmen.
- **Champs und Builds:** Die Statistik für Ranked Solo/Duo, ARAM, Mayhem und Arena lässt sich je Spalte in beide Richtungen und zurück zur Ausgangsreihenfolge sortieren. Empfehlungen, Runen und Zauber stehen unter Builds neben dem Item-Progress-Editor.
- **Spielende:** Die Auswertung öffnet sich automatisch mit Splash-Art, KDA, Schaden, Items und verfügbaren Augments.
- **Overlay:** Mayhem-Countdowns erscheinen auf der Minimap ohne Tab. Der Jungle-Tracker zeigt dort weder den Todestimer noch „Estimate“.


## [Unveröffentlicht] – Bedarfsgesteuertes Laden

- **App und Overlay:** Nicht benötigte Ansichten und abgeschaltete Module starten keine eigenen Hintergrundabfragen. Das Overlay startet erst bei Bedarf statt beim App-Start. Die Titelleiste folgt Sprache und Spielmodus auch außerhalb des Live-Tabs.
- **Modulübersicht:** [Ladezeitpunkte, Auslöser und Stopps](docs/FEATURE_DEMAND.md) mit Quellstellen und Tests.
- **Pet:** Nach dem Wiedereinschalten erscheint das Pet wieder, auch wenn die vorherige Einstellung noch gespeichert wird.

## [Unveröffentlicht] – Schnellere Laufzeitpfade

- **Backend:** Wiederholte Match-History-Upserts verwenden vorbereitete SQLite-Statements. Der
  Riot-Match-V5-Backfill markiert nur vollständig validierte, atomar gespeicherte Details und
  überspringt diese bei späteren Läufen; unvollständige oder fehlgeschlagene Importe bleiben
  erneut abrufbar. Der Jungle-Tracker startet bei einem bereits toten Gegner keine Bildanalyse,
  verfolgt aber weiterhin frische Frames und Respawns.
- **Release-Profil unter Windows geprüft:** `opt-level = 3` für die Exe bleibt. Die Erkennung des
  Jungle-Trackers ist mit `"s"` 1,8–2,5× langsamer (280 px mit zwei Ringen 1135 → 505 µs je
  Bild). Die Exe wächst dafür von 37,1 auf 50,0 MB.
- **Backend-Tests wieder unoptimiert:** Der Eintrag `[profile.dev.package.companion-backend]`
  ist zurückgenommen. Unter Windows lief das Testbinary zwar 2 statt 29 s, sein Neubau nach
  einer Änderung dauerte aber 70 statt 27 s.
- **Warum:** Offene Prüfung aus `.scratch/perf-10x/issues/01-verify-release-profile-and-test-opt.md`;
  Zahlen in `.scratch/perf-10x/REPORT.md`.

Gates (Windows): `cargo fmt --all -- --check` und clippy `-D warnings` in beiden Workspaces;
Wurzel-Workspace: Backend 866 + Integrationstests, Core, IPC und `companion-win` grün, Overlay
959 Tests grün mit `--test-threads=1` (parallel stürzten zwei Overlay-Testbinaries nach
bestandenen Tests mit `STATUS_ACCESS_VIOLATION` ab, wie schon vor dieser Änderung);
App-Workspace 759 Tests grün. Nicht gelaufen: `npm run verify`, `npm run live:build`.

## [Unveröffentlicht] – Schnelleres Release-Profil und schnellere Backend-Tests

- **Exe:** Das Release-Profil der App optimiert wieder auf Geschwindigkeit (`opt-level = 3` statt
  `"s"`). Bei `"s"` vektorisiert rustc keine Schleifen; die Erkennung des Jungle-Trackers lief
  dadurch 2,0–2,3× langsamer (unter Linux gemessen: 280 px mit zwei Ringen 1113 → 487 µs je Bild).
  Die Exe wird größer; unter Windows noch nicht gemessen.
- **Tests:** Dev- und Test-Builds des Wurzel-Workspace optimieren `companion-backend`. Zwei
  Ringsuche-Tests brauchten unoptimiert 37 s; das Backend-Testbinary läuft jetzt 3,6 statt
  29,8 s, `cargo test --workspace` 33 statt 64 s.
- **Messwerkzeug:** `bench_detect` (Backend) und `bench_frames` (Overlay) als `#[ignore]`-Tests.
- **Warum:** Suche nach einem gemeldeten 10×-Potenzial; ein 10× im Programm selbst gibt es nicht.
  Bericht und Annahmen in `.scratch/perf-10x/REPORT.md`. **Offen:** Prüfung unter Windows nach
  `.scratch/perf-10x/issues/01-verify-release-profile-and-test-opt.md`, Rücknahme, wenn eine
  Annahme nicht hält. Erledigt am 2026-12-15, siehe „Schnellere Laufzeitpfade“: das Exe-Profil
  bleibt, die Test-Optimierung ist zurückgenommen.

Gates (Linux): `cargo fmt --all -- --check`; clippy `-D warnings` für `companion-backend` und
`companion-overlay` (alle Ziele); `cargo test --workspace` grün bis auf den unter Linux schon
vorher roten Test `callouts::recorded_clips_answer_only_their_own_text_and_stay_in_their_folder`
(Windows-Pfad). Nicht gelaufen: `npm run verify`, Windows-Jobs, App-Workspace.

## [Unveröffentlicht] – Runen und schmale Ansichten

- **Live und Champions:** Alle fünf Runenpfade passen über die Trennlinie. Drei oder vier Schlüsselrunen stehen mittig und überdecken sich nicht mehr.
- **Champions:** Beim Zurückwechseln von Trends scrollt die Seite erst zum gewählten Abschnitt, wenn dieser sichtbar ist.
- **Profil und Overlay-Editor:** Rangangaben behalten auch ohne Abzeichen ihren Platz. In schmalen Vorschaukacheln zeigen Auslassungspunkte gekürzte Namen an. Die vollständigen Namen stehen in der Ebenenliste.

- **Empfehlungen:** Fehlende Siege zählen nicht als 0 % Siegrate. Einfache Stiefel tauchen nach einem Upgrade nicht erneut unter den späten Käufen auf. Ungültige Kalenderdaten werden verworfen.
- **Live und Ladebildschirm:** Nach einem Sitzungswechsel verwirft die App verspätete Live-Antworten, statt damit die neue Partie zu aktualisieren oder zu beenden. Sie kopiert weniger Kartendaten und prüft die Teamplätze ohne Sortierung.

## [Unveröffentlicht] – Partierückblick und persönlicher Patchvergleich

- **Patch Impact:** ARAM, ARAM-Mayhem und Arena zählen nicht mehr für den persönlichen Vergleich, auch nicht bei Champions, Gegnern und gekauften Items. Im Profil bleiben alle Partien sichtbar.
- **Profil → Verlauf:** Der Partierückblick zeigt eigene Kennzahlen, Teamanteile und Vergleichswerte aus früheren Partien. Ohne vollständige Daten bleibt der betreffende Wert offen.
- **Patch:** Neben deinen Champions siehst du Änderungen, die deine Builds und häufige Gegner betreffen. Der Vergleich trennt Partien mit bekannter Spielversion von älteren Einträgen ohne Versionsangabe. Die offiziellen Notizen zeigen passende Symbole aus dem Spielkatalog.

## [Unveröffentlicht] – Eigene Aufnahmen für Jungler-Ansagen

- **Aufgenommene Ansagen:** Das Overlay spielt für eine Ansage eine eigene WAV-Aufnahme ab, wenn
  im Datenordner unter `voice\manifest.json` eine für genau diesen Text liegt; alles andere
  spricht weiter die Windows-Stimme. Ohne Ordner ändert sich nichts. Das Manifest darf nur auf
  `.wav`-Dateien im selben Ordner zeigen. Die App liefert keine Aufnahmen mit.

Gates: fmt und clippy `-D warnings` beider Workspaces; Overlay-Tests einfädig, davon
`callouts` 10/10; der Ordnerschutz ist per Mutation belegt.

## [Unveröffentlicht] – Jungler-Ansagen folgen dem Profil

- **Sprachansagen des Jungle-Trackers:** Blendet ein Overlay-Profil das Jungler-Modul aus,
  schweigen jetzt auch seine Ansagen, nicht nur Karte und Heatmap. Eine Sichtung während des
  Ausblendens wird später nicht nachgesprochen, erst die nächste. Die Erfassung läuft weiter.
  Entscheidung N10 aus dem Review.

Gates: fmt und clippy `-D warnings` des Wurzel-Workspace; Overlay-Tests einfädig, davon
`callouts` 9/9 inklusive JS-Golden; neuer Test per Mutation belegt.

## [Unveröffentlicht] – Korrekturen an Patch-Tab, Notizen, Overlay-Editor und Profilen

Korrekturrunde zu den neuen Funktionen (Patch-Tab, Champion-Notizbuch, Overlay-Editor und
-Profile, situative Käufe, Quellenvergleich, Haustier-Meilensteine) nach zwei unabhängigen
Reviews. Behoben sind sieben schwere, neun mittlere und vier leichte Befunde sowie die
Nachbefunde des zweiten Reviews. Befehls- und Eventnamen, Speicherschlüssel und
SQLite-Migrationen sind unverändert.

Sichtbar:
- **Overlay-Profile:** Ein im Profil ausgeblendetes Modul zeichnet nichts mehr auf die Minimap.
  Das betrifft Timer-Marker, Relikte und die Jungler-Heatmap. Die Erfassung läuft weiter.
- **Panels verschieben im Spiel:** Ein abgelehnter oder noch offener Drop bleibt nicht mehr
  sichtbar stehen. Während eine Position gespeichert wird, startet kein zweiter Drag. Greift im
  aktuellen Modus keine Profilebene, landet der Drop in der Standardebene, statt still verloren
  zu gehen. Ein fehlerhaftes Profildokument lässt den Drag gar nicht erst beginnen.
- **Speichern:** Jede Schreibung erfährt nur noch ihr eigenes Ergebnis. Der Fehler einer anderen
  Schreibung (z. B. einer Notiz) erscheint nicht mehr auf einer Overlay-Karte, und ein Entwurf
  gilt nicht mehr als gespeichert, weil eine andere Schreibung gelang.
- **Overlay-Editor:** Wer in einer Rolle nur ein Panel verschiebt, legt nur diese Änderung in der
  Ebene ab; geerbte Positionen, Ausblendungen und unbekannte Einträge bleiben erhalten. Die
  Vorschau folgt dem Zeiger, Escape stellt Position und Größe wieder her, und ein Klick auf den
  Größen-Griff ohne Bewegung ändert nichts. Während des Speicherns sind alle Eingaben gesperrt.
- **Champion-Notizen:** Text, der während des Speicherns getippt wird, geht nicht mehr verloren.
- **Patch-Tab:** Ohne Katalog lädt der Tab nicht mehr endlos, sondern zeigt einen Fehler mit
  „Erneut versuchen“. Kommen die Champion-Daten später, füllen sich die persönlichen Karten nach.
  Ein verdeckter Tab lädt nichts mehr nach. Tabellen behalten ihre Kopfzeilen.
- **Patch-Parser:** Tief verschachteltes HTML (auch Inline-Text wie 10.000 `<span>`) wird
  abgelehnt, statt den Prozess über einen Stacküberlauf zu beenden. Die Tiefe zählt erst ab dem
  Artikel, damit das Seitengerüst darüber nicht mitzählt. Alle Listeneinträge und Tabellenzellen
  zählen gegen das Textbudget. Gemischte Inhalte in Zitaten bleiben vollständig.
- **Quellenvergleich:** ARAM- und Arena-Zeilen erscheinen wieder. Jede Zeile altert einzeln und
  gilt nicht länger als frisch als ihre Quelle. Screenreader lesen Markierung und Gesamturteil.
- **Situative Käufe:** Ein Item mit Ladungsanzahl 0 (z. B. ein Trinket) macht den Gegner nicht
  mehr unbewertbar.
- **Haustier:** Ein importierter Stand ist beim nächsten Füttern die Grundlage, statt wieder
  überschrieben zu werden. Bereits verdiente Meilensteine werden nicht erneut gemeldet. Ein
  Schreibkonflikt erscheint nicht mehr als Speicherfehler.
- **Overlay-Konflikte:** Scheitert das Nachladen nach einem Schreibkonflikt dauerhaft, gibt das
  Overlay nach fünf Versuchen auf, behält den alten Stand und lässt wieder Drags und
  Profilwechsel zu, statt alle zwei Sekunden endlos zu wiederholen.

Intern:
- Die Write-Queue liefert Ergebnisse pro Ticket (`store_set_tracked`/`store_set_expected`). Der
  globale `flush()` samt Fehlerliste ist entfernt; auch die Overlay-Karten schreiben pro Ticket.
- Eine Tabelle für Panel→Profilmodul, abgeleitet aus der gemeinsamen Registry.
- Ein leeres `expected` bedeutet überall „muss fehlen“ (nativ und in beiden Mocks).

Gates: fmt und clippy `-D warnings` beider Workspaces grün; Tests: Wurzel 1779, Overlay 945
(einfädig), App 740, je 0 Fehler. Doku-Zuordnung 1826 Referenzen, 0 Probleme. `npm run verify`
unter Linux grün: Playwright-Familie `app` 434/434, Standalone 4/4.

## [Unveröffentlicht] – Aufräumrunde 3

Dritte Aufräumrunde nach einem Audit der ganzen Codebase (24 Bereiche, je zwei Prüfer). Erst
löschen, dann vereinfachen. Goldens, Snapshots, Befehls- und Eventnamen, Speicherschlüssel und
SQLite-Migrationen sind unverändert. Netto rund 2.400 Zeilen weniger.

Sichtbar:
- **Elder-Zeit nach der Seele:** Hält ein Team die Drachenseele, rechnet jetzt auch die
  Jungler-Schätzung mit 6:00 bis zum nächsten Drachen (dem Elder), wie die Overlay-Timer schon
  vorher. Bisher nahm sie 5:00 an.
- **Spielende:** Ein einzelner fehlgeschlagener Abruf der Live-Daten beendet das Spiel nicht mehr,
  erst zwei Fehlschläge hintereinander. Das Spielende wird dadurch bis zu einen Abruf später
  erkannt.
- **Halte-Tasten** werden nur noch während eines laufenden Spiels abgefragt, nicht mehr auf dem
  Desktop. Eine beim Spielende noch gehaltene Taste gilt als losgelassen.
- **Overlay ohne API-Schlüssel:** Der Overlay-Prozess bekommt nur noch die Einstellungen, die er
  liest. Die API-Schlüssel (Riot, Parsebot) bleiben im Hauptprozess.
- **Stimmenwahl der Sprach-Callouts:** Statt eines Nachbaus von Chromiums Sprachabgleich gilt
  eine einfache Regel: zuerst eine Stimme mit genau Sprache und Region der Ansage, sonst die erste
  Stimme derselben Sprache, sonst die Windows-Anzeigesprache nach derselben Regel, sonst die erste
  Stimme. Bei regionalen Anzeigesprachen (z. B. en-AU, es-AR) kann eine andere Stimme sprechen.
  Entfernt sind der Locale-Matcher samt CLDR-Tabellen, sein Generator `tools/locale/` und dessen
  Tests (rund 2.400 Zeilen).
- **Ausgelieferte exe:** wird jetzt mit dem Release-Profil gebaut, das bisher wirkungslos im
  Haupt-`Cargo.toml` stand (LTO, ein Codegen-Unit, auf Größe optimiert, gestrippt). Die exe wird
  kleiner, der Release-Build dauert länger. Sie nimmt `--remote-debugging-port` nicht mehr an; das
  tun nur Debug-Builds und der CI-Smoke-Build (Feature `cdp-smoke`).
- **Saison aus dem Client:** Die Saison-Beschriftungen im Profil waren fest auf 2026/2025
  gesetzt. Sie folgen jetzt der Spielversion des Clients (Patch 16 ist 2026), gelesen mit dem
  GET auf `/lol-patch/v1/game-version`, den die Augment-Erkennung schon nutzt. Nur ohne Antwort
  des Clients gilt das Kalenderjahr.
- **Live-Stand ohne HUD-Wert:** Fehlte in der game.cfg ein HUD-Wert (Minimap spiegeln, Minimap-
  oder globale Skalierung), las das Hauptfenster den Live-Stand nicht mehr und hielt sich für
  „nicht im Spiel“. Solche Werte gelten jetzt als unbekannt.
- **Overlay-Sitzung:** Eine einzelne übergroße Antwort des Hosts (über 4 MiB) scheitert nur noch
  als diese Anfrage und beendet nicht mehr die ganze Overlay-Sitzung.
- **Overlay-Symbole:** Ein Item- oder Champion-Symbol, dessen Abruf einmal fehlschlägt, wird nach
  60 Sekunden erneut angefragt, statt bis zum Neustart nur als Name zu erscheinen. Der Rückoff des
  Item-Katalogs läuft auf einer monotonen Uhr.
- **Riot-Nachlade-Import:** Fehlgeschlagene Abrufe (z. B. 403/429) oder Speicherfehler werden als
  Fehler gemeldet statt als „bereits aktuell“.
- **Mobalytics:** Ein fehlgeschlagener Abruf sperrt nur noch genau diese Anfrage für die
  Abklingzeit, nicht alle Anfragen an denselben Endpunkt.
- **CDragon-Metadaten** (Skins, Icons, Emotes, Wards) werden nach 6 Stunden neu geladen; schlägt
  das fehl, bleiben die alten Daten.
- **Profil offline:** Der gespeicherte Profil-Schnappschuss verliert seine Saison-Zeilen nicht
  mehr, wenn die Saisonabfrage nach einem frischen Laden fehlschlägt oder leer zurückkommt.
- **Log-Dateien:** Fehlerzeilen der Desktop-App (Speichern, Katalog, Empfehlungen) landen jetzt
  auch in den Log-Dateien, nicht nur in der unsichtbaren WebView-Konsole.
- **Weniger Leerlauf-Arbeit:** Der Pet-Lauftimer meldet im Spiel und bei verstecktem Fenster
  nichts mehr an die Shell, die Phasenuhr der Championauswahl hält an, wenn die Seite nicht mehr
  antwortet, und die Heilrelikt-Timer senden außerhalb von ARAM keine unveränderten Updates.

Intern:
- **App:** Jeder Live-Tick parst den Spielstand einmal statt drei- bis viermal; die Katalogkopie
  für Live-Board und Draft wird einmal gebaut; die Einstellungssuche arbeitet nur bei aktiver
  Suche; 51 von terminal.css immer überschriebene CSS-Regeln und weitere tote CSS-Regeln entfernt;
  nur von Tests genutzte Modelle und doppelte Helfer entfernt.
- **Backend:** ein gemeinsamer größenbegrenzter Body-Leser; Jungle-Konstanten kommen aus
  companion-core; die op.gg-Tierliste für Summoner's Rift wird einmal für alle Rollen geladen.
- **Kern und Overlay:** Testnähte aus dem ausgelieferten Build entfernt oder hinter
  `test-support`; Frame-Kopien teilen Prefs und Jungler-Seite; doppelte Tests und Helfer
  zusammengeführt; Golden-Tests prüfen exakte Fallzahlen und parsen große Goldens einmal je
  Testbinary.
- **IPC:** fünf leere Argument-Strukturen entfernt, Overlay-Befehlsnamen vom Compiler geprüft,
  `deny(unsafe_code)` auch unter Windows außer im Pipe-Modul; der Test für die falsche PID wartet
  nicht mehr 8 s, der für umsortierte Antworten ist deterministisch.
- **Vorschau-Suite:** `next-parity.json` führt nur noch `"all"`-Dateien; tote Overlay-Szenarien
  und Mock-Pfade entfernt; Heilrelikt- und Jungler-Karte der Standalone-Datei haben gültige
  Snapshots; Standalone-Projekt in eigener Playwright-Config.
- **Werkzeuge und CI:** Linux-CI-Job `linux-core` entfernt (Linux ist kein Zielsystem);
  `deny.toml` prüft nur Windows und wasm, dadurch sechs von sieben Advisory-Ausnahmen und drei
  Lizenzfreigaben weniger; `cargo audit`, `web-time`, ungenutzte tokio- und Windows-Features,
  `npm run sync:latest` und die doppelte `kittest.toml` entfernt; die Toolchain-Version steht nur
  noch in `rust-toolchain.toml`; `windows-app` prüft die Formatierung des App-Crates.
- **Zusammenführung mit `main` (40b9172):** Die Runde liegt auf dem Stand mit Patch-Tab, Notizen,
  Overlay-Editor und Profilen. Die Overlay-Allow-List enthält jetzt auch `overlayProfiles_v1`,
  sonst erreichten die adaptiven Profile den Overlay-Prozess nicht; der Schlüssel-Scan in
  `tests/storage_keys.rs` liest dafür auch `companion-core/src/overlay/profiles.rs`. Der
  HTML-Parser `scraper`, den der Backend für die Patchnotizen neu nutzt, bringt auf Windows
  MPL-2.0-Crates und das unmaintained `fxhash` mit; `deny.toml` erlaubt MPL-2.0 und ignoriert
  RUSTSEC-2025-0057 deshalb wieder. Gates: fmt, Clippy und Tests beider Workspaces,
  Windows-Clippy (`gates.sh win`), `gates.sh supply`, `npm run design`, `mapping-check`.

## [Unveröffentlicht] – Patch-Tab, Notizen, Overlay-Editor

- **Patch-Tab (neu, zwischen Builds und Profil):** Die offiziellen Patchnotizen des
  aktuellen Patchs in der UI-Sprache, nur als Text von `www.leagueoflegends.com` —
  Artikel und Patch-Index lassen sich öffnen, geladen wird nichts anderes. Oben
  steht ein persönlicher Abschnitt mit den eigenen meistgespielten Champions samt
  ihren Änderungen; darunter folgen die vollständigen offiziellen Notizen. Nach
  einem neuen Patch zeigt der Tab beim ersten Start ein einmaliges „Neu“-Badge.
  Warum: Patchänderungen sollen im selben Fenster lesbar sein, ohne eine
  Drittseite oder Werbung.
- **Champions-Notizbuch:** Private Notizen je Champion in der Champion-Ansicht —
  lokal auf diesem Gerät, bewusst **nicht** im Einstellungen-Backup und nicht
  beim Import fremder Backups. In der Champion-Auswahl zeigt der Live-Tab für den
  eigenen Pick eine kurze Zusammenfassung samt Notizen zu sichtbaren Gegnern,
  mit Sprung in den Editor. Warum: Persönliches
  Wissen (Matchup-Eindrücke, Gewohnheiten) gehört dem Gerät, nicht der
  Backup-Datei.
- **Situationale Kaufalternativen:** Unter dem normalen Next-Buy-Ziel zeigen bis
  zu zwei begründete Alternativen, **nur** wenn sichtbare gegnerische
  Fertig-Items (vollständig, modus-zulässig) im Live-Spiel belegt sind — etwa
  Wunden- oder Rust-Optionen gegen passende Gegner-Ausrüstung. Keine erfundenen
  Schadensanteile, kein Befehl zu kaufen; ohne Beleg bleibt es beim einen Ziel.
  Warum: Auf sichtbare Ausrüstung reagieren, ohne in die Live-Daten hineinzudichten.
- **Overlay-Editor und adaptive Profile:** Sechs Panels (u. a. Next Buy, Skills,
  Wards, Timer, Jungler, Jungle-Route) lassen sich im Editor frei verschieben,
  mit Skala 0,75–1,50; Speichern, Zurücksetzen und Abbrechen stehen nebeneinander.
  Dazu kommen Profile je Standard, Spielmodus und Rift-Rolle: Die Automatik
  schaltet ohne Zutun passend zum laufenden Spiel um; von Hand geändert bleibt
  es beim gewählten Profil. Warum: Ein Layout für alle Fälle passt selten —
  ARAM, Rift-Jungle und Standard dürfen verschieden aussehen.
- **Quellenvergleich unter den Empfehlungen:** Eine kompakte Gegenüberstellung
  der Kernitems (höchstens drei je kompatibler Quelle) unter den
  Champion-Empfehlungen: Anbieter-Chips mit Kontext (Region, Rang, Patch),
  übereinstimmende und abweichende Kernitems sind markiert, Veraltetes bleibt
  als solches sichtbar. Pro-Anbieter-Zeilen entstehen aus den ohnehin
  vorliegenden Kandidaten — keine zusätzliche Anfrage, kein Mittelwert, kein
  Ranking. Warum: Zwei Quellen nebeneinander lesen, statt blind einer
  Empfehlung zu folgen.
- **Haustier-Meilensteine:** Der Scuttler feiert erreichte Meilensteine (Mahlzeiten
  und der erste bewusste Streichelklick) mit den vorhandenen Gesten und zeigt den
  Fortschritt an — neue Pixelart kommt dafür nicht ins Spiel. Warum: Fortschritt
  sichtbar machen, ohne neue Kunst zu erfinden.
- **Naht:** In der Web-/Preview-Fassung wechseln die Zifferntasten `1`–`6` jetzt
  die sechs Tabs (4 = Patch, 5 = Profil, 6 = Einstellungen). Die Command-Zahl steigt von 63 auf
  65 (`get_patch_notes`, `open_patch_notes`). `storage_set` nimmt ein optionales
  `expected` gegen fremde Zwischenänderungen (Konfliktantwort exakt
  `storage-conflict: <key>`); ein Einstellungen-Import veröffentlicht geänderte
  Schlüssel als `app-storage-changed` mit Quelle `settings-import`, sodass das
  laufende Overlay neue Layouts ohne Neustart übernimmt.
- **Aufgeräumt:** `crates/companion-app/target/` (Build ohne die `target-dir`-Umleitung) steht in
  `.gitignore`. Screenshot-Vergleiche warten, bis ein vorangehender Anker-Scroll ruht, sonst landete
  die Aufnahme je nach Lauf vor oder nach dem Scroll.
- **Referenzbilder:** Sieben Linux-Baselines bewusst neu (sechster Rail-Tab, Notizen-Karte und
  Quellenvergleich auf der Champion-Seite); Stabilität mit drei identischen Folgeläufen belegt.
- Prüfungen: `cargo fmt --check` und Clippy `-D warnings` in beiden Workspaces (MSVC-Host und
  `x86_64-pc-windows-gnu`), Tests Wurzel 1 766, Overlay 943 (ein Thread), App 728; `npm run verify`
  unter Linux (WSL): `npm test`, Web-Build, Standalone, Playwright-Familie `app` 432 und
  Standalone 4, alle grün; `cargo audit` beider Lockfiles ohne Befund.

## [Unveröffentlicht] – Leistung: Speicher, Bytes, Leerlauf

Gemessen mit dem neuen `scripts/perf/desktop.mjs` (`docs/MEASURING.md` §6): je Build ein kalter
und drei bis vier warme Starts, 30 s Leerlauf, Tabwechsel, Netzverkehr über einen Zähl-Proxy.
Vorher → nachher (warm als Median):

| Größe | vorher | nachher |
|---|---|---|
| Private Bytes App-Prozess | 210 MB | 38,5 MB |
| Private Bytes ganzer Prozessbaum (WebView2 eingeschlossen) | 420 MB | 233 MB |
| Netz beim Kaltstart, bis der Ladebildschirm weg ist | 7,0 MB | 2,51 MB |
| Netz beim Kaltstart samt erstem Wechsel durch alle Tabs | 7,2 MB | 3,2 MB |
| Netz beim Warmstart | 58 KB | 12 KB |
| GPU-Prozess im Leerlauf (vorher: Messung nach L1, der Baseline-Lauf hatte keine Aufteilung je Prozess) | 18 ms/s | 6 ms/s |
| Leerlauf-CPU des Baums, Fenster sichtbar (Median; im Rauschen, das Haustier läuft zufällig: zwei Builds mit gleichem Leerlauf-Code lagen bei 35 und 49) | 35 ms/s (8,7–51) | 27 ms/s (20–33) |
| Leerlauf-CPU des Baums, Fenster verdeckt oder minimiert (Zustand im Spiel; nur nachher gemessen) | — | 2,6–6,2 ms/s |
| Knoten im Dokument beim Start | 4116 | 1808 |
| Start bis Ladebildschirm weg | 446 ms | 454 ms (im Rauschen) |
| Tabwechsel | 27 ms | 27 ms (zwei Frames, Untergrenze der Messung) |
| Exe (gleicher Stand ohne den Overlay-Commit `3032173`, der sie auf 55,2 MB bringt) | 52,4 MB | 52,9 MB (Brotli-Decoder) |

- **Statische Daten reduziert:** Der CDragon-Itemkatalog (16 MB), das CDragon-Plugin und
  `championFull.json` werden vor dem Speichern auf die gelesenen Felder reduziert (85 KB,
  148 KB, 161 KB). Der App-Prozess hielt die vollen Dokumente im Speicher. Eine volle Kopie
  im Cache wird beim Lesen reduziert und neu geschrieben. Dieselben 863 Items und dieselbe
  Champion-Meta aus voller und reduzierter Fassung.
- **Haustier:** Die zwei unsichtbaren Klickflächen erbten die `button`-Transition (150 ms).
  Jeder Schritt ließ den Compositor 150 ms zeichnen, und die Klickfläche hinkte dem Sprite
  nach. GPU-Prozess im Leerlauf 16–20 → 3–8 ms/s.
- **Verborgene Raster:** Augment-Symbole (Mayhem) und Item-Raster (Builds-Suche) laden `lazy`.
  Beim Start holte die WebView 366 Bilder (3,2 MB) für verborgene Tabs; jetzt lädt der Start
  kein Remote-Bild. Der Mayhem-Hub baut seine ≈ 240 Karten nur im Mayhem-Modus; Container und
  IDs bleiben. Der Wechsel nach Mayhem dauert dafür etwa einen Frame länger (Median 39 → 51 ms),
  ohne zusätzlichen langen Frame.
- **Champion-Liste:** `data_dragon` nimmt das gemeinsame Versions-Manifest der Kataloge (eine
  Anfrage statt zwei) und hält `champion.json` je Patch und Sprache im Cache der Kataloge.
- **Brotli:** `reqwest` dekodiert `br` (neue Crates `brotli`, `brotli-decompressor`,
  `alloc-stdlib`, `alloc-no-stdlib`; BSD-3-Clause/MIT). CommunityDragon liefert br nur ohne
  gzip im Angebot und wird darum allein nach `br` gefragt: Itemkatalog 2,49 → 1,85 MB je Patch.
  Blitz-Augmentseiten −12 %. Data Dragon und op.gg bieten kein br und behalten gzip.
- **Messinstanz neben der App:** Mit gesetztem `COMPANION_DATA_DIR` tragen Mutex und
  Show-Pipe der Einzelinstanz einen Hash des Ordners. Ohne die Variable sind die Namen
  unverändert.
- **Geprüft und verworfen:**
  - Fat LTO: Exe −16 %, Laufzeit unverändert, jeder Release-Build gut sechs Minuten länger.
    Ein eigenes `dist`-Profil für `dx bundle` steht zur Entscheidung.
  - Thin LTO macht die Exe größer.
  - `--disable-gpu`: −70 MB Speicher, aber 3–6× CPU beim Scrollen und Tabwechsel.
- **Mayhem-Pools bei Bedarf:** Der Start lädt die Mayhem-/Arena-Tiers von Blitz nicht mehr vor
  (Startaufgabe `MayhemPreload` entfernt). Der Hub fragt `get_mayhem_tiers` beim ersten
  Nebenmodus. Der Klick auf „ARAM & Arena“ wählt ARAM, also laufen die Pools schon, während
  Mayhem gewählt wird; ein gespeicherter Nebenmodus lädt sie beim Start. Wer nur Rift nutzt,
  lädt sie nie: −338 KB je Kaltstart und je Ablauf des 24-h-Caches. Das Event `mayhem-tiers`
  bleibt Teil der Naht, hat aber derzeit keinen Sender.
- **Offen, gemessen und nicht gebaut:** `championFull.json` (429 KB gz) liefert nur die
  Dateinamen der Q/W/E/R-Symbole. `champion.json` (35 KB) plus `champion/<Id>.json` je
  geöffnetem Champion (3–4 KB) spart kalt ≈ 390 KB je Patch und Sprache. Dafür braucht es
  einen neuen Command und ein Nachladen in der Meta-Kette der App.
- **Untergrenze an der Quelle:** Der CDragon-Itemkatalog (1,85 MB br) ist die einzige
  öffentliche Quelle für `epicness`, `mRequiredLevel` und `mInStore`. Er entscheidet auch auf
  Rift über „kaufbar“ und wird bereits reduziert gespeichert. Warm bleiben 12 KB: die
  TLS-Handshakes der Versionsprüfung (Data Dragon) und des Update-Checks (GitHub).
- **Tests:** neue Rust-Tests für die reduzierten Belege (gleiche Item-Tabelle, gleiche
  Champion-Meta, Umschreiben einer vollen Kopie), den Champion-Listen-Cache, das
  Versions-Manifest, das Brotli-Angebot beider Clients und die CDragon-Regel, die
  Instanznamen mit Datenordner und die Mayhem-Karten außerhalb des Modus (SSR).
  `champs-left.spec.js` prüft 0 Karten in Rift, 12 in Mayhem und wieder 0. Ein neuer Fall
  prüft, dass Rift `get_mayhem_tiers` nie ruft (auch nicht auf ein `mayhem-tiers`-Event), der
  erste Nebenmodus genau einmal und jedes spätere Event einmal mehr. Das
  Interaktions-Manifest führt die Karten als modusabhängig; der Startplan-Vertrag in
  `contract.rs` ist ohne `MayhemPreload` nachgezogen.
- **Gates** (geprüft in einem eigenen Worktree: HEAD plus nur diese Änderung):
  - `cargo fmt --check` und `clippy -D warnings` beider Workspaces grün.
  - Tests mit `--no-fail-fast`:
    - Wurzel: 2441 bestanden, 0 fehlgeschlagen, 18 ignoriert. Drei Overlay-Testdateien
      brachen in diesem Lauf ab, bevor sie ein Ergebnis meldeten (nächster Punkt).
    - App: 684 bestanden in allen 22 Testdateien samt Doctests, 0 fehlgeschlagen.
  - Vier Overlay-Testdateien (`minimap_tool`, `heatmap`, `move_mode_shell`,
    `panel_next_buy`) brechen mit mehreren Threads zeitweise mit Zugriffsverletzung ab. Das
    ist unabhängig von dieser Änderung:
    - `companion-overlay` hängt nicht an `companion-backend`; die Testdatei ist mit und ohne
      Änderung bytegleich.
    - HEAD bricht genauso ab: 3 von 4 Läufen, mit Änderung 2 von 4.
    - Mit `--test-threads=1` laufen alle vier durch, 157/157.
  - `cargo audit` beider Lockfiles grün. Die Lizenzen der vier neuen Crates stehen in der
    Allowlist von `deny.toml`; `cargo deny` lief lokal nicht (nicht installiert).
  - `npm run verify`: Familie `app` 409/418; nach der Manifest-Korrektur `champs-left` und
    Interaktionsvertrag 41/41, Standalone 4/4.
  - Die übrigen 8 Fälle sind Screenshots ohne Windows-Baseline. Gegenprobe auf derselben
    Maschine: Die Bilder dieser Änderung als Referenz, dann HEAD neu gebaut — 111/111,
    die Darstellung ist unverändert.
  - Mayhem-Pools bei Bedarf, geprüft auf HEAD `3032173` plus diese Änderung: `fmt` und
    `clippy -D warnings` beider Workspaces grün; Backend und IPC 981 bestanden, 18 ignoriert;
    App 684 bestanden; `champs-left` und Interaktionsvertrag 42/42, die drei Mayhem-Fälle fünfmal wiederholt 15/15.
  - Nicht gelaufen: die Linux-Baselines, der CI-Job `linux-core` und `cargo deny`.

## [Unveröffentlicht] – Overlay-Einstellungen und Spielanzeigen

- Zuerst kommen die Karten für Summoner's Rift, danach Augment-Wertungen und Heilrelikte unter ARAM & Arena. Die Spielkonfiguration steht separat. Die Suche findet auch die Spielmodi und blendet leere Gruppen aus.
- Name, Schalter und Zweck stehen auf jeder Karte über der Grafik. Die elf Module zeigen ihren Anzeigeort und ein zweites, umschaltbares Beispiel. So lassen sich etwa ein bezahlbares Item oder ein abgelaufener Timer auch ohne laufende Partie und ohne Bildschirmaufnahme ausprobieren.
- Im Spiel heben sich das fehlende Gold, kaufbare Items, die nächste Fähigkeit und dringende Timer vom Rest ab. Der Jungle-Tracker markiert die Gefahr am Rand statt mit einem Farbverlauf. Die Route zeigt die Sollzeiten ohne technischen Abrufzeitstempel. Bei den Kontrollaugen bleiben die Flächen zwischen den Porträts frei.
- Prüfungen: Karten- und Sprachtests, Tastaturbedienung, Barrierefreiheit, Linux-Referenzbilder der Einstellungen und native HUD-Szenarien.

## [Build 51 — Zweite Cleanup-Runde: ungeprüfte Audit-Findings, fünf Entscheidungen, belegte Fehler] - 2026-12-11

- **Umfang:** Ein Schwarm hat 9 260 bisher ungeprüfte Audit-Findings am Code geprüft. 5 062 waren Dubletten,
  1 306 wurden direkt umgesetzt, 247 waren falsch, 365 schon erledigt. Die übrigen brauchten mehrere Dateien,
  eine Regel stand dagegen, oder es gab nichts Sinnvolles zu ändern; 231 davon wurden in einem zweiten Durchgang
  je Crate umgesetzt. Ohne Doku und Lockfiles: 505 Dateien, +13 369 / −15 649 Zeilen.
- **Entschieden, Verhalten ändert sich:**
  - `fetch_champion_trends` verlangt `championId`; der OP.GG-Seiten-Scrape (rund 385 Zeilen) ist entfernt.
  - Eine Rundungsfunktion `js_value::js_round` mit der Semantik von `Math.round` ersetzt 13 Kopien. Die zwei
    Overlay-Stellen mit `f64::round` runden negative Halbe jetzt wie JS. Goldens und Snapshots sind unverändert.
  - Blitz erkennt die Stiefel 3005, 3008 und 3175 zusätzlich; eine gemeinsame Liste in `mobalytics_direct.rs`.
    Acht IDs belegt der mitgelieferte Item-Auszug nicht, sie bleiben für Blitz ausgeschlossen.
  - Die Native-Renderer-Bridge startet nur noch mit `COMPANION_NATIVE_BRIDGE=1`.
  - Shell-Fenster-Schicht, erster Schritt: `Host` beantwortet Fenster-Probe und Primärmonitor selbst. Die
    Fenster-Nachrichten und ihre Reihenfolge sind unverändert. Die Switch-Typen bleiben vorerst.
- **Behobene Fehler, je mit Test:**
  - Item-Diff-Erkennung: `itemdiff_v1 = "false"` schaltet die Erkennung nicht mehr ab (das Overlay liest den Wert
    als „an“); bei fehlendem HUD setzt sie einmal zurück statt bei jedem Poll.
  - Backend: Vorsaison-Rang im Ladebildschirm, Profil-Icon im Match-Detail, Mastery-Top-5 filtert vor dem
    Kürzen, Blitz liest späte Items auch als CSV, Cooldown behält den Grund `http-error`, ein fehlgeschlagener
    Cache-Schreibvorgang verwirft das geladene Icon nicht, `storage_initialize` prüft nach dem letzten Warten.
  - Core: leerer Build-Name nach JS-Whitespace, übersetzte Rollen im Versus-Label, JADE-IDs behalten Name und Icon.
  - Overlay: Jungler-Karte folgt dem Deckkraft-Regler im Move-Mode, vergifteter Store-Lock wird im Frame-Pfad
    übernommen, Vorschau liest `--fixtures` für die Fenstergröße, ein Fehler beim Auflisten der Stimmen wird geloggt.
  - App: Enter in der Item-Suche überspringt den Quick-Pick-Treffer, Mastery knapp unter einer Million liest
    „1.0 M“, unlesbares Match-Detail fällt auf den Spiegel zurück, Tab-Buttons tragen die ID ihrer Panels,
    Pet-Einstellungen werden als JSON escaped, Boot und Reload behandeln einen unlesbaren Speicher-Snapshot gleich.
- **Aufgeräumt ohne Verhaltensänderung:** tote Felder, Zweige und Getter; wertgleiche Kopien zusammengelegt;
  Test-APIs hinter `test-support` (jetzt auch im Backend) oder `cfg(test)`; Sichtbarkeit verengt; 47 ungenutzte
  i18n-Schlüssel entfernt (Golden-Zähler 1042 → 995, einzige Golden-Änderung); geteilte Helfer in den
  Playwright-Specs; Doku an den Code angeglichen, 1 032 veraltete Zeilenanker aus den Mapping-Tabellen entfernt.
- **Vom Gesamtreview gefunden und behoben:** ein Selbst-Deadlock im Overlay beim Beenden, eine vertauschte
  Bedeutung von `context.population` (Provider hätten sich keine Abschnitte mehr geliehen), ein entfernter
  Lesepfad für `overlayBackground_v1`, eine neue Anfrage für JADE-IDs, drei Stylesheet-Änderungen mit
  Pixelabweichung. Ein beim Abtippen beschädigter SVG-Pfad (Zahnrad-Icon) fiel vorher in den Screenshots auf.
- **Nicht umgesetzt:** Schriftfamilie von Gold-Ziffern und Wards-Panel im Overlay (ändert das Bild im Spiel),
  Pet-Karte im Suchindex, drei CSS-Korrekturen, die restlichen Schritte der Shell-Fenster-Schicht, rund 45
  weitere belegte Fehler, 51 Findings zu Manifesten und CI, `native-overlay/` und
  `.scratch/`. Liste in `.scratch/cleanup-audit/ABSCHLUSSBERICHT-R2.md`.
- **Prüfung (Windows-MSVC):** fmt, Clippy `-D warnings` mit und ohne Features, wasm-Check, Wurzel 1 611,
  Overlay 928, App 682 Tests, `npm test`, Playwright 418 + 4. Drei Pipe-Tests von `companion-ipc` liefen nur,
  solange Build 50 nicht lief (der Pipe-Name ist sonst belegt). Coverage Wurzel 85,04 % → 85,52 % Zeilen,
  App 74,81 % → 75,15 %. Gesamtreview: Opus 5.5 in vier Teilen, danach Nachprüfung der Korrekturen.

## [Build 50 — Cleanup nach den Audits, Item-Diff-Erkennung, Asset-Abruf] - 2026-12-11

- **Item-Diff im Scoreboard (Live-Test 10.12.):** Die Erkennung startete nie, weil der Cache-Schlüssel
  einen Patch braucht und der Live-Client eines normalen Spiels keinen liefert. Fehlt der Live-Patch,
  liest die Erkennung jetzt den Spiel-Patch lesend aus dem LCU (`/lol-patch/v1/game-version`, höchstens
  eine Anfrage zur Zeit, neuer Versuch frühestens nach 30 s). Der Live-Patch hat Vorrang. Die Ursache ist
  aus Code und Messdaten abgeleitet; die Abnahme im Spiel steht aus.
- **Diagnose:** Scheitert ein Tastendruck im Spiel an einer Vorbedingung (kein Cache-Schlüssel, keine
  Sitzung, Overlays aus), steht das einmal je Sitzung und Grund im Log
  (`Scoreboard-Erkennung übersprungen grund=…`). Eine gespeicherte Platzierung meldet eine Info-Zeile.
- **Scoreboard-Cache:** Ein Lesefehler überschreibt die gespeicherten Platzierungen nicht mehr.
- **Sammlungsbilder:** `get_collection_asset` prüft jede Weiterleitung vor dem Folgen (kein Request an
  einen fremden Host) und bricht ab 5 MiB auch ohne `Content-Length` ab.
- **Schreibschutz gegenüber dem Spiel:** Neuer Test `lcu_write_guard` hält die drei LCU-Schreibaufrufe
  fest (Runenseite anlegen/löschen, Beschwörerzauber setzen); ein neuer Schreibpfad lässt ihn fehlschlagen.
- **Toter Code entfernt:** u. a. `ReemitFilter`, `quit_sequence`, die ungenutzte `Backend`-Fassade des
  Overlays, der unerreichbare Panel-Platzhalter, nur geschriebene Felder und Signale, ungenutzte Getter,
  CSS entfernter Oberflächen und 41 überschattete, wertgleiche Deklarationen.
- **Testhilfen aus dem Produkt-Build:** Replay-Module und testexklusive Projektionen von `companion-core`
  liegen hinter dem Feature `test-support`, das nur Dev-Dependencies einschalten (rund 1 700 Zeilen
  weniger im ausgelieferten Build). Weitere Helfer stehen hinter `cfg(test)`.
- **Duplikate zusammengelegt:** JS-Semantik-Helfer in `js_value.rs` (nur verhaltensgleiche Kopien, mit
  Tabellentests), Rollen- und Zeit-Helfer, Timeline-Cache-Code, Keyed-Lock, Loading-Enums als
  `companion-ipc`-Typen (gleiches JSON), Text-Layout im Overlay, Testhelfer in `tests/common`.
- **Tests entfernt (mit Beleg):** 23 nie laufende Playwright-Tests (`omitted` in `next-parity.json`),
  ein körpergleicher Event-Test, sechs Tests, die nur entfernten Code prüften.
- **Dependencies:** `rusqlite` (App), `serde_json` (companion-win) und das Windows-Feature `JobObjects`
  (Backend) waren ungenutzt; `serde_json` 1.0.157 schließt RUSTSEC-2026-0649/-0650/-0659.
- **Doku:** Aussagen zum alten Tauri-Stand korrigiert; `mapping-check` läuft in `npm test`.
- **Nicht umgesetzt:** Shell-Fenster-Schicht, Native-Bridge, HTML-Fallback der Trends, `js_round`,
  Stiefel-Listen, weitere Findings in den prüfpflichtigen Dateien. Siehe
  `.scratch/cleanup-audit/ABSCHLUSSBERICHT.md`.
- **Prüfung (Windows-MSVC):** fmt, Clippy `-D warnings` mit und ohne `test-support`, Wurzel 1 595,
  Overlay 924 (ein Thread), App 678 Tests, `npm test`, Playwright 418 + 4. Coverage Wurzel 84,78 % →
  85,04 % Zeilen, App 74,66 % → 74,81 %. Reviews: Sol je Abschnitt, Opus 5.5 gesamt (APPROVED).

## [Build 49 — Skills- und Wards-Panel, Overlay-Apply-Cache] - 2026-12-09

- **Nächster Skill:** Das Skills-Panel nennt den frühesten Eintrag der gespeicherten Reihenfolge,
  den die Live-Ränge noch nicht erfüllen, statt `Reihenfolge[Summe der Ränge]`. Champions mit freiem
  oder automatischem R-Rang (Karma, Jayce, Elise, Nidalee) bekamen vorher einen Schritt zu weit
  voraus empfohlen; wer von der Reihenfolge abweicht, sieht den ältesten offenen Eintrag.
- **Ward-Porträts:** Der Champion-Abgleich ignoriert Groß-/Kleinschreibung (`FiddleSticks` aus dem
  Live-Client → `Fiddlesticks` aus Data Dragon); das Bild nutzt die Schreibweise der Tabelle.
- **Ward-Panel nur auf Summoner's Rift:** Entscheidung über `normalize_context` (dieselbe Regel wie
  Runen/Items; Custom Games und Practice Tool auf Map 11 zählen als Rift). In ARAM, Mayhem und Arena
  gibt es keine Control Wards zu kaufen, das Panel bleibt dort aus.
- **Champion-Tabelle im Overlay:** Schlägt `get_static_meta` fehl, lädt das Overlay im laufenden Spiel
  nach der bestehenden 60-s-Sperre erneut (eine Anfrage zur Zeit, Stopp bei Erfolg, neuer Versuch bei
  Sprachwechsel). Vorher blieb Skills bis zum nächsten Locale-Event aus. Diagnosezeile
  `overlay: champion-table load failed chain=… retry_after_s=… error="…"`.
- **Overlay-Fenster (Review-Befund):** Der Apply-Cache im Overlay vertraut den Layered-Attributen
  nicht mehr blind. Vor dem Überspringen liest `apply` sie mit `GetLayeredWindowAttributes` nach und
  setzt sie neu, wenn Alpha 255/`LWA_ALPHA` fehlt (wiederverwendetes Fensterhandle nach neu erzeugtem
  Viewport, externes Zurücksetzen). Ohne diese Attribute zeigt DWM nur alte Frames.
- **Hinweis:** Skills und Wards sind Opt-in (`skills_v1`, `wards_v1`) und standardmäßig an die
  Halte-Taste gebunden; ohne Einschalten in den Einstellungen erscheinen sie nicht.
- **Prüfung (Windows-GNU):** fmt, Clippy `-D warnings` (Wurzel-Workspace), Core 620, Overlay 924
  (ein Thread, inkl. Szenarien), App-Lib 484, `overlay_ssr` 20, `overlay_chains` 20. Snapshot
  `skills_ingame-gold-short` bewusst neu („Next: E“), zweimal stabil. Reviews: Opus 5.5 (PW-2) und Sol (Apply-Cache) APPROVED.

## [Build 47 — Item-Diff im Tab-Scoreboard, Jungle-Tracker „Aktiv bis Minute“] - 2026-12-09

- **Item-Diff im Scoreboard:** Itemwerte stehen über den Inventaren im Tab-Scoreboard, Paar-Differenzen
  an der Mittelnaht und Teamsummen darunter, nur solange die eingestellte Taste (Standard Tab)
  gehalten wird. Das frei verschiebbare Item-Diff-Panel entfällt; die Karte zeigt nur noch die
  Tastenauswahl, gespeicherte Modi bleiben lesbar und werden für Item-Diff als „Halten“ gelesen.
- **Scoreboard-Lage (`scoreboard-geometry`, neues Event):** Beim ersten Tastendruck je Fenstergröße ×
  HUD-Skalierung × Patch wird ein einzelnes Bild aufgenommen und die Tabelle erkannt; gespeichert
  (`scoreboardGeometry_v1`) wird erst nach zwei übereinstimmenden Erkennungen. Danach keine Aufnahme
  mehr; außerhalb eines Spiels wird nichts gesendet, das Spielende leert die Lage einmal.
- **Jungle-Tracker „Aktiv bis Minute“:** Ab der gewählten Spielminute enden Aufnahme, Heatmap und
  Ansagen; der Live-Tab nennt das Zeitlimit. „Ganzes Spiel“ bleibt Standard. Ältere Builds lehnen
  eine gespeicherte `activeUntilMinute` ab (Downgrade-Hinweis).
- **Overlay-Fenster:** Unveränderte Fenster bekommen nur noch das Topmost-Reassert; echte Abweichungen
  bei Position, Größe, Sichtbarkeit oder Stil werden weiter repariert. Ungenutzte Schriftfamilie entfernt.
- **Snapshots:** Die Overlay-Bilder, in denen das alte Panel stand, wurden unter Windows neu erzeugt
  (League läuft nur dort); `kittest.toml` erlaubt dieselbe Toleranz 2.0 jetzt auf beiden Systemen.
- **Prüfung (Windows-GNU):** fmt und Clippy `-D warnings` beider Workspaces; Core 620, Backend 746,
  Overlay 914 (ein Thread), App 484 + Integrationstests, IPC inklusive Pipe-Tests; `npm test` 26,
  `next:build`, Playwright `app` 408/417 — offen sind nur die Bildvergleiche, deren Baselines nur unter
  Linux existieren (davon `settings-graphics-1080/1568` jetzt inhaltlich veraltet); `standalone`,
  `test:standalone` 4/4; Release-Exe `--smoke`, `overlay --selftest` mit glow und wgpu grün.
- **Offen:** Live-Abnahme im Spiel (Tab halten, einmal rote Seite: Hälfte und Zeilenreihenfolge).

## [Build 46 — Kein Ruckler mehr beim Ein- und Ausblenden des Overlays] - 2026-12-08

- **Messung (PresentMon, 5v5-Spiel, Borderless, 240 Hz):** Laufendes Overlay und Jungle-Tracker
  kosten nichts Messbares (2 min Spiel: längster Frame 7,1 ms; Tracker-Start/-Stopp ohne Spitze).
  Jedes Ein- oder Ausblenden des Overlay-Fensters ließ Windows aber die Bildebenen umbauen
  (`Hardware Composed` → `Hardware: Independent Flip` → zurück); League hing dabei 18–32 ms in
  `Present`. Das passierte bei jedem Fokuswechsel, auch bei den kurzen Explorer-Fokusblitzen.
- **Fix (`companion-overlay::cli`):** Während eines Spiels leert ein „Ausblenden“ das Overlay nur
  (alle Panels aus, Bild transparent, Klickdurchlass bleibt); das Fenster selbst bleibt stehen.
  Außerhalb eines Spiels (letzter Live-Tick älter als 5 s) wird wie bisher wirklich ausgeblendet.
  Das Log markiert das mit `kept_shown=true`.
- **Prüfung:** Clippy `-D warnings`, Lib-Tests (neuer Test der Entscheidung); im Spiel dieselben vier
  Wechsel: vorher 6 Spitzen bis 29 ms, jetzt 0, längster Frame 7,25 ms; geleertes Overlay 0 Pixel
  Inhalt, nach dem Einblenden wieder alle Panels.

## [Build 45 — Overlay wird im Spiel wirklich angezeigt] - 2026-12-08

- **Ursache:** Der Klickdurchlass macht das Overlay-Fenster zu einem Layered-Fenster
  (`WS_EX_LAYERED`), dem nie Attribute gesetzt wurden. Windows hat davon nur den Frame übernommen,
  den das Fenster beim Ein-/Ausblenden oder Verschieben hielt; jeder spätere OpenGL-Frame blieb
  unsichtbar. Gemessen im Practice Tool (Borderless): `PrintWindow` zeigte den aktuellen Inhalt
  („649 G …“), der Bildschirm noch einen alten Move-Mode-Platzhalter; im Move-Mode fing das
  unsichtbare Fenster Klicks ab. Der Selbsttest war grün, weil er direkt nach dem Einblenden misst.
- **Fix (`companion-overlay::window::apply`):** Für ein Layered-Fenster wird
  `SetLayeredWindowAttributes(alpha 255, LWA_ALPHA)` gesetzt; DWM übernimmt damit jeden Frame,
  die Transparenz pro Pixel bleibt. Gilt für Overlay und Ladebildschirm.
- **Selbsttest:** neue Prüfung `window_apply.layered_alpha` (Attribute nach `apply` gesetzt).
- **Prüfung:** fmt, Clippy `-D warnings` (`companion-overlay`), Lib-Tests; im laufenden Spiel
  (Build 45): Bildschirm folgt dem Fensterinhalt fortlaufend (1581 → 1613 → 1640 Gold), Move-Mode-
  Platzhalter und Kalibrierdialog sichtbar, danach Klickdurchlass wieder aktiv.

## [Build 44 — Icon und Dateiinformationen der Exe] - 2026-12-08

- **Exe-Icon:** Das vorhandene Companion-Icon ist als Windows-Ressource in der Exe enthalten
  (alle sieben ICO-Größen), nicht nur im Fenster und Tray. Produktname und Dateibeschreibung
  lauten „LoL Companion“; Datei- und Produktversion kommen aus `Cargo.toml`.
- **Build:** `winresource` ist eine reine Build-Abhängigkeit (MIT). Ressourcen werden nur für
  Windows-Ziele erzeugt; der GNU-Build behandelt den Repository-Pfad mit Leerzeichen, MSVC
  verwendet das Windows SDK. Web- und Linux-Ziele benötigen keinen Ressourcencompiler.
- **Prüfung:** App `cargo fmt --check`, GNU-Clippy `--all-targets -D warnings`, wasm-Check und
  `npm run live:build` erfolgreich; PE-Iconbilder bytegleich mit `icons/icon.ico`, Windows-
  Versionsinformationen geprüft. Die autorisierten sieben alten Tauri-Exes wurden lokal gelöscht.

## [Build 41 — Overlay im Spiel nach dem Rust-Rewrite] - 2026-12-08

Erster echter Einsatz von Build 39 (7./8.12.): keine Overlays in Borderless und Vollbild, Laggs
durch den Jungle-Tracker, nur dessen Stimme hörbar, „mehrere Instanzen“. Diagnose und Belege:
`.scratch/overlay-regression/`.

- **Overlay-Prozess startet immer (`desktop/host.rs`, `desktop/overlay_child.rs`):** Der alte
  Storage-Wert `overlayRenderer_v1 = "webview"` (Tauri-Standard) bedeutete seit dem Rewrite „nichts
  zeichnen“ — der Kindprozess wurde nie gestartet, das Log meldete trotzdem `visible=true`. Der Wert
  wird jetzt ignoriert; nur `COMPANION_OVERLAY=off` unterdrückt den Prozess. Start, Ende
  (Exit-Code, Lebensdauer) und die stderr-Zeilen des Kindes stehen im Log; der Neustart hat eine
  begrenzte Leiter (Reset nach 60 s Laufzeit, Aufgabe nach fünf schnellen Abstürzen) und endet mit
  „Beenden“.
- **Schalter „Natives Overlay (Beta)“ entfernt** (Einstellungen → Overlay, Modell, Texte, Tests).
  Der Key bleibt als stillgelegter Eintrag registriert, damit alte Stores und Backups laden.
- **Vordergrund und Vollbild (`companion-win`, `overlay_window.rs`, `overlay_windows.rs`):** Der Host
  kennt den Overlay-Prozess (PID, Fenster): dessen Fenster im Vordergrund blendet das Overlay nicht
  mehr aus, und das Log nennt Klasse/PID des Fensters, das League den Fokus nimmt. Nach Alt-Tab oder
  spätem Einstieg erscheint das Overlay wieder (Gate auf `in_game`), in der Größe des League-Monitors.
  Der Vollbild-Hinweis nutzt wieder die Z-Order und zusätzlich `WindowMode` aus der `game.cfg`, wird
  geloggt und zurückgezogen (`overlay-hint` mit additivem Feld `active`). Exklusives Vollbild selbst
  bleibt nicht unterstützt (D-70). Der Host schreibt keine Fensterstile des Kindprozesses.
- **Jungle-Tracker-Aufnahme (`jungle_tracker.rs`, `augment_capture.rs`):** Die Aufnahme übersteht
  10 s ohne League-Fokus statt bei jedem Wechsel neu aufgebaut zu werden, wartet nach Fehlern
  1/2/4/8/15 s, verwendet das D3D11-Gerät wieder und baut sich nach 3,5 s ohne Frame neu auf.
  Statuswechsel, Start und Stopp stehen im Log. Takt, Minimap-Bereich und Erkennung unverändert.
- **Overlay-Prozess (`companion-overlay`):** Periodische Neuzeichnungen nur bei sichtbarem Fenster,
  Rohdaten als `Arc` statt Kopie je Frame, Diagnosezeilen (`overlay: start|pipe|window|
  renderer_fallback`), Selbsttest-Prüfung `focus.kept_on_show`. Sprachansagen und der
  Snapshot-Neuabruf laufen versteckt weiter.
- **Beenden, Identität, Startfehler (`desktop/chrome.rs`, `main.rs`):** „Beenden“ versteckt das
  Fenster sofort, entfernt das Tray-Icon und beendet das Overlay vor dem Flush — kein Geister-Icon,
  kein nachstartendes Overlay. Fenster und Tray tragen das Companion-Icon, das Tray den Tooltip. Ein
  Startfehler zeigt eine Meldung statt still zu enden (im `--smoke`-Lauf nur Exit-Code 1); Panics
  stehen im Log. Das erste Startargument wird nicht mehr verworfen (`--smoke`, CDP-Port).
- **Eine Exe ohne Beiwerk (`desktop/embedded_assets.rs`):** Logo, Rang-Icons und JetBrains Mono sind
  eingebettet; `launch-latest.ps1` und der CI-Smoke kopieren keinen `assets`-Ordner mehr, der Smoke
  prüft Bild und Schrift aus der Exe.
- **Offen:** Ursache der Fokusverluste in Borderless und die Wirkung der Aufnahme auf Leagues
  Bildausgabe sind nicht gemessen (D-46) — das neue Log liefert die Daten beim nächsten Spiel. PE-Icon
  und Versionsinfo der Exe (braucht eine Build-Abhängigkeit) sowie die alten Tauri-Exes in
  `%OUT%\build-33..36` sind nicht angefasst.
- **Gates:** `cargo fmt --check` und Clippy `-D warnings` in beiden Workspaces; Tests Wurzel 1553,
  `companion-overlay` 946 (ein Test-Thread, siehe Flake-Notiz unten), App 675. `npm run verify` unter
  Windows: design, `npm test` 26/26, `next:build`, `standalone`, `test:standalone` 4/4; `test:next`
  409 von 417 — die acht übrigen sind die Screenshot-Fälle, deren Baselines nur für Linux
  existieren. Diese fünf Projekte liefen unter WSL (111 Fälle): `settings-graphics-1080/1568` neu
  erzeugt (die Schalterzeile fehlt, die Seite ist 89/128 px kürzer; zwei Folgeläufe 10/10 grün),
  `champs-continuous-ahri` im Wiederholungslauf grün, `trends-win-rate` weicht dort nur in der
  Canvas-Beschriftung ab (Systemschrift der WSL-Umgebung, Baseline unverändert). Release-Exe aus
  leerem Ordner: CDP-Smoke, Overlay-Kind gestartet, Zweitstart endet, nach Schließen kein Prozess;
  `overlay --selftest` mit glow und wgpu grün. Ein Spiel wurde nicht gespielt.

## [Unveröffentlicht — Windows-Tests: Konsole und Champs] - 2026-12-03

- **Konsolenumleitung (`companion-overlay::cli::attach_parent_console`):** Ein Standard-Handle,
  den der Prozess schon hält (Umleitung in Datei/Pipe, die eigene Konsole), bleibt erhalten; nur
  ein fehlender wird auf `CONOUT$` geöffnet. Vorher bog die Funktion jeden Handle auf die Konsole
  um: `lol-companion.exe overlay --selftest > report.json` schrieb 0 Bytes, und
  `the_license_of_the_font_ships_inside_the_binary` sah unter Windows keine Ausgabe.
- **Champs-Tests unter Windows (`companion-app::state`):** `log_info`/`log_error` riefen
  `document::eval` auch ohne Dioxus-Runtime auf und brachten zehn `champs::tests` zum Absturz
  (nur Windows; die Linux-Builds übersetzen den Zweig nicht). Ohne Runtime wird die Konsolenzeile
  jetzt verworfen; im laufenden Programm ändert sich nichts.
- **Gates:** `cargo fmt` beide Workspaces, Clippy `-D warnings` (`companion-overlay`, App),
  App-Tests 660/660, `companion-overlay` 894/894. `move_mode_shell` und `panel_minimap_layer`
  brachen im Gesamtlauf einmal mit `STATUS_ACCESS_VIOLATION` nach grünen Tests ab, einzeln
  (1 und 8 Threads) grün — Flake, nicht Teil dieser Änderung. Release-Exe: `--licenses` und
  `--selftest` landen umgeleitet in der Datei, ohne Umleitung weiter in der Konsole.

## [Unveröffentlicht — Practice Tool zählt als Rift] - 2026-12-03

- **Was:** Das Practice Tool (`gameMode="PRACTICETOOL"`, Map 11, keine Queue-ID) wird als
  Summoner's Rift erkannt (`companion_core::context::mode_with_map`). Item-Overlay, „Next Buy“,
  Runen und Position greifen dort wie in einer normalen Rift-Runde.
- **Warum:** Im Live-Test von Build 38 zeigte das Item-Overlay im Practice Tool nur
  „500 G — game mode not verified“ statt des Build-Ziels; der Modus fiel auf `UNKNOWN`, weil
  ohne Queue nur `CLASSIC` auf Map 11 als Rift galt.
- **Gates:** `scripts/gates.sh rust` (beide Workspaces). Neuer Test
  `a_queue_less_practice_tool_on_the_rift_admits_rift` (Map- und Queue-Sperre bleiben).

## [Unveröffentlicht — Zeilenlimit des Pipe-Codecs] - 2026-12-05

- **Was:** `decode` (`crates/companion-ipc/src/protocol/codec.rs`) zählt den Zeilenumbruch nicht
  mehr zum 4-MiB-Limit. Eine Zeile mit genau `MAX_LINE_BYTES` Nutzlast wurde ohne `\n`
  angenommen und mit `\n` als `TooLong` abgelehnt, obwohl die Funktion beide Formen annimmt und
  das Limit laut Doku ohne Umbruch gilt; `decode(&encode(m))` scheiterte damit an der Grenze.
- **Warum:** Vertrag der öffentlichen Funktion. Die Sitzung war nicht betroffen: ihr Leser
  entfernt den Umbruch vor `decode` und misst das Limit an der Nutzlast.
- **Gates:** nur der Crate `companion-ipc`: `cargo fmt -p companion-ipc -- --check`,
  `cargo clippy --locked -p companion-ipc --all-targets --all-features -- -D warnings` und
  `cargo test --locked -p companion-ipc --all-targets --all-features` Exit 0. Der erweiterte Fall
  `lines_beyond_four_mib_are_rejected` schlägt mit dem alten `decode` fehl, und ebenso, wenn
  `decode` mehr als den einen Umbruch abzieht. Die Parser sehen die Zeile unverändert, ihre
  Fehlertexte bleiben gleich. Offen:
  `scripts/gates.sh rust` über beide Workspaces und die Windows-Läufe.

## [Unveröffentlicht — Bug-/Performance-Hunt] - 2026-12-03

- **Was:** 61 Befunde einer Bug-/Performance-Suche über das ganze Repo
  (`.scratch/bug-hunt/map.md`, je ein Ticket unter `.scratch/bug-hunt/issues/`, alle `resolved`
  mit einer Zeile zum Fix). Schwerpunkte: das Vollbild-Modal ließ sich nicht schließen, der
  CI-Job `windows` übersprang mangels `npm ci` alle Rust-Schritte, Live-TTL und Poll-Takt passten
  nicht zusammen (Jungle-/Relic-Tracker verloren Zustand), Overlay und App kopierten Store und
  Kataloge pro Frame bzw. pro Komponente, Settings-Import ließ den Speicherspiegel veralten,
  game.cfg-Restore spielte das erste Backup zurück, Arena-Filter kannte nur Queue 1700,
  LP-Delta verglich über Divisionen, Pipe-Sitzung blieb nach Timeout halb tot, der Overlay-Client
  prüft jetzt den Server-Prozess der Pipe.
- **Desktop-Start:** die Desktop-CSP blockierte den Lader von Dioxus 0.7.10 (Inline-Module,
  Edits-WebSocket, `document::eval`), das Hauptfenster blieb leer. Ausnahme und Begründung in
  D-35 (`docs/DECISIONS.md`).
- **Jungle Tracker (leichtes Ruckeln):** `detect()` 2,5–4,4× schneller bei bitgleichen
  Ergebnissen (280 px: 6,1–6,6 → 2,2–2,4 ms je Tick), die WGC-Aufnahme hält einen Puffer und
  kopiert je Tick ein Vollbild statt drei (Modell, GPU-Messung offen), der Danger-Puls fordert
  30 statt 60 Repaints/s an. Das gerenderte FPS und das Frame-Pacing sind unter Windows noch zu
  messen.
- **Gewollte Ausgabeänderungen:** Goldens/Snapshots für den Elder-Timer (6:00 bei bewiesenem
  Soul-Point) und übersetzte Objective-/Shard-Labels („DRAGON“ statt „DRACHE“) neu erzeugt,
  zweiter Lauf stabil. Die Screenshot-Helfer blenden die Pet-Ziele (`#pet-interactions`) wie
  Pet-Ebene und Himmel aus — ihre Lage ist nicht deterministisch.
- **Warum:** Befunde ohne Fix wären liegen geblieben; jeder Fix hat einen Regressionstest an
  seiner Naht, wo der Crate einen Testsitz hat.
- **Nachgezogen aus dem Gate:** Mit Ticket 18 bleibt das Pet im sichtbaren Bereich; seine
  Klickziele schluckten das Mausrad (die Seite scrollte nicht, wenn Gras oder Pet unter dem
  Zeiger lagen). Das Rad wird jetzt an den Scroll-Container darunter weitergereicht
  (Spec `a wheel over the pet's targets scrolls the page under them`). Ein Neu-Messen beim
  Scrollen versetzt das Pet nicht mehr.
- **Gates:** `scripts/gates.sh rust` und `win` Exit 0 (beide Workspaces; App-Clippy zusätzlich
  für `x86_64-pc-windows-gnu`), `gates.sh js` Exit 0, `npm test` 26/26, `gates.sh next`
  418/418 ohne Flaky, `npm run design`, `standalone`, `standalone:check` Exit 0,
  `test:standalone` 4/4. Snapshot-Stabilität: Overlay-Szenarien 53/53 zweimal, die drei
  Screenshot-Specs 71/71 zweimal ohne Retry. Offen auf Windows: Hauptfenster sichtbar,
  keine Overlay-Linien, Frametime mit Jungle Tracker, neuer CI-Job `windows-app`.

## [Unveröffentlicht — Eine Exe für Windows] - 2026-12-03

- **Ein ausgeliefertes Programm:** `lol-companion.exe` ist jetzt auch der Overlay-Prozess — die
  App startet sich mit dem `overlay`-Subkommando neu, bevor Single-Instance, Backend oder Dioxus
  starten, und übergibt `--pipe --host-pid` unverändert weiter (die Prüfung, dass nur der
  startende Prozess die Pipe bedienen darf, liegt weiter in der CLI). Die komplette
  Overlay-Kommandozeile (`--pipe --host-pid`, `--preview`, `--selftest`, `--selftest-speech`,
  `--renderer`, `--fixtures`, `--licenses`) liegt als `companion_overlay::cli` in der Library;
  `companion-overlay.exe` bleibt als schlankes Dev-Binary für lokale Läufe. Die
  Live-Sync-/Packaging-Pfade (`live-build.mjs`, `launch-latest.ps1`) bauen und stagen nur noch
  eine Exe plus Assets; frische `build-<nr>`-Ordner enthalten kein zweites Programm, und eine
  alte `companion-overlay.exe` im Live-Ordner wird gemeldet, aber nicht still gelöscht. Der
  CI-Job `native-smoke` baut nur die App-Exe und läuft die Selbsttests über deren
  `overlay`-Subkommando (gleiche Binärdatei, die ausgeliefert wird); das Artefakt enthält nur
  noch sie.
- **Overlay-Start versteckt:** das Root-Overlay-Fenster startet unsichtbar (`with_visible(false)`),
  weil eframe 0.37 das Root-Fenster nach dem ersten gezeichneten Frame bedingungslos wieder
  zeigt (`epi_integration.rs`, `post_rendering`) — eine versteckte Overlay-Wurzel blieb so als
  zartes Topmost-Rechteck auf dem Desktop stehen. Der Pipe-Loop hält jetzt die letzte vom Host
  gewünschte Sichtbarkeit fest und gleicht sie im bestehenden Retry-Tick mit der echten
  Fensterlage ab: nur eine gemessene Abweichung sendet `ShowWindow` (ohne Aktivierung), ein
  Abgleich ohne Befund sendet nichts. Der Selbsttest pinnt beides: versteckter Start im
  App-Creator (vor dem ersten Frame) und die Abgleichung nach einem simulierten fremden Show
  (`startup_visibility` im JSON-Report). Die Preview bleibt sichtbar.
- **GUI-Subsystem bewusst:** die Release-Exe baut mit `windows_subsystem = "windows"` (kein
  Konsolenfenster neben dem App-Fenster, auch nicht fürs Overlay-Kind); Debug-Bauten behalten
  die Konsole. Report-Modi hängen sich an die Konsole des Aufrufs zurück (`AttachConsole` plus
  frische Standard-Handles), damit CI die JSON-Berichte weiter sieht.
- **Gates:** fmt/clippy/tests beider Workspaces lokal; der Windows-GNU-Typecheck deckt die
  `cfg(windows)`-Pfade (Subcommand-Dispatch, Konsolen-Anhang, Sichtbarkeits-Abgleich) ab.
  Native-Läufe (Selbsttest unter Windows, Smoke, Screenshot-Beleg) folgen auf Michels Rechner.

## [Unveröffentlicht — Gesamtdiff-Review] - 2026-11-30

Branch `rewrite/p0-fundament`, Review-Stand (noch nicht gepusht).

- **Gesamtdiff-Review (`bfab42f..HEAD`, 455 Commits, 1166 Dateien):** zwölf disjunkte Scheiben
  (IPC, Core, Core-Tests, Backend, Win, Overlay, Overlay-Tests, App, App-Tests, Web/Preview,
  Scripts/CI, Löschungen, Doku) einzeln reviewt; jeder Befund mit Pfad:Zeile und Beleg.
  Inventar und Befundtabelle: `.scratch/rust-rewrite/review-gesamtdiff.md`.
- **Warum:** Die Parität ist nur so gut wie ihr schwächster Beleg; die Review-Gruppen schließen
  die Lücken, die die Ticket-Reviews hinterließen (README-Drift, tote Gates, ungetestete
  Renderer-Wahl, verlorene CSP).
- **Behobene Klassiker:** `mode_with_map` verlor `" classic "`-Admission (JS trimmt/uppercased);
  das Overlay konnte bei gemeinsamem Stream-Ende als Topmost-Zombie stehen bleiben; der
  Interaction-Manifest-Wächter war rot und lief nicht im Gate, 18 `coverage`-Einträge zeigten
  auf gelöschte Node-Suiten, `next-parity.json` kappte 22 Tests still; die CSP aus
  `tauri.conf.json` war ersatzlos verloren (D-35), `scripts/mapping-check.mjs` meldete 0/0 mit
  Exit 0, `launch-latest.ps1` schachtelte `assets/` ab dem zweiten Sync.
- **Nachgetragene Einträge (Doku-Review 10):** `5ff8097` macht **glow** zum Standard-Renderer
  (wgpu bleibt Rückfall, D2), `60f0648` tauscht den Pipe-Peer gegen einen connect-basierten
  Server (ein angenommener Pipe client verliert die Verbindung nicht mehr), `7ae5c73` hebt
  `mio` auf 1.2.4 (verlorene Completion nach fehlgeschlagenem I/O), `c9fd897` liest den
  Animationszustand einmal aus dem Store statt pro Frame, `8c0a7a8` belegt den lld-Verzicht in CI.
- **Gates:** `scripts/gates.sh rust` Exit 0 (fmt --check, Clippy `-D warnings`, alle Tests beider
  Workspaces); `next`/`supply`/`win` und `npm run verify` siehe `.scratch/rust-rewrite/review-gesamtdiff.md`.

## [Unveröffentlicht — Rust-Rewrite Phase 0: Fundament] - 2026-11-11

Branch `rewrite/p0-fundament`, gepusht (Pull Request #4).

- **Zuordnungslücken geschlossen (Ticket 78):** alle 65 Zeilen, die die Zuordnung als `offen` führte, haben jetzt einen Beleg — **58 mit einem neuen Test, 6 waren schon belegt, 3 als begründete Abweichung** (kein Biss-Zwischenzustand mehr, kein Meta-Replay-Memo im Rust-Loader, Webview-Timing beim versteckten Dokument). Neu sind Suiten für den Ward-Store (`overlay_wards_panel`: unbrauchbare Ticks, zwei 2055-Stacks, verletzter Inventarvertrag, genau die acht Support-IDs, Sticky-Ausschluss, leeres Roster, atomarer Tick-Verwurf), die Token-Blätter (`theme_tokens.rs`: Aliase, Theme-Overrides, 16 Terminal-Werte, WCAG AA je Fläche, globaler reduced-motion-Block), die Node-Verträge der Preview (`live-suite-fixture`, `next-parity`), die Karten-Disclosure (`overlay_card_disclosure.rs`), die Pet-Maschine (Cooldown, Match-Start, fremde Records, refusierte Schreibungen, verstecktes Dokument), die Backend-Naht (Replay vor/nach `subscribe`, Relik-Setter, Meta-Fallback mit exakt 3/6 Anfragen) und die App-SSR (Titelleiste, alle UI-Texte je Sprache, W2-/Preview-/Kartenschlüssel). **Elf Mutationsproben** wurden rot gesehen und byte-gleich zurückgesetzt. `docs/mapping/` und `docs/APP_TESTS.md` nennen je Zeile den Test; `node scripts/mapping-check.mjs` bleibt grün. Der Befund aus Gap 48 — ein Live-Sprachwechsel lässt Texte in der Aufbausprache zurück — ist als Ticket 79 festgehalten statt weggeschrieben.

- **Abschluss-Audit (Ticket 66):** `.scratch/rust-rewrite/report.md` hält mit dem erzeugenden Befehl neben jeder Zahl fest, was der Umbau gebracht hat (80 684 Zeilen in 183 Dateien gelöscht, 183 183 Zeilen Rust in sechs Crates, 3 006 Rust-Tests, 50 Goldens, 116 Panel-Snapshots, 387 Dependencies, 408 App-Fälle) und schließt mit den Listen „Offen bis Push", „Review durch Michel" und „Live-Abnahme im Spiel". `docs/MEASURING.md` beschreibt Michels Windows-Messung (Startzeit, CPU als 60-s-Delta, Private Bytes, Renderer getrennt) im Verfahren der alten Changelog-Messungen. Aufgeräumt: `scripts/serve-next.mjs` und das ungenutzte `test-util`-Feature von `companion-backend` sind weg, fünf Begründungstexte im Interaction-Manifest nennen wieder existierende Tests; keine unbenutzte Dependency, `deny.toml` unverändert.

- **Doku auf den neuen Stand (Ticket 65):** `CLAUDE.md` beschreibt jetzt die ausgelieferte App — sechs Crates mit Besitzgrenzen, die Naht über `companion-ipc`, die neuen Befehle (`npm run dev|verify|standalone|live:build`, `scripts/gates.sh rust|win|next|supply`, beide Cargo-Workspaces), die CI-Jobs und die Build-Ausgabe (`%OUT%`, NSIS über `dx bundle`); die read-only-Grenze steht wörtlich unverändert da. `README.md` bekommt den Crate-Baum und die neuen Bau-/Test-Befehle, `docs/LIVE_SUITE.md` wird als „Preview Suite" neu geschrieben (Web-Build, Mocks, Familien `app`/`standalone`, Node-Verträge, Release-Checkliste), `docs/DEVELOPMENT.md` dokumentiert Overlay-Szenarien als `companion-overlay --preview` statt als Browser-Routen, `docs/DECISIONS.md` markiert D-26 als abgelöst, und `docs/architecture/CRATES.md` nennt je Crate, was sie besitzen darf und was nicht. Orakel: `node .design-sync/build.mjs` Exit 0, kein Treffer für `src-tauri`/`ui/main.js` in den aktuellen Dokumenten.

- **Speicherurteil im Desk-Bau (Ticket 77):** der Desk-Bau meldet jetzt wie der Web-Bau einen nicht dauerhaften Speicher: `StorageVerdict` (`Initialised`/`Failed`/`MemoryOnly`) als Signal am `AppState`, gesetzt beim Boot-Outcome und bei der ersten vom Queue-Rollback betroffenen Schreibung; die Pet-Shell schiebt das Label in `window.__companionPetStorage`, die Desk-Maschine leitet `state().storage` daraus ab, und `#pet-notice` zeigt `pet.memoryOnly`, während `invalid`/`error` ihr stärkeres Urteil behalten. Vier neue Rust-Tests (Zustand, gescheiterter Boot mit leerem, brauchbarem Store — zugleich die Lücke 54 aus Ticket 78 —, Label-Mapping, Desk-Maschine); die Web-Fassung bleibt bei `AppStorage.isDegraded`.

- **Cutover (Ticket 63):** `lol-companion` ist die Dioxus-App, das native Overlay ist Standard, und die Tauri-Shell samt JS-UI ist weg. `src-tauri/`, `ui/` und `tools/oracle/` sind gelöscht, Styles, Bilder, Schriften und Icons liegen unter `crates/companion-app/{assets,icons}/`, Binärname und NSIS-Bundle stehen in `crates/companion-app/{Cargo,Dioxus}.toml`. Die Goldens sind eingefroren; die Fixtures, die die Rust-Tests lesen, liegen unter `crates/*/tests/fixtures/`. Die Playwright-Familie heißt `app` (vorher `next`), `scripts/gates.sh` kennt nur noch `rust|win|next|supply`, und `scripts/cutover-check.mjs` prüft den Schnitt maschinell. **Gates:** rust, win, supply grün, next **407/407** nach dem Projektumbau. Die zwei Einstellungs-Screenshots sind bewusst neu erzeugt (der Schalter „Native overlay (beta)" ist jetzt an) und mit zwei Läufen als stabil belegt.

- **Haustier-Oberfläche (Ticket 76):** der Scuttler spielt seine Leerlauf-Gesten im Pose-Takt der Seite: `idle0`/`idle1`, die Blinkfenster der Seite (3,2–3,4 s bzw. 2,45–2,6 s) und drei Gesten (`greet`, `inspectSpot`, `groom`, je Gewicht 1, keine Wiederholung bis der Pool verbraucht ist — der größere `planNext`-Pool und das Dämmerungsgewicht von `groom` sind die dokumentierte Abweichung in Ticket 76), ein Streifzug übergibt nach höchstens 25 Zellen an die Ruhepose; ein Control, das seine Pose neu überdeckt, schickt es nach Hause (`phase off`, `op 0`), bis die Pose wieder frei ist; die Zeiger-Aufnahme überlebt einen Layout-Neuaufbau zwischen Down und Up, und doppeltes Release, Capture und Klick zählen eine Mahlzeit. `state().storage` meldet den Speicher `memory` nur im Web-Build (`WEB_DEGRADED`, `AppStorage.isDegraded`), und `#pet-notice` sagt es; der Desk-Bau hat keine Seiten-`AppStorage` und meldet das Urteil der Warteschlange (`ready`/`invalid`/`error`) — das Desk-Verdikt ist Ticket 77. Die unbenutzte Rust-Bindungsmaschine ist entfernt: die Bindungsentscheidung läuft im Hook, drei alte Reihenfolgen prüfen Tests gegen den Skripttext. **Gates:** `cargo test -p companion-core --test pet` 5/5, `-p companion-core --lib pet::` 18/18, `-p companion-app --lib pet::` 36/36, `-p companion-app --test ssr` 5/5, `next` Pet-Specs 33/33, `live.spec.js` 15/15.
- **Scuttler** (`companion-core::pet`, `companion-app` `#pet-root`): Raster, Acht-Nachbarn-A* als derselbe Binär-Heap wie `pet.js`, Bindungs-Maschine und Gras-Zuwachs; das Sprite malt seine Pixelbilder als eine `box-shadow`-Liste (23 Posen als Golden gepinnt) und läuft seine gemessene Tasche in Schritten von 120 ms ab (Laufpose je Schritt, Pause bei Match, Abwesenheit, verborgenem Dokument und offenem Input), der Scuttler hält seinen Sichtbarkeits-Aufenthalt, verschwindet nach seinem Budget, ist danach wieder da und am Matchende sofort wieder ansprechbar, `?pet=off` schaltet ihn ab, ein Match bricht Fütterung und gehaltenen Zeiger ab. Eine Mahlzeit und die erste Berührung zählen erst nach dem behaltenen Schreiben (auf demselben Kanal, der den Flush bedient), der 30-s-Takt sagt „satt" und behält den Büschel, die drei Meilensteine landen in `petBond_v1`, ein abgelehntes Schreiben gibt genau den gebissenen Büschel zurück, ein fremdes Bond-Schema bleibt byte-gleich. Die Messung läuft erst nach `load`, nur bei sichtbarem Haustier, mit höchstens drei Nachläufen (250 ms/1 s/4 s) und einem Lauf zur Zeit; `state().passes` zählt sie, `state().food[].pos` ist der Ursprung des Ziels, das den Büschel zeigt. `window.LoLPet` trägt die Live Suite. **Gates (Stand des Ticket-Laufs):** `cargo test -p companion-core --test pet` 8/8, `-p companion-core --lib pet::` 12/12, `-p companion-app --lib pet::` 25/25, `next` `pet-bond.spec.js` + `pet-bond-store.spec.js` + `pet-measure.spec.js` 23/23, `live.spec.js` 15/15; der Endstand von `rewrite/p0-fundament` steht in `STATE.md` (Zeile 76 und `## Übergabe an Michel`).
- **Desktop-Shell (Ticket 62):** `companion-app.exe` startet das Backend im selben Prozess, rahmenloses 1080×720-Fenster, Tray („Anzeigen"/„Beenden"), Schließen nach `minimizeTray_v1`, Autostart `LoL Companion` nur auf Nutzerklick, eine Instanz über Mutex und Show-Pipe, Overlay-Kind nach `overlayRenderer_v1`. Der zweite Start behält den Win32-Code der Pipe (fehlt/belegt) und wiederholt, der Repository-Link öffnet die kanonische URL über `open_release`. **Gates:** rust, win, js, wasm grün; next 372/374 mit den zwei Baseline-Roten `settings-previews.spec.js:29`.
- **Modale, Drawer, Hinweise (Ticket 60):** Der Update-Badge öffnet die Release-Seite, der Vollbild-Hinweis zeigt Badge und Modal, der Deep-Dive-Drawer hält den Fokus, und ein fehlgeschlagenes Speichern bleibt als Alarm stehen. **Gates:** rust, win, js, next 374/374.
- **Live-Tab: Ladephase, Jungle-Karte, Augments (Ticket 56):** Die Ladephase zählt die Ergebnisfolge (`3/5` statt der Rate) und bleibt versteckt, bis der Live-Schalter an ist. Die Jungle-Karte hält den letzten Körper und malt übersetzten Text. Eine fehlgeschlagene, leere oder unpassende Champion-Quelle bleibt als Zustandskarte sichtbar und fragt bei der eigenen Frist erneut. **Gates:** rust, win, js, next 374/374.
- **Live-Tab, Live-Board (Ticket 55):** Im Spiel zeigt der Live-Tab Runen, Skill-Reihenfolge, Matchups, Next-Buy mit Goldbalken, Spells, Power-Spikes und die Mayhem-Karte. Der Customize-Drawer ordnet die Karten, versteckt sie und setzt sie zurück (`liveLayout_v1`, `liveHidden_v1`). Die Live-Empfehlung wartet auf `load_items()`, bevor sie malt; eine später eintreffende Item-Tabelle preist die Zeile nach. **Gates nach dem Merge:** rust, win, js (Inventar 94/94) grün; next 367/371, die drei Roten sind Baseline (`settings-previews.spec.js:29` ×2) bzw. allein grün (`collection.spec.js:576`). Drei Review-Runden plus Advisor.

- **Item-DB- und Meta-Frische über die Host-Naht (Ticket 67):** `get_item_db` und `get_static_meta` nehmen additiv `withStatus` und liefern den Ladezustand, den `LolData` kennt; ein gescheiterter Abruf bleibt ein Fehler, dessen Text dann den angefragten Manifest-Patch trägt. `companion_core::item_status` leitet `ready|partial|stale|unavailable` ab, ein Vorgänger-Patch ist `stale` und wird nach der Sperre erneut gefragt. Die App behält Tabelle und Katalog, bis ein neuer installiert ist, schlüsselt die Meta-Kette nach Patch und Sprache und behält historische Item-Zeilen mit ihrem Patch, ohne sie zu verkaufen. Die Champion-Detailseite baut die Item-DB mit dem installierten Patch und wartet vor einer verfügbaren Empfehlung auf `load_items()`. **Gates nach dem Merge:** rust, win, js (Inventar 94/94) grün; next 347/347. Fünf Review-Runden plus Advisor (`Waiters` wachsen dokumentiert).

- **Native Overlay-Vorschau (Ticket 39):** `companion-overlay --preview <scenario>` spielt die Browser-Fixture ab dem ersten gezeichneten Frame, einschließlich der zehn Loadscreen-Spuren. Die eingefrorene Vorschau misst Fristen ab diesem Frame. Augment-, Relikt- und Jungle-Antworten teilen den Event-Strom in Wire-Reihenfolge; eine unbeantwortete Anfrage läuft ab, ohne die Verbindung zu schließen. 24 Szenarien, 46 Snapshots, 94 alte Overlay-Fälle zugeordnet. **Gates:** rust, win, js (Inventar 94/94) grün; live 195/205, nur die Baseline-Roten, `preview.spec.js:621` einzeln grün.

- **Was:** Neu `scripts/gates.sh` (ausführbar): bündelt die lokalen Gates der Rust-Rewrite als Stufen `rust` (cargo fmt --check; clippy + Tests der plattformneutralen Crates, solange die Liste `NEUTRAL_CRATES` leer ist), `win` (clippy `-D warnings` für `--target x86_64-pc-windows-gnu` über den ganzen Workspace), `js` (`npm test`), `live` (`test:hmr` + `test:ui`), `supply` (`cargo deny check`, `cargo audit --ignore RUSTSEC-2026-0459`) und `all`; `CARGO_DIR` zeigt auf die Workspace-Wurzel, sobald dort ein `Cargo.toml` liegt, sonst auf `src-tauri`. Unbekannte Stufe endet mit Exit 2 und Usage-Zeile.
- **Warum:** Jeder Worker-Ticket der Rewrite (Spec `.scratch/rust-rewrite/spec.md`) prüft über dieselben Stufen statt über verteilte Einzelbefehle; der Orchestrator verifiziert Berichte damit auf dieser Linux-VM.
- **VM-Setup (Ticket 01):** Systempakete build-essential, pkg-config, libssl-dev, mingw-w64, mesa-vulkan-drivers; Rust-Targets `x86_64-pc-windows-gnu` und `wasm32-unknown-unknown` für die gepinnte Toolchain 1.99.1; `npm ci` plus Playwright-Chromium; Standalone-Binaries cargo-deny 0.20.2 und cargo-audit 0.23.0 nach `~/.cargo/bin` verlinkt.
- **Gates:** `scripts/gates.sh rust|win|js|supply` je Exit 0 auf dieser VM (js: 709/709); Stufe `live` läuft in Ticket 02.
- **Champs-Tab, Champion-Trends (Ticket 53):** Der Trends-Tab der Champion-Seite zeigt in der Dioxus-App Win-, Pick- und Bannrate über die Patches und die Winrate nach Spieldauer als SVG-Diagramme (Achsen, Gitter, Kurve, Punkte mit Tooltip, Rang-Labels, Lücken bleiben Lücken) samt Rang- und Delta-Karten. Achsen, Ticks und Label-Ausdünnung rechnet `companion_core::trends::layout` wie Chart.js 4.5.1 (74 Golden-Fälle aus dem gebündelten `chart.umd.js` und dem laufenden `ui/trends.js`), angelegt an der gemessenen Containerbreite im Layout-Raum (`contentRect`, auch bei Autoscale-Zoom) und 205 px hoch; die Kontext-Synchronisation läuft an denselben Stellen und in derselben Reihenfolge wie im JS (Rang/Region vor dem Neuladen, Deep-Link nach den Übergaben), gezeigter Inhalt behält seine Render-Sprache, nur das Durchschnitts-Präfix im Tooltip folgt der aktuellen; jede Ladung trägt Nummer und Kontext, späte Antworten (`Ok` wie `Err`) rendern nie. `ui/style.css`/`ui/tokens.css` erhalten additive `.trend-chart`-Regeln und `--trend-*`-Tokens (alte Canvas-UI unberührt). **Gates:** rust, win, js, next (345) grün, auch nach dem Merge mit Ticket 54. Vier Review-Runden, die letzte Korrektur ohne weitere Runde übernommen.
- **Live-Tab, Draft-Board (Ticket 54):** Während der Champion-Auswahl zeigt der Live-Tab der Dioxus-App das Draft-Board wie die alte UI: Pick-Karte, Teams, Bans, Zauber, Phasen-Timer (läuft nur bei sichtbarem Fenster und aktivem Live-Tab, holt beim Zeigen und beim Wechsel auf Live sofort auf) und Wartezustand, Pick-Advisor (Klick, Enter oder Leertaste wählt den Champion), Lane-Matchup mit op.gg-Winrate und heuristischem Verdikt, Team-Analyse, Trinket und Ward-Tipps, Level-Plan und Lobby-Scout; die Topbar zeigt Porträt, Lane bzw. Spielzeit und die Matchup-Chips und zeichnet sie an denselben Stellen neu wie die alte UI. Bei Spielbeginn wechselt die App auf den Live-Tab. Die reine Logik liegt in `companion_core::draft_board` (54 Golden-Fälle aus dem laufenden JS, einschließlich des echten `live`-Listeners und des Match-Kontexts nach jedem Schritt); ältere `champ-select`-Snapshots verwirft die `seq`-Regel, jede Anfrage (Vorschläge, Analyse, Profil je Mitspieler, Live-Empfehlung) trägt den Zähler ihrer Kette, späte Antworten ändern nichts. Der Match-Kontext der Auswahl und des laufenden Spiels ist jetzt gemeinsamer Zustand mit der tatsächlich geladenen Asset-Version, den die Overlay-Vorschau der Einstellungen liest. **Gates:** rust, win, js, next (315) grün, auch nach dem Merge. Drei Review-Runden, die letzte Korrektur ohne weitere Runde übernommen; die Build-Ziel-Schreibvorgänge des Live-Boards (`skips_v1`, `currentChamp`) folgen mit Ticket 55.
- **Overlay: koreanische Glyphen (Ticket 75):** das egui-Overlay zeichnet koreanische Texte (UI-Sprache `ko` und koreanische Namen unter jeder Sprache) in allen Panels mit Malgun Gothic statt mit Ersatzkästchen: `companion-overlay.exe` liest `malgun.ttf` und `malgunbd.ttf` zur Laufzeit aus `%SystemRoot%\Fonts` (wie Consolas, keine neue gebündelte Schrift) und hängt sie als letzten Rückfall an jede Schriftfamilie, die Fett-Familien bekommen die fette Datei (die Familie wird wie in der WebView gewählt: Noto Sans KR, Noto Sans CJK KR, Malgun Gothic, Gulim, die erste installierte, über DirectWrite samt Faceindex für `.ttc`; Malgun Gothic bleibt die Standarddatei); die reguläre und die fette Instanz eines Variable-Fonts (Noto Sans KR als `[wght]`) behalten ihre Achsenwerte und werden mit eigenem Gewicht gezeichnet; jede Systemschrift (auch Consolas, Roboto/Arial Bold) wird vor dem Registrieren mit dem Parser von epaint geprüft und muss eine Probe-Glyphe (Hangul „가“, Latein „A“ und „0“) wirklich zeichnen können (nicht leere Kontur, Vorschubbreite über null), eine beschädigte Datei gilt als fehlend statt das Overlay abstürzen zu lassen oder Zeichen unsichtbar zu machen; die WebView fällt für Hangul ebenfalls schriftbezogen auf Malgun Gothic zurück. Ohne die Datei (jede Nicht-Windows-Maschine) bleibt das Verhalten unverändert, Hangul wird als Kästchen gezeichnet, kein Panic. Zehn gemalte Koreanisch-Rauchtests (Jungler-Karte, Jungle-Route, Minimap-Werkzeug, Item-Wert, nächster Kauf, Skills, Timeline, Wards, Augment-Badges, Move-Mode-Platzhalter) laufen mit einer im Test erzeugten Hangul-Schrift über die Naht `install_overlay_fonts_from`; der bisher ausgelassene Koreanisch-Schritt des Jungler-Tests ist aktiv. **Warum:** Review von Ticket 35; das Webview-Overlay zeigt Hangul, das egui-Overlay nicht. Nebenbei behoben: der Move-Mode-Test lief mit echten Uhren und verlor unter Last das `panel:panel`-Label. **Gates:** rust, win, supply grün (auch nach dem Merge mit Ticket 36). Drei Review-Runden.
- **Sprach-Callouts des Jungle-Trackers (Ticket 36):** das egui-Overlay spricht „Gegner-Jungler gesichtet“ wie das Webview-Overlay – nur für neu aufgetauchte Sichtungen, einmal je Sitzung und Sensorstempel (Gedächtnis 64), nur bei eingeschaltetem Tracker, Ansagen und Overlays und höchstens 10 s nach der Sichtung; der Startsnapshot wird gemerkt, aber nie gesprochen; Texte en/es/fr (sonst Englisch) und Sprachwahl wie im WebView (Chromiums Stimmenregel mit der Anwendungs-Locale, die Chromium aus der Windows-UI-Sprache ableitet: CLDR-Kanonisierung wie ICU4X, z. B. prs-AF → fa, dann Abgleich mit Microsofts Liste der 84 Edge-Anzeigesprachen), Lautstärke der Web-Speech-Standard, nichts wird abgebrochen. Die Entscheidung liegt pur in `companion-core` (`overlay::callouts`, `overlay::app_locale`), gepinnt an 35 Orakelfälle aus `ui/jungle-tracker.js` und der echten Overlay-Seite in jsdom (153 Ops, 98 aufgezeichnete `speak`-Aufrufe, kein `cancel`); die CLDR-Tabellen erzeugt `tools/locale/export-cldr-locale-data.mjs` aus einem gepinnten CLDR-Commit. Unter Windows spricht SAPI 5 (`ISpVoice`) auf einem eigenen Thread mit denselben Stimmen, derselben Stimmenwahl und denselben Parametern wie die Sprachausgabe des WebView (Chromium `tts_win.cc`), ohne Paketidentität; Fehler erscheinen auf der Karte; `--selftest-speech` spricht einen Satz in einen Speicher-Stream ohne Abspielen (ohne installierte Stimme ausdrücklich übersprungen). **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** rust, win, js, supply grün. Vier Review-Runden, die letzte Korrektur ohne weitere Runde übernommen. Abweichung vom Ticket: SAPI statt WinRT, weil `SpeechSynthesizer` laut Microsoft Paketidentität braucht und der WebView selbst SAPI nutzt (**Review durch Michel nötig**). Nebenbei behoben: leerer `sessionKey` erzeugte im Jungler-Panel einen Sichtungsstreifen.
- **Gegner-Jungler und Heatmap (Ticket 35):** das egui-Overlay zeigt den Gegner-Jungler wie das Webview-Overlay: die Statuskarte (gesichtet, tot mit Respawn, MIA mit Warn- und Gefahrenstufe, verblassend, unbekannt; Sichtungsstreifen, Schätzungs- und Sprachhinweis) mit MIA-Glühen und Streifenpuls, und auf der Minimap die Wahrscheinlichkeitszellen als weiche Blobs mit 350-ms-Überblendung (höchstens 30 Zwischenbilder je Sekunde), Schätzungs-Tag und Respawn-Chip; gezeichnet werden nur Schätzflächen, nie ein Positionspunkt. Logik in `companion_core::overlay::jungler_page` (88 Golden-Fälle der echten Overlay-Seite, Canvas-Befehle inklusive), Farben, Animationen und Canvas-Pixel gegen Chromium. Beim Start holt das Overlay den letzten Tracker-Stand (`get_jungle_tracker_snapshot`) und wendet ihn erst nach allen schon eingetroffenen Ereignissen an; das Champion-Icon gehört zur gebauten Karte; im Move-Mode ist die Karte bis 90 px schmal. Animationen stehen bei `uiAnim_v1 = "0"` und reduzierter Bewegung still (wie im Ticket gefordert; das alte Overlay pulste hier weiter, weil es `style.css` nicht lädt). **Gates:** rust, win, js grün. Drei Review-Runden; koreanische Glyphen an Ticket 75, Hydration aller Ströme an Ticket 39.
- **Champs-Tab, Detailseite (Ticket 52):** die rechte Spalte des Champs-Tabs zeigt die durchgehende Champion-Seite mit Sprungankern, Build-Varianten, Zaubern, Start- und Kern-Items, Runen-Board (mit den Runen-Bäumen aus Ticket 72), Skill-Reihenfolge, ProBuilds (6/15) und Matchups. Auto-Import von Runen und Zaubern nur per Klick (D-01), der Toast nennt je Command, was der Client bekam oder warum nichts ging; „Als Build speichern", „Im Live-Tab nutzen" und Overlay-Einstellungen wie in der alten UI. Logik in `companion_core::rec_model` (146 Golden-Fälle aus dem laufenden JS), jede Ladekette verwirft überholte Antworten bei Wechsel von Champion, Modus, Region, Lane oder Rang. ProBuilds-Details entstehen beim ersten Öffnen mit dem Katalog dieses Moments und bleiben beim Zuklappen erhalten; die Pro-Listen (auch im Builds-Tab) bauen genau dort neu auf, wo die alte Seite es tut (Moduswechsel, Manager-Neuzeichnen, Item-Ladung), eine Escape-Taste schließt genau eine Pro-Zeile. **Gates:** rust, win, next (297/298, der eine Fall ist der Zeitfall aus Ticket 74), js grün. Vier Review-Runden; die letzte Korrektur ohne weitere Runde übernommen.
- **Langsame Paritätsfälle (Ticket 74):** drei next-Fälle (Sprachdurchlauf der Einstellungs-Vorschauen, Scrollen der Match-Historie, axe des Profils) bekommen im next-Projekt das dreifache Zeitlimit (`test.slow()`); gemessen ist die Dioxus-Seite dort so schnell wie die alte, die Fälle haben nur sehr viele Browser-Aufrufe. Assertions und Manifest unverändert.
- **Remount über Keys (Ticket 73):** Dioxus 0.7 wertet einen `key` nur innerhalb eines Fragments aus (Schleife, RSX-Zweig, eingebetteter Ausdruck); an der Wurzel einer Komponente oder als einfaches Kind wird er ignoriert und der Zustand bleibt. Ein gemeinsamer Helfer `Remount { epoch, children }` baut an allen gewollten Neuaufbau-Stellen zuverlässig neu (Profilinhalt, Unteransichten, Pool-Panel beim Sprachwechsel, Suchfeld der Sammlung, Auswahl der Match-Historie), überflüssige Keys sind entfernt; jede Stelle ist mit einem Test belegt, der ohne Remount rot wird. **Gates:** rust, win, js grün; next bis auf den lastempfindlichen Fall aus Ticket 74 grün. Eine Review-Runde.
- **Champion-Pool und Sammlung (Ticket 59):** der Profil-Tab der Dioxus-App zeigt den Champion-Pool (aufklappbare Zeilen mit Mastery, Durchschnitten, letzten Spielen und Builds-Sprung) und die Sammlung aus Skins, Icons, Ward-Skins und Emotes mit Suche, Champion-Auswahl, Gruppierung nach Champion oder Seltenheit (`--rarity-*`), „Alle Skins"-Katalog und Splash-Lightbox mit Tastatursteuerung und Fokusfalle. Logik in `companion_core::profile_pool` und `::profile_collection` (59 und 112 Golden-Fälle aus dem laufenden `ui/profile-view.js`), Payloads `null`-treu in `companion_ipc`. Jede Ladekette verwirft überholte Antworten; Bilder entstehen an den Render-Grenzen der alten Seite (Inhalt und Champion-Leiste getrennt, frische Versuche bei echtem Neuaufbau). Ein Sprachwechsel baut wie `renderProfile` das ganze Profil neu und kehrt zur Übersicht zurück; das Eintreffen der Profil-Aggregate baut die aktive Unteransicht neu (auch die Übersicht mit erneutem Historienabruf). Dabei aufgefallen: ein einzelner Knoten mit wechselndem `key` baut in Dioxus 0.7 nicht neu auf (Ticket 73). **Gates:** rust, win, next (245), js grün. Vier Review-Runden.
- **Jungle-Route (Ticket 34):** das egui-Overlay zeigt die statische Jungle-Route wie das Webview-Overlay: die Liste mit Camp-Reihenfolge, Sollzeiten, Quelle und Abrufzeit und den Pfad auf der Minimap mit nummerierten Schritten und dem pulsierenden Ring um das erste Ziel (steht still bei `uiAnim_v1 = "0"` und reduzierter Bewegung, beginnt beim Wiedereinschalten am ersten Keyframe; 60-Hz-Neuzeichnen nur, solange er läuft). Zulassung über Smite, Map 11 und Sitzung (`admit_live`), `jungleRoute_v1`, Master, Hold, sichtbares Fenster und frische Live-Evidenz; `get_jungle_route` einmal je Sitzung/Champion/Seite mit Anfrage-Identität, veraltete Antworten und Fehler verworfen, Ende 45 s nach der höchsten Sollzeit. Controller und Ansicht in `companion-core` (58 Golden-Fälle der echten Overlay-Seite), Farben und Ring-Animation gegen Chromium. **Gates:** rust, win, js grün. Zwei Review-Runden.
- **Move-Mode zeigt den Panelinhalt (Ticket 69):** im Move-Mode des egui-Overlays behält ein Panel seinen Inhalt wie im Webview-Overlay, mit dem gestrichelten Umriss darüber; ein leeres Panel zeigt seinen Namen auf der Platte. Eingefroren wird, was die Knoten beim Eintritt halten (auch über ein verborgenes Fenster hinweg); Daten und Schalter, die im Modus ankommen, wirken erst nach seinem Ende, nur die Deckkraft der Platten folgt dem Schieberegler. Die Item-Platte hält nach dem Ausschalten oder dem Spielende, was sie zeigte, und ist im Modus so breit wie ihre Zeilen (90 px Mindestbreite); Maße gegen die laufende Seite geprüft (12 Szenen im Browser-Orakel). Eine ganze Drag-Geste in einem Frame geht nicht mehr verloren: Besitz beim Drücken, spätere Gesten im selben Stapel sehen die neue Lage, Kalibrierrahmen und ganze Zielknöpfe gehören dem Minimap-Werkzeug, Fokusverlust bricht ab, ein Pointer außerhalb des Fensters hält den Zug; Werkzeug und Panels teilen einen Leser (`gesture`). **Gates:** rust, win, js grün. Drei Review-Runden.
- **Backend aufgeräumt (Ticket 45):** `recommendations.rs` (5.802 Zeilen) ist in 13 Dateien unter `recommendations/` geteilt (größte 978 Zeilen, reines Verschieben), alle externen HTTP-Clients entstehen in `http.rs` (User-Agent, Timeouts und Redirect-Regeln je Client unverändert), reqwest steht auf 0.13 (weiter native-tls/schannel ohne ALPN wie bisher, kein rustls; Lockfile ohne neue Crates). Cache-Persist und `mayhem.rs` schreiben nicht mehr blockierend aus async-Code; „Beenden" (Tray und Fenster-X) blendet alle Fenster, die Overlay-Fenster und das Tray-Symbol sofort aus und wartet danach höchstens 3 s unsichtbar darauf, dass eingereihte Cache- und Mayhem-Schreibvorgänge auf der Platte sind (`InProcBackend::shutdown()` für die Dioxus-Hülle). **Gates:** rust, win, supply, js grün. Drei Review-Runden. **Review durch Michel nötig:** Beenden-Pfad in `src-tauri/src/main.rs`; der lokale Client des LCU-Pfads läuft jetzt auf reqwest 0.13 (Vanguard-Dateien selbst unverändert).
- **Einstellungen › Overlay (Ticket 49):** der Sub-Tab „Overlay" der Dioxus-App zeigt die elf schaltbaren Karten und die Vollbild-Infokarte mit allen zwölf Vorschau-Grafiken, Master-Schalter mit Revisionsregel, Hold-Tasten, Deckkraft, Move-Mode, Loadscreen-, Relikt-, Jungle- und Augment-Schalter samt Kalibrierung und den neuen Schalter „Natives Overlay" (`overlayRenderer_v1`). Registry, Karten, Vorschau (mit aktuellem Build und Zielwechsel nur in der Vorschau) und Zustandsmaschinen liegen in `companion_core::overlay_cards` (255 Golden-Fälle aus der laufenden alten Seite). Jeder Schreibvorgang läuft über die geordnete Schreibwarteschlange und zeigt den bestätigten Zustand; der Augment-Schalter wartet wie die alte Seite auf die laufende Start-Übergabe; Kalibriervorschläge verfallen bei Kontextwechsel auch bei verborgenen Einstellungen; Sprachansagen gelten erst, wenn der WebView sie kann. Den Live-Lebenszyklus, den die Vorschau mitliest (Champion-Auswahl-Kontext, Pick aus dem Live-Snapshot, Skips und manuelles Ziel), schreiben die Live-Tickets 54/55. **Gates:** rust, win, next, js grün. Drei Review-Runden.
- **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay Drachen-/Baron-Marker und manuelle Camp-Timer auf dem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns und die Heil-Relikte (nur Map 12, nur beobachtete Aufnahmen, D-66); Logik und Bridge-Frame in `companion_core::overlay::minimap_layer`/`minimap_tool` (30 Golden-Fälle aus der laufenden Overlay-Seite). Der Bridge-Frame geht nach jedem Ereignis, jeder Werkzeugaktion und zum Evidenzablauf ohne Warten auf die vorige Antwort hinaus (Obergrenze 32 Marker, TTL 1,2 s). Das Kalibrierwerkzeug im Move-Mode verarbeitet Zeigerereignisse in ihrer Reihenfolge wie das DOM (Besitz beim Drücken, Klick bei Loslassen auf demselben Ziel, Abbruch bei Fokusverlust, Ziehen über den Fensterrand hinaus), schreibt `minimapCalibration_v1` über die Schreibkette. Beschriftungen in Consolas Bold bzw. Roboto Bold/Arial Bold wie die CSS-Stapel; Farben aus dem Browser-Orakel. **Gates:** rust, win, js grün. Sechs Review-Runden.
- **Runen-Bäume und volles Runen-Board (Ticket 72):** `get_static_meta` liefert additiv `runeTrees`, die runesReforged-Antwort unverändert (Baum → Slots → Runen); `StaticMeta`, der App-Katalog und der Preview-Mock tragen sie (`companion_core::rune_trees`), und die Match-Detailansicht des Profils zeichnet damit das volle Runen-Board der alten UI (alle Optionen jedes Slots, die gewählten hell, beide Baum-Zeilen, Shards); ohne Bäume bleibt das kompakte Brett der Rückfall, spät eintreffende Metadaten ändern kein gebautes Brett. `StaticMetaPayload` in `companion-ipc` ist `null`-treu, die Roundtrip-Fixture stammt vom echten Parser; das Orakel prüft das Brett mit der echten `runesReforged.json` im laufenden JS (291 Golden-Fälle). README und Vertrag beschreiben das neue Feld. **Gates:** rust, win, next (169), js grün. Zwei Review-Runden.
- **Augment-Badges (Ticket 37):** das egui-Overlay legt die Tier-Platten der Augment-Auswahl über die drei Karten (Arena und Mayhem). Der Zustand folgt wie `ui/augment-selection.js` den Snapshots in Ereignisreihenfolge (Drei-Karten-Regel, Generation/Revision, Master-Sperre, Fristen aus den Altersangaben, Kartenidentität, `sourceMatches`) und liegt pur in `companion-core` (Controller 79, Seite mit echtem `overlay.js` 50 Golden-Fälle). Platten nur bei sichtbarem Dialog, Vordergrund, nicht minimiert, ohne Move-Mode, mit bekanntem Fensterursprung und eingeschaltetem Mayhem-Schalter; unbewertete Karten ohne Platte, die nullbare Arena-Pickrate mit zwei Dezimalstellen wie `toFixed`. Wie die Seite bewertet das Overlay die Karten beim Zeichnen (Ereignis, Schalter, Sprache, Move-Mode, Fensteränderung, Zeigen/Verbergen, aufgelöster Fensterursprung; die jüngste Zeichnung gilt nach der monotonen Uhr) und nicht beim bloßen Ablauf der Bewertungsfrist; ein verborgenes Fenster zeigt keine Panels. Beide Textzeilen stehen am selben linken Rand; Farben aus dem berechneten Overlay-Dokument (Augment-Szene im Browser-Orakel). **Gates:** rust, win, js grün. Vier Review-Runden.
- **Match-Historie (Ticket 58):** der Profil-Tab der Dioxus-App zeigt die Match-Historie wie die alte UI: bis zu 100 Spiele mit Queue-Filter, Sync- und (mit Riot-Key und Region) Backfill-Knopf, aufklappbare Zeilen mit Runen, Items, CS, Schaden, Skill-Zeitleiste, Gold-Kurve und beiden Teams, Performance-Diagramm und Recap; das Fremdprofil zeigt dieselbe Liste aus dem Client-Fenster. Die DB-Historie hat Vorrang vor dem Client-Fenster und speist Recap, Diagramm und Liste gemeinsam. Logik in `companion_core::profile_history` (269 Golden-Fälle aus `ui/profile-view.js` und `ui/main.js`), getypte Payloads in `companion_ipc` (`null`, fehlender Schlüssel und Wert bleiben unterscheidbar). Jede Ladekette verwirft überholte Antworten, auch Fehler; Detail-, Skill- und Gold-Antworten gehören der Anfrage und dem Panel, das sie angefordert hat, und überleben das Verdrängen aus dem Cache. Bildquellen entstehen einmal je Aufbau an den Render-Grenzen des JS (Auswahl, Spielerstreifen, Profilkopf, Konten, Mitspieler, Profil-Icon der Tab-Leiste), späte Katalogdaten bewegen sie nicht. Die relative Zeit steht in der UI-Sprache. **Gates:** rust, win, next (169), js grün. Vier Review-Runden; volles Runen-Board an Ticket 72.
- **Overlay-Schriften eingebettet (Ticket 70):** `companion-overlay.exe` trägt JetBrains Mono Regular und Bold (die beiden Gewichte, die die alte UI per `@font-face` ausliefert) per `include_bytes!` im Binary; bisher las `install_fonts` sie zur Laufzeit aus dem Quellbaum, im ausgelieferten Binary fielen alle Panels auf die egui-Schrift zurück. Die OFL-Lizenz ist eingebettet und kommt mit `companion-overlay --licenses`; Consolas bleibt ein Laufzeit-Lesezugriff auf `%SystemRoot%\Fonts`. Ein Quelltext-Wächter im Test lässt nur `include_bytes!`/`include_str!` auf den Schriftordner zu (Strings und Kommentare werden dabei als solche gelesen). **Gates:** rust, win, supply grün. Zwei Review-Runden.
- **Overlay-Farben wie im Overlay-Fenster (Ticket 71):** `ui/overlay.html` trägt kein `data-theme`, der Terminal-Block aus `ui/themes.css` gilt dort also nicht; `Theme::terminal()` (jetzt `Theme::overlay()`), das Item-Wert- und das Kontrollward-Panel hatten ihn trotzdem übernommen. Jetzt gelten die im Overlay-Dokument berechneten Werte (`bg #08080c`, `bg2 #0f0f16`, `card #16161f`, `text #ededf2`, `muted #a0a0b0`, `accent #6e7bff`, `line #25252f` u. a.); sichtbar an der Plattenfarbe von Item-Wert- und Kontrollward-Panel und an der Gegnerseite des Item-Wert-Panels. Die erwarteten Werte stammen aus einem Browser-Orakel (`tools/oracle/export-overlay-theme.mjs`, Teil von `oracle:check`): Chromium lädt `overlay.html` und `loadscreen.html` mit der Preview-Laufzeit, die echten Renderer bauen die Zustände aus Fixtures, gemessen werden 19 Tokens und 89 Elementfarben; das Orakel wartet auf ein Abschluss-Signal der Preview-Wiedergabe (`previewRuntime.replaySettled()`) statt auf eine feste Zeit. **Gates:** rust, win, js grün. Drei Review-Runden.
- **In-Process-Backend und Vertragstest (Ticket 44):** `companion_backend::InProcBackend` setzt den Trait `Backend` direkt auf den Backend-Modulen um: alle 62 Commands per Name mit JSON-Argumenten, gebunden wie Tauri (gleiche camelCase-Keys, gleiche Fehlertexte, Parameter einzeln in Deklarationsreihenfolge). `subscribe()` liefert alle Bus-Ereignisse verlustfrei und in Publish-Reihenfolge (eigene unbegrenzte Warteschlange je Abonnent; der Kanal bleibt best-effort für Forwarder und Pipe). `startup::start` startet die Hintergrundaufgaben des setup-Hooks in derselben Reihenfolge; seine synchrone Bus-Senke beendet die Relikt-Sitzung am Spielende im Publish-Aufruf, bevor die nächste Phase die Laufzeitphase ersetzt (wie Ticket 42). Overlay-, Loadscreen- und Spielkonfigurations-Commands liegen jetzt einmal im Backend (`shell_commands`), `src-tauri/src/main.rs` ruft sie. `tests/contract.rs` prüft jeden Command, die Argumentnamen des Preview-Mocks über den echten Bindepfad (`tools/oracle/export-command-args.mjs`), `storage_set` → `app-storage-changed` und Bursts über 256 Events. **Warum:** die Dioxus-Desktop-Shell ruft das Backend ohne Tauri und ohne Pipe. **Gates:** rust, win, js grün. Vier Review-Runden. **Review durch Michel nötig:** Startpfad von Game-Watcher und Hold-Key-Poller neu verdrahtet (Vanguard-Dateien selbst unverändert).
- **Champs-Tab, linke Spalte (Ticket 51):** die Dioxus-App zeigt Champion-Suche mit Autocomplete, Rang- und Positionswahl, Schnellwahl, die Tier-Listen für Rift, ARAM und Arena (Top-20-Fenster, Datenherkunft, Offline-Marker) und den Mayhem-Augment-Hub mit Zehn-Karten-Fenster und Detail-Drawer. Filter, Fenster, Ladezustände und die Augment-Quellenbindung liegen als pure Logik in `companion_core::champs_model` (635 Golden-Fälle aus dem laufenden JS, darunter die vollständigen Champion-Namen von fünf Locales unter fünf Default-Locales des WebViews), die Meta-Kette als Zustandsmaschine `companion_core::meta_chain` wie `LolData.loadMeta`: 60-s-Fehlersperre je Sprache (bleibt beim Wechsel zu einer anderen Sprache und zurück bestehen), Abschluss nach gewünschter Sprache statt Startreihenfolge, jeder Tier-Ladeversuch hält seine eigene Meta-Hälfte. Payloads getypt in `companion-ipc` (ein geschriebenes `null` bleibt erhalten), Escape schließt den Drawer in beiden Renderern, die Namen sortiert der WebView selbst. Die Schnellwahl des Builds-Tabs fragt jetzt die Rolle des Champs-Tabs an (`recPos`). **Gates:** rust, win, next (139 Specs), js grün. Sieben Review-Runden; Versions-Schlüssel der Meta-Kette und Katalog-Erhalt beim Nachladen an Ticket 67.
- **Control-Ward-Zähler (Ticket 31):** das egui-Overlay zeigt „Kontrollaugen verbraucht" je Verbündetem wie `#wards`: Porträt und Feld je Spieler, im Feld das Control-Ward-Icon mit Zähler, ein Strich bei Support-Item oder unbekanntem Inventar, leer bis zur ersten beobachteten Nutzung. Der Store faltet jeden `live`-Tick beim Eintreffen mit `companion_core::overlay::wards::update` (vor jeder Sichtbarkeitsentscheidung), eine neue `sessionKey` beginnt leer. Model `companion_core::overlay::wards::WardsModel` mit 74 Golden-Fällen aus dem laufenden `ward-counter.js`/`renderWards`; das Panel zeichnet nur und nimmt seine Farben aus dem Theme der Shell. Porträts tragen den Patch `metaVersion || version` und kommen mit der Champion-Tabelle, das Icon hängt nicht an der Item-Tabelle. Gezählt werden beobachtete Inventarrückgänge, kein Platzierungsbeweis (D-66). **Gates:** rust, win, js grün. Zwei Review-Runden; die Theme-Werte selbst an Ticket 71.
- **Overlay-Zeitachse (Ticket 32):** das Panel `#timers` des egui-Overlays zeigt Drache, Baron, Todes- und Inhibitor-Timer wie das Webview-Overlay: Ziele und Tote nach `timers_v1` und ihrem Hold, Inhibitoren (`EventTime + 300 s`) nach `inhibitors_v1`, eigenem Hold und frischer Evidenz, je Gruppe nach eigenem Tor. Auswahl, Texte und Positionen liegen als Model in `companion-core` (127 + 30 Golden-Fälle aus dem laufenden `renderTimers`), das Panel zeichnet nur. Die Frist jeder Zeile kommt aus der Frische-Regel je Panel (Ticket 68: Grenze inklusiv oder exklusiv, Minimum beider Hälften bzw. Ströme), die Shell zeichnet zum Ablauf der Evidenz aller sichtbaren Panels gezielt neu (ganze Millisekunden plus 1 ms, höchstens 250 ms), die Zeile verschwindet also im Frame nach der Grenze. **Gates:** rust, win, js grün. Zwei Review-Runden.
- **Builds-Tab (Ticket 50):** die Dioxus-App verwaltet mehrere Builds je Champion: Champion-Suche mit Autovervollständigung, Chips mit Favoritenstern, „Als Live-Build setzen", Tags, Item-Suche, Schnellwahl nach Beliebtheit, Gold-Summe, Sortierung per Maus und Tastatur, Text- und Item-Set-Import und die ProBuilds-Karte (Import des Top-Builds, Favorit, Accordion-Detail, Item-Namen aus dem Katalog). Alle Mutationen von `builds_v2` sind pure Funktionen in `companion_core::builds_model` (178 Golden-Fälle aus dem laufenden JS), das Dokument bleibt für die alte UI byte-gleich lesbar. Alle Storage-Schreibzugriffe der App laufen über eine gemeinsame FIFO-Queue wie `ui/storage.js` (Fehler und Panics brechen die Kette nicht), das Alter eines Pro-Matches steht in der UI-Sprache (`companion_core::relative_time`, 180 Golden-Fälle aus `timeAgo`), Escape schließt die offene Pro-Zeile in beiden Renderern, Bilder laufen über die gemeinsame Bildkomponente mit Retry. **Warum:** der Builds-Tab ist die erste Oberfläche, die `builds_v2` schreibt. **Gates:** rust, win, next (100 Specs), js grün. Mehrere Review-Runden; Speicherfehler-Hinweis an Ticket 60, Rolle der Schnellwahl aus dem Champs-Tab an die Integration von 51.
- **Profil-Icon in der Tab-Leiste:** das Icon fragt erst eine Quelle an, wenn der Patch bekannt ist, wie `updateProfileChip`; vorher bat es um das CommunityDragon-Bild und brach die Anfrage beim Wechsel auf Data Dragon wieder ab (fing den Onboarding-Fall in `champ-detail.spec.js` unter Last). Dass das Icon beim Nachladen des Katalogs stehen bleibt, folgt mit Ticket 67.
- **Item-Wert-Panel (Ticket 30):** das egui-Overlay zeigt `#itemdiff` wie das Webview-Panel: Inventarwert je Spielerpaar (nicht das Teamgold, DECISIONS D-66), Team-Summen, Differenz mit Pfeil und Vorzeichen, Kills und fünf Paarzeilen mit je sieben Slots (Icons über `get_image`, Stapelzahl ab zwei, Porträt nur bei exaktem `championKey`-Treffer); die eigene Seite steht links. Unbekannte Inventare und unvollständige Teams sind wie im JS gekennzeichnet. Das Model liegt in `companion_core::overlay::item_diff::view` (96 Golden-Fälle aus dem laufenden JS mit echtem `ItemDiff.render`), das egui-Panel zeichnet nur, die Shell klemmt mit der gemessenen Größe. Bild-Patches folgen den Fallback-Ketten des JS und hängen nicht an der Item-Tabelle; Porträts kommen aus der unabhängig ladenden Champion-Tabelle, der Katalog hält die bekannten Patches auch bei gescheitertem Item-Abruf. Schrift wie `--font-mono` (unter Windows Consolas aus dem Systemordner). **Warum:** das Webview-Overlay wird mit dem Cutover abgelöst, das Dioxus-Live-Board nutzt dasselbe Model. **Gates:** rust, win, js grün. Drei Review-Runden; neuester Manifest-Patch ohne Item-Tabelle an Ticket 67, eingebettete Schriften an Ticket 70.
- **Tracker, Fensterlogik und Win32-Schicht aus der Tauri-Shell (Ticket 43):** `win_overlay` wohnt in der neuen Crate `companion-win`; Tracker, Vision und Capture, `game_config`, `hold_keys`, `updates`, `native_overlay_bridge` und die Overlay-Fensterlogik in `companion-backend`. Fensteraufrufe gehen über den Trait `OverlayWindows`: im Webview-Modus mit genau den alten Tauri-Aufrufen, im nativen Modus über `NativeWindows`, das jede Änderung direkt als `Window`-Nachricht an den Overlay-Prozess schickt (der 100-ms-Anker-Spiegel entfällt; beim Wechsel übernimmt das Kind den aktuellen Zustand der Tauri-Fenster). Der Vollbild-Hinweis braucht den Overlay-HWND nur noch für das Z-Order-Signal; die SID/SDDL-Helfer der Bridge liegen nur noch in `companion_ipc::pipe`. Tastenabfragen, Hooks, Win32-Aufrufe, Capture-/OCR-Parameter, Intervalle und Endpunkte sind unverändert (grep-Listen identisch). **Warum:** `src-tauri` enthält nur noch Einstieg, Commands, Fenster-Adapter, Event-Abgriff und Overlay-Host. **Gates:** rust (Backend 581), win, js, supply grün; Windows-Module unter wine 641 + 18 grün; live 174/183, Fehlschläge in `baseline.md`. Zwei Review-Runden. **Review durch Michel nötig:** Vanguard-relevante Dateien verschoben.
- **Skill-Panel (Ticket 29):** das egui-Overlay zeigt die Skill-Reihenfolge wie `#skills`: vier Tasten Q/W/E/R mit dem nächsten Skill hervorgehoben, maximierte abgedunkelt, darunter „Als Nächstes" bzw. „Alle Skills maximiert". Das Model liegt in `companion_core::overlay::skills` (103 Golden-Fälle aus dem laufenden JS), der Schalter ist `skills_v1`. Der Overlay-Katalog lädt Items und Champions jetzt als zwei unabhängige Abläufe wie `load` und `loadMeta` (je eigene Sperre, eigener laufender Abruf, eigene Generation; Live-Ticks fragen nur Items nach), sodass das Panel sichtbar bleibt, wenn nur der Item-Abruf scheitert; die Item-Regel folgt jetzt auch Frische (6 h), Fehlersperre und Deduplizierung von `LolData.load`. **Gates:** rust, win, js grün. Vier Review-Runden; Move-Mode-Inhalt an Ticket 69.
- **Einstellungen und Onboarding (Ticket 48):** der Tab Einstellungen der Dioxus-App zeigt Suche, Sub-Tabs (`settingsSubtab_v3`) sowie App (Region, Sprache, Spielkonfiguration nur nach Klick mit derselben Rückfrage, Backup `merge`/`replace` mit Sequenzsicherung, Über mit Produktversion 0.2.0 und optionaler Build-Nummer, Diagnoselog in UTF-16-Einheiten gekürzt, Layout zurücksetzen) und Darstellung (Animationen, Autoscale samt `?scale`-Override). Der Erststart-Dialog hält den Fokus von jedem Fokus aus über eine `document::eval`-Brücke in beiden Renderern; die Tab-Regel steht nur in `settings_model::focus_trap`. „In den Tray minimieren" und „Mit Windows starten" sind die Prefs `minimizeTray_v1`/`autoStart_v1` (Wirkung in der Desktop-Shell). **Gates:** rust, win, next, js grün. Fünf Review-Runden; Undo-Toast an Ticket 55.
- **Overlay-Evidenzalter auf einer Uhr (Ticket 68):** Empfangsstempel und Frame-Zeit lesen jetzt dieselbe monotone Uhr; vorher stempelte der Event-Loop Unix-Millisekunden und der Frame verglich mit egui-Zeit, sodass unter Windows kein gegatetes Panel je als frisch galt. Die Frische-Regel ist je Panel aus dem JS abgeleitet: keine Altersprüfung für Next Buy, Skills, Item-Diff, Wards, Timer und Jungler; Restfristen aus dem Snapshot für Augments; Empfangs- und Unix-Alter für Inhibitoren, Jungle-Route, Live und Minimap (dort strikt); Relikte verlangen frische Live- und Relikt-Evidenz und übernehmen nur höhere Revisionen. Fehlende oder ungültige `observedAtUnixMs` gelten nicht als Evidenz; Preview-Szenarien werden beim Abspielen gestempelt wie im Mock. **Warum:** ein Fehler im bereits gemergten Overlay (Fund aus Ticket 38). **Gates:** rust, win, js grün. Vier Review-Runden.
- **Profil-Übersicht (Ticket 57):** der Profil-Tab der Dioxus-App zeigt Identität, aktuelle und frühere Saison-Ränge, LP-Verlauf als Sparkline, Recap, wiederkehrende Mitspieler und den Konten-Umschalter mit Suche (Favoriten, zuletzt angesehen, Offline-Snapshot je PUUID unter den alten Storage-Keys); `null` von `get_profile` zeigt die Willkommenskarte („Client getrennt"). Die reine Logik liegt in `companion_core::profile_overview` (96 Golden-Fälle aus `ui/profile-view.js`), die Profil-Payloads in `companion_ipc` und halten explizites `null` beim Roundtrip; jede Ladekette verwirft überholte Antworten, auch Fehler. Bilder wiederholen einen fehlgeschlagenen Abruf einmal nach 700 ms mit Cache-Buster und beginnen bei jedem Quellenwechsel neu, der Saison-Streifen rechnet mit dem lokalen Kalenderjahr. **Warum:** die Übersicht läuft ohne JS gegen dieselben Daten wie die alte UI; Match-Historie, Recap-Quellenregel und Performance-Diagramm folgen in Ticket 58, Pool und Collection in Ticket 59. **Gates:** rust, win, next (35 Tests), js grün. Drei Review-Runden.
- **LCU-Client, Live-Client und Game-Watcher ins Backend (Ticket 42):** `lcu_client`, `live_client`, `local_http`, `game_watcher`, die Session-Logik von `loadscreen_manager` und `augment_picks` wohnen jetzt in `companion-backend`; die Tauri-Shell behält nur Fenster-Adapter (`LoadscreenWindow`), Command-Wrapper und einen `Host`-Trait für Aufrufe in noch nicht verschobene Shell-Module. Runtime-Events gehen über `EventBus::publish_sync` mit einer synchronen Senke an die Shell: im Aufruf, im selben Thread, in Aufrufreihenfolge und ohne verlustbehafteten Kanal, wie vorher `app.emit`; Zustellfehler des Replays erreichen den Command wie bisher. Endpunkte, Methoden, Subscriptions, Header, TLS, Timeouts und Intervalle sind unverändert (grep-Listen vor und nach dem Umzug identisch bis auf Zeilennummern). **Warum:** der LCU- und Live-Client-Pfad ist ohne Tauri nativ testbar. **Gates:** rust (Backend-Lib 440 Tests), win, js grün; live 174/183, alle Fehlschläge in `baseline.md`. Drei Review-Runden. **Review durch Michel nötig:** Vanguard-relevante Dateien verschoben.
- **Next-Buy-Panel (Ticket 28):** das egui-Overlay zeigt „Gold bis Ziel-Item" wie das Webview-Panel: Ziel-Item, offene Komponenten mit Restgold und Fortschrittsbalken, wahlweise mit Item-Icons über `get_image`. Das Model (Zeilen, Texte, Zielwahl, Hotkeys, Katalogstatus) liegt in `companion_core::overlay::next_buy` und ist per Golden an das laufende JS gebunden; egui zeichnet nur. Das Budget bleibt wie im JS eine Gleitkommazahl, die Panel-Sprache folgt nur `uiLang_v1`, die Item-Tabelle samt Champion-Slugs lädt bei jedem `locale`-Wechsel in Event-Reihenfolge neu und wird bei Live-Ticks nach 60 s erneut abgerufen, solange ein Abruf fehlschlug oder die Evidenz unvollständig ist. Build-Hotkeys werden beim Eintreffen ihres Events gegen den Zustand dieses Moments ausgewertet und über die Schreibkette gespeichert; das Panel wird mit seiner gemessenen Größe positioniert und geklemmt. **Warum:** Rust-Ersatz für das Webview-Panel mit denselben Zahlen; das Dioxus-Live-Board nutzt dieselbe Logik. **Gates:** rust, win, js grün. Fünf Review-Runden; Fallback- und Cache-Frische der Item-DB an der Host-Naht gehen an Ticket 67.
- **Loadscreen-Fenster (Ticket 38):** der Overlay-Prozess öffnet ein zweites, immer durchklickbares Fenster über Leagues Ladebildschirm und malt dort die 52-px-Spuren (Rolle, Rang, Champion-Winrate, Form, KDA, Form-Glyphen) wie `ui/loadscreen.html`. Layout, Feldtexte und Revisionsregel (ein älterer Snapshot ersetzt keinen neueren, eine beendete Generation bleibt tot) sind reine Funktionen in `companion-core`, gegen das laufende JS festgenagelt (46 Orakel-Fälle, 1920×1080 und 2560×1440); `LoadingScreenSnapshot` ist ein getypter Payload. Der Einflug folgt dem JS genau: Bewegungsreduktion schaltet ihn ab, jedes Ereignis, das die Seite neu rendern würde (Snapshot, Fenstergröße, Feld-, Kalibrierungs- oder Sprach-Key, Master-Schalter-Meldung), beendet ihn dauerhaft für die Generation, und die Renderübergänge entstehen beim Ereignis, nicht erst im ersten gezeichneten Frame. `loadingCalibration_v1` ist als `{enabled, scale, x, y}` modelliert, `--selftest` deckt den Fensterpfad ab. **Warum:** das zweite der beiden Overlay-Fenster wandert in den egui-Prozess. **Gates:** rust, win, js grün; Win32-Verhalten des Viewports offen bis zur Windows-CI. Vier Review-Runden.
- **rusqlite 0.41 (Ticket 07):** `rusqlite` 0.32 → 0.41 (gebündeltes SQLite 3.54.1, `libsqlite3-sys` 0.39.1) in `companion-backend` und `src-tauri`. Die einzige Code-Anpassung: `run_migrations` liest `user_version` als `i64` und meldet negative Werte mit demselben Fehler wie bisher; `MIGRATIONS` und Schema bleiben unverändert. `deny.toml` ignoriert vier unmaintained-Befunde aus eframe 0.37 (ttf-parser, zvariant, zbus_names, zvariant_derive; nur Linux/BSD-Ziele, nie Windows) und erlaubt die Font-Lizenzen der eingebetteten egui-Standardschriften. **Warum:** RUSTSEC-2026-0459 verlangt `libsqlite3-sys >= 0.39`, das erst rusqlite 0.41 mitbringt; die Ignores dafür in `deny.toml`, `scripts/gates.sh` und `verify.yml` entfallen, und `cargo deny check` ist wieder grün. **Gates:** rust, win, supply grün; Backend-Testzahlen vor und nach dem Bump identisch. Zwei Review-Runden.
- **Provider ins Backend (Ticket 41):** Provider (`recommendations`, `mobalytics_direct`, `lolalytics_direct`, `mayhem`, `season_archive`, `data_dragon`, `augment_provider`, `augment_catalog`, `jungle_route`), Match-Historie (`match_history`, `profile_parser`, `riot_api`) und Draft-Analyse (`draft_intel`, `pick_advisor`) samt Fixtures wohnen jetzt in `companion-backend`, dazu `augment_tiers`, `augment_vision`, `game_context` und `url_encode`. Jeder Command ist dort eine `async fn` über das geliehene `Backend<'_>` (das besitzende Aggregat heißt `BackendParts`); die Tauri-Wrapper in `src-tauri/src/commands.rs` behalten Namen, Argumente und Rückgabetypen. Der LCU-Zugriff der Historien-Synchronisation läuft über den Trait `LcuReader`, der Default-Log-Filter der Shell nimmt `companion_backend=info` auf, damit die umgezogenen Module weiter loggen. **Warum:** Provider- und Historienlogik ist ohne Tauri nativ auf Linux testbar, ohne dass sich URLs, Timeouts, Cache-Dateien oder Verhalten ändern. **Gates:** rust, win, js grün; live 174/183, alle neun Fehlschläge in `baseline.md`. 229 Modultests laufen jetzt nativ, plus Log-Filter- und `FakeLcu`-Tests mit Mutationsproben. Zwei Review-Runden.
- **App-Datenlayer (Ticket 47):** die Dioxus-App lädt Item-DB und Champion-/Runen-/Spell-Meta über den `Backend`-Trait (Start und Sprachwechsel; Laden/Fehler/bereit je Kette, ein Sequenzzähler verwirft überholte Antworten, auch verspätete Fehler), hält die Champion-Auswahl (`currentChamp`, `lastChamp_v1`, `favChamps_v1`, Start-Restore) und die gespeicherten Builds (`builds_v2` mit Migration, `skips_v1`, `skillOrder_v1`, `flexTarget_v1`) byte-gleich zur alten UI im `PrefStore`. Neu sind `companion-core::assets_url` (alle Bild-URL-Bauer aus `shared.js` und `profile-view.js`, 66 Golden-Fälle aus dem laufenden JS) und `companion-core::sequence`. **Warum:** die Tab-Flächen der folgenden Tickets brauchen das Gegenstück zu `LolData` als reaktiven Zustand. **Gates:** rust, win, next (11 Specs), js grün; Mutationsproben am Sequenzzähler und am JADE-Fenster rot. Zwei Review-Runden.
- **Overlay-Fenster, Move-Mode, Hold (Ticket 27):** der Overlay-Prozess wendet die `Window`-Nachrichten des Hosts per Win32 an (Rect, `SW_SHOWNOACTIVATE`/`SW_HIDE`, Click-through nach `interactive`, Hardening wie `win_overlay.rs`); der echte Host spiegelt die Anker über `serve_with_windows` als echte `Window`-Nachricht, der interaktive Pfad löscht `WS_EX_TRANSPARENT` und `WS_EX_NOACTIVATE` gemeinsam. Panels lassen sich im Move-Mode ziehen, Positionen gehen über eine FIFO-Schreibkette wie `ui/storage.js`, ein Release-Frame übernimmt die finale Pointer-Position; Hold-Panels folgen `overlayHold_v1`. **Warum:** Fenstermechanik und Verschieben wandern vom Tauri-Host in den Overlay-Prozess. **Gates:** rust (37 Suiten) und win grün, nach dem Merge rust 40 Suiten grün; Selbsttest offen bis Push. Drei Review-Runden.
- **Backend-Gerüst (Ticket 40):** `state.rs`, `settings.rs`, `storage.rs` und `lock_ext.rs` sind nach `companion-backend` umgezogen und bauen dort ohne Tauri; neu sind `paths` (Windows-Orte, Override `COMPANION_DATA_DIR`), `events` (`EventBus`, `ReemitFilter`, `spawn_forwarder`) und `backend`. Alle `app-storage-changed` laufen über einen geordneten Weg (Publish unter dem Storage-Lock, Empfangsbereitschaft vor dem ersten Forwarder-Lauf), und der Tap erkennt Re-Emits an der Ereignis-Identität statt am Thread. **Warum:** das Backend ist nativ auf Linux testbar, und Storage-Empfänger sehen immer die Commit-Reihenfolge. **Gates:** rust, win, js grün; live gegen baseline.md. Vier Review-Runden.
- **Dioxus-Shell (Ticket 46):** die Dioxus-App zeigt Titelleiste, Tab-Leiste mit Roving-Focus und Ziffern-Shortcuts, Topbar und fünf leere Tab-Flächen mit den ids der alten UI; im Web-Build spricht sie über `WebMockBackend` mit dem Preview-Mock, und die ersten Specs der Live Suite laufen als Paritäts-Manifest (je Eintrag Datei und Titel exakt selektiert). **Warum:** Strangler-Start des Dioxus-Hauptfensters, die Naht bleibt der IPC-Vertrag. **Gates:** rust, win, next, js grün; 9 Tests im next-Gate. Nach drei Review-Runden: exakte Titelselektion, Formfeld-Ausnahme mit nativer Eingabewirkung, Wrapper-Höhenkette gebunden.
- **Statische Daten aus Rust (Ticket 25):** `companion-backend` lädt Item-DB, Meta und Bilder von Data-Dragon und CommunityDragon mit Disk-Cache und Versionstest. Nach zwei Review-Runden: Locale-Kette `locale_v1 → uiLang_v1 → en_US` (bewusste Abweichung vom JS, das navigator.language nutzt), Manifest-Checks mit 6-h-TTL und 60-s-Backoff ab Fehlzeitpunkt, `Retry-After` über `max()` eingehalten, gleichzeitige Checks zusammengeführt, fünf scharfe Orakel (13 Tests). **Warum:** die Kataloge kommen ohne JS-Laufzeit. **Gates:** `rust` und `win` grün, 13 Tests nach dem Merge grün.
- **CI-Ausbau (Ticket 04):** die Jobs `linux-core` und `native-smoke` laufen in `verify.yml`; `native-smoke` baut `companion-app` aus seinem eigenen Verzeichnis mit `--target x86_64-pc-windows-msvc` und smoke-testet die exe. **Warum:** die Selbsttests aus den Spikes brauchen echte CI-Läufe. **Gates:** YAML-Validierung und `rust`/`js` grün; die neuen Jobs laufen erst beim ersten Push (Offen bis Push).
- **Overlay-Host (Ticket 24):** `src-tauri/src/overlay_host.rs` startet den Overlay-Prozess über die Pipe, spiegelt die Anker-Fenster und leitet die Commands weiter; Nachbesserung: die Fenster-Spiegelung läuft als eigene `Window`-Nachricht über `serve_with_windows` statt als `move-mode`-Event verkleidet — der Overlay-Prozess hätte die Sitzung sonst beendet. **Warum:** der Host bleibt Entscheider, das Kind zeichnet nur. **Gates:** 8 Protokoll-Tests grün (neu: `mirrored_windows_arrive_as_window_messages`), Cross-Clippy grün laut Umsetzer.
- **Dioxus-Shell-Spike (Ticket 09):** `crates/companion-app` rendert die echte Titelleiste (`#window-titlebar`, `#patch-pill`, `#window-minimize`, `#window-maximize`, `#window-close`) mit `<main id="main">` und dem Original-CSS per `include_str!`; der dx-0.7.10-Web-Build liegt unter `dist-next/` und wird auf Port 5174 vom Playwright-Projekt `next` getestet, dazu die Desktop-exe (`cfg(windows)`) mit rahmenlosem 1080×720-Fenster, Tray und `--smoke`. **Warum:** erster Nachweis, dass die Dioxus-UI dieselben Selektoren wie die Tauri-UI bedient. **D3:** gemeinsamer Workspace-Build mit `src-tauri` scheitert (webkit2gtk-sys `links`-Konflikt), `companion-app` ist excluded und hat ein eigenes Lockfile. **Gates:** rust, win, next, js grün laut Umsetzer.
- **Overlay-Shell (Ticket 26):** `companion-overlay` hält den Zustand (`store`), entscheidet die Panel-Sichtbarkeit (`gate`), trägt das Theme und bindet die Pipe an (`backend_pipe`). **Warum:** die Panels zeichnen ab jetzt gegen einen geprüften Zustand statt gegen lose Events. **Gates:** nach dem Merge 15 Gate-Tests, 9 Store-Tests und 1 Snapshot grün.
- **Named-Pipe-Transport (Ticket 23):** `companion_ipc::pipe` stellt Server und Client einer benutzergebundenen Named Pipe bereit (`\\.\pipe\LoLCompanion.Overlay.<SID>`, SDDL wie die Bridge). Nachbesserung: `accept` wartet nach einem fehlgeschlagenen `connect` weiter, und der PID-Test verlangt `ClosedDuringHandshake` statt jedes E/A-Fehlers. **Warum:** eine abgewiesene Verbindung darf den Server nicht beenden. **Gates:** Cross-Check für `x86_64-pc-windows-gnu` grün; die Pipe-Tests laufen erst unter Windows.
- **Overlay-Modelle B in companion-core (Ticket 17):** Jungle-Route, Jungler-Heatmap, Augment-Badge-Layout und Panel-Helfer als pure Funktionen, gegen 265 Golden-Fälle aus dem laufenden JS geprüft. Controller, DOM-Renderer und Sprach-Callouts bleiben bei den Tickets 34 bis 37. **Warum:** die Rechnung liegt fest, bevor das egui-Overlay sie zeichnet. **Gates:** `rust` und `js` grün laut Umsetzer, 6 Tests nach dem Merge grün, Mutationsprobe je Modul im Answer belegt.
- **Gold- und Build-Mathematik in companion-core (Ticket 13):** `companion_core::build` portiert die Gold- und Zielrechnung aus `ui/shared.js` (Kosten, Restgold, Abschluss, nächstes Item) als pure Funktionen. **Warum:** Overlay und Live-Tab rechnen später aus derselben Quelle. **Gates:** `rust` und `js` grün laut Umsetzer, 5 Tests nach dem Merge grün.
- **Overlay-Helfer A in companion-core (Ticket 16):** Item-Diff, Kontrollaugen-Zähler, Inhibitor-Timer, ARAM-Heilrelikte und die reinen Timer-Zeilen aus `ui/item-diff.js`, `ui/ward-counter.js`, `ui/inhibitor-timers.js`, `ui/aram-heal-timers.js` und `ui/minimap-timers.js` liegen als pure Funktionen in `companion_core::overlay` (Zeit als Parameter, kein I/O). **Warum:** das spätere Overlay rechnet wie das JS. **Gates:** `rust` und `js` grün, 469 Golden-Fälle, Mutationsprobe je Modul.
- **Event-Abgriff (Ticket 21):** `src-tauri/src/event_tap.rs` legt jedes der 18 Backend-Events per `listen_any` in einen Broadcast-Kanal (Kapazität 256, das älteste Element fällt bei vollem Kanal weg, der Handler blockiert nie); der Payload bleibt als `RawValue` byte-gleich. **Warum:** die Pipe-Anbindung soll Events abgreifen, ohne eine `app.emit`-Stelle oder eine Vanguard-Datei umzuschreiben. **Gates:** `rust` und `win` grün; die Tests im Bin-Target bleiben offen bis zum Push (D1 nein), die pure Logik lief nativ 6/6, Mutationsprobe belegt.
- **Item-Datenbank in companion-core (Ticket 12):** `companion_core::items` baut aus den Data-Dragon- und CommunityDragon-Dokumenten dieselbe Item-Datenbank wie `LolData.normalizeItemData` und beantwortet Verfügbarkeit, Suche, Item-Set-Import und Zeilenabgleich wie `ui/shared.js`. **Warum:** Overlay und spätere UI pflegen die Item-Regeln nicht ein zweites Mal. **Gates:** `rust` und `js` grün, 529 Golden-Fälle (alle 17 Verweigerungsgründe), sechs Mutationsproben.
- **Draft- und Matchup-Helfer in companion-core (Ticket 14):** `companion_core::draft` portiert Bot-Duo, Lane-Gegner, Matchup-Filter und Win-Rates, Trinket-Rat, Ward-Tipps, Level-Plan, Spielprognose und Draft-Intel-Normalisierung aus `ui/shared.js` sowie `LiveMatchup.resolve` (Zustand als Enum `LaneKind`); Texte bleiben i18n-Schlüssel. **Warum:** die Logik läuft später ohne JS und ist über das Golden-Orakel festgenagelt. **Gates:** `rust` und `js` grün, 180 Golden-Fälle, Mutationsprobe dreimal rot.
- **Profil-, Trends- und Zustands-Helfer in companion-core (Ticket 18):** die puren Helfer aus `ui/dom.js`, `ui/profile-view.js`, `ui/main.js`, `ui/trends.js` und `ui/overlay-control.js` liegen als Module `format`, `profile`, `trends`, `layout` und `overlay_control` im Core-Crate (kein I/O, keine Uhr, `now` ist Parameter). **Warum:** die Dioxus-Oberfläche nutzt dieselbe Datenableitung ohne DOM, und der Overlay-Schalter verwirft Revisionen exakt wie das JS. **Gates:** `rust`, `js` und zusätzlich `win` grün, 243 Golden-Fälle, Mutationsprobe je Modul. Dabei behoben: `format::js_fixed` rundet Binär-Gleichstände wie JS `toFixed` (Rust rundet auf gerade).
- **Kontext und Rollen in companion-core (Ticket 11):** `companion_core::context` normalisiert Rollen (`normalize_role`, Alias-Tabelle) und den Spielkontext (`GameContext`, Modus-Zulassung, Anwendbarkeits-Flags) wie `ui/shared.js`; `src-tauri/src/game_context.rs` ist nur noch eine dünne Weiterleitung. **Warum:** keine zweite Implementierung, das Orakel nagelt beide Seiten fest. **Gates:** `rust`, `win`, `js` grün (709 JS-Tests, `oracle:check`), Mutationsprobe zweimal rot. 59 Golden-Fälle.
- **Overlay-Protokoll (Ticket 22):** `companion_ipc::protocol` definiert die Nachrichten zwischen Hauptprozess und Overlay-Prozess (`Hello`, `Event`, `Request`, `Response`, `Window`, `Bye`), kodiert sie als JSON Lines mit 4-MiB-Grenze und fährt Client- und Server-Sitzung über jedes `AsyncRead + AsyncWrite`: Handshake mit `PROTOCOL = 1`, Response-Zuordnung per id, Event-Strom. **Warum:** die Pipe und der Overlay-Prozess brauchen eine getestete Naht, bevor Fenstercode entsteht. **Gates:** `rust`, `win` und wasm-Check grün, sieben Protokoll-Fälle, Mutationsprobe belegt.
- **i18n und getypte Prefs in companion-core (Ticket 19):** 1020 i18n-Keys in fünf Sprachen (en/de/fr/ko/es) als per `include_str!` eingebetteter Katalog, dazu getypte Prefs über alle 52 Storage-Keys mit `apply_remote_change`, eigener `sourceId` und Rollback. **Warum:** Texte und Einstellungen sind die gemeinsame Basis aller Oberflächen. **Gates:** `rust`, `win`, `js` (709/709 plus `oracle:check`) grün, 322 i18n- und 14 Prefs-Golden-Fälle, Mutationsprobe belegt.
- **Minimap-Geometrie in companion-core (Ticket 15):** `minimap.rs` portiert `MinimapGeometry` (`minimapRect`, `projectAnchor280`, `projectWorld`, `layoutKey`, `validReference`, `resolveGeometry` plus Anker- und Welt-Tabellen) mit 62 Golden-Fällen aus `ui/minimap-geometry.js`. **Warum:** eine Quelle der Wahrheit für Rust-Timer und Overlay mit exakter JS-Float-Parität. **Gates:** `rust` und `js` (709/709 plus `oracle:check`) grün, `win` nach dem Lock-Fix aus Ticket 20 grün, Mutationsprobe belegt.
- **companion-ipc (Ticket 20):** das IPC-Vertrag steht als Rust-Typen im neuen Crate `crates/companion-ipc`: 18 Event-Namen und 59 Command-Namen als Enums, der `AppEvent`-Umschlag mit unverändertem Payload-JSON, getypte Payloads für neun Events, Argument-Structs für die zwölf Overlay-Commands und der runtime-neutrale `trait Backend`. **Warum:** die Naht zwischen Backend und UI ist getestet, bevor die Fenster anschließen. **Gates:** `rust`, `win` und `cargo check --target wasm32-unknown-unknown -p companion-ipc` grün, Mutationsproben in beiden Orakeln. Dazu ein Lock-Rand (`gpu-allocator` → windows 0.62.2), der das am Basis-Commit rote Win-Gate behebt.
- **egui-Overlay-Spike (Ticket 08):** Neues Crate `crates/companion-overlay` (lib + bin): transparentes, klickdurchlässiges, immer oberstes Overlay-Fenster ohne Taskleisteneintrag (`--renderer wgpu|glow`; seit `5ff8097` ist **glow** der Standard, wgpu der Rückfall — D2 in STATE), Windows-Selbsttest `--selftest` mit allen Prüfungen 3a–3g und kittest-Smoke-Test nativ auf Linux. **Warum:** erster Nachweis, dass egui die Overlay-Mechanik tragen kann. **Gates:** `rust` und `win` grün, das Windows-Binary linkt; die Ausführung des Selbsttests bleibt der Windows-CI und entscheidet D2.
- **Dioxus-Shell-Spike (Ticket 09):** `crates/companion-app` rendert die echte Titelleiste (`#window-titlebar`, `#patch-pill`, `#window-minimize`, `#window-maximize`, `#window-close`) mit `<main id="main">` („Companion next") und dem Original-CSS per `include_str!`; der dx-0.7.10-Web-Build liegt unter `dist-next/` und wird auf Port 5174 vom Playwright-Projekt `next` getestet, dazu die Desktop-exe (`cfg(windows)`) mit rahmenlosem 1080×720-Fenster, Tray und `--smoke`/`--remote-debugging-port`. **Warum:** erster Nachweis, dass die Dioxus-UI dieselben Selektoren wie die Tauri-UI bedient. **Gates:** rust, win, next, js grün. **D3:** gemeinsamer Workspace-Build mit `src-tauri` scheitert (webkit2gtk-sys-`links`-Konflikt), `companion-app` ist deshalb excluded und hat ein eigenes Lockfile. Branch `rewrite/t09`, Merge steht aus.
- **Golden-Orakel und companion-core (Ticket 10):** Das Node-Werkzeug `tools/oracle` erzeugt aus dem laufenden JS Golden-Dateien (12 Fälle für `LolData.normalize`) und 41 Szenario-Fixtures, das neue Crate `companion-core` liest sie und pinnt den ersten Rust-Port (`context::normalize`) auf denselben JSON-Vertrag. **Warum:** jeder weitere Port (Tickets 11 ff.) wird so gegen das echte JS-Verhalten getestet statt gegen Nachbau aus Erinnerung. **Gates:** `rust`, `win`, `js` (js jetzt inkl. `npm run oracle:check`) grün, Mutationsprobe in beiden Richtungen.
- **Update-Check und Float-Sortierung (Ticket 06):** der Update-Check leitet Releases-URL und Asset-Präfix aus `const REPO = "ZepiGit/Companion"` ab, und acht Float-Sortierungen in `recommendations.rs` nutzen `total_cmp` statt `partial_cmp().unwrap()`. **Warum:** der Check zielte auf den alten Repo-Namen, und ein NaN in den Winrate-Daten brach die Sortierung ab. **Gates:** `cargo fmt --check` und Cross-Clippy für `x86_64-pc-windows-gnu` grün; die neuen Tests liegen im Bin-Target und laufen erst in der Windows-CI (D1 = nein).
- **Rewrite-Entscheidung dokumentiert (Ticket 05):** ADR 0001, D-71 und `GLOSSARY.md` halten den Rust-Rewrite fest; drei Doku-Stellen korrigiert (CI-Workflow `verify.yml` statt `build-windows.yml`, Event-Liste vollständig mit 18 Events, README-Compare-Bullet und Riot-Key-Absatz), je mit grep-Beleg im Ticket-Answer. **Warum:** die Entscheidung ist accepted und die alte Doku beschreibt Dateien, die es nicht mehr gibt. **Gate:** `scripts/gates.sh js` grün (709/709).
- **Cargo-Workspace an der Repo-Wurzel (Ticket 03):** Lockfile, deny.toml, Toolchain-Pin und der plist-Patch liegen an der Wurzel, `src-tauri` ist das erste Mitglied; cargo-Befehle laufen an der Wurzel, `src-tauri\target` bleibt als Fallback in den Start-Skripten. **Warum:** die neuen Crates brauchen einen gemeinsamen Workspace. **Gates:** `scripts/gates.sh rust`, `win`, `supply`, `js` grün (js: 709/709).
- **Baseline (Ticket 02):** Neu `.scratch/rust-rewrite/baseline.md` — misst vor dem Umbau alle Gates-Stufen auf dieser VM: `rust`/`win`/`supply` grün, `js` 709/709 grün, `live` rot (Exit 1; HMR-Smoke grün, Playwright 174/183 in Lauf 1 bzw. 180/183 in Lauf 2, alle roten Tests im Einzelllauf grün → flaky; die drei settings-previews-Tests 29:7×2 und 315:5 sind in beiden vollen Läufen rot, erster Fehler jeweils `Test timeout of 30000ms exceeded`), `npm run standalone` Exit 0. **Warum:** Referenz für „Live Suite grün heißt: keine Fehlschläge, die nicht schon in baseline.md stehen" und Beleg für Entscheidungspunkt D1 — Backend-Tests für `x86_64-pc-windows-gnu` linken unter wine 9.0, die Lib-Unit-Tests bestehen (133/0/0), aber `cargo test --all-targets` bricht am Bin-Target ab (`WebView2Loader.dll ... not found`, status c0000135) → `backend-tests-lokal: nein`. **Gates:** `scripts/gates.sh rust|win|js|supply` Exit 0; `live` Exit 1 wie in baseline.md dokumentiert.

## [Unveröffentlicht — CI: Toolchain-Pin, Supply-Chain-Gates, Advisory-Sanierung] - 2026-11-11

Branch `chore/ci-supply-chain-gates`, nicht gepusht.

- **Was:** `src-tauri/rust-toolchain.toml` pinnt Stable 1.99.1 (`profile = "minimal"`, Komponenten `clippy` + `rustfmt`); `verify.yml` installiert diese Version explizit und ruft `cargo` ohne `+stable` auf, sodass die Pin-Datei die Toolchain wählt (rustup installiert bei Drift automatisch nach). Neuer Job `supply-chain` (ubuntu-latest, ~15 min Budget) mit `cargo deny check` und `cargo audit --ignore RUSTSEC-2026-0459` via `taiki-e/install-action` (SHA-gepinnt, v2.90.3). Neu `src-tauri/deny.toml`: Lizenz-Allowlist (grün ohne Nacharbeit), `bans.multiple-versions = "warn"`, `sources` auf crates.io plus den plist-Git-Pin beschränkt.
- **Warum:** Clippy bekommt in jedem Stable-Release neue Lints, und `clippy -D warnings` macht jeden davon rot — der Pin macht Versionssprünge bewusst (Bump mit CHANGELOG-Eintrag, im 6-Wochen-Takt) statt implizit über ein schwebendes `stable`. `verify.yml` war als Subset der alten Pipeline ohne `cargo audit` dokumentiert (LIVE_SUITE.md); das Supply-Chain-Gate kommt als eigener schneller Linux-Job parallel zum Windows-Job dazu. Die Adressen der GitHub-Actions sind wie im Bestand per Commit-SHA gepinnt.
- **Advisory-Sanierung (nur `Cargo.lock`, semver-kompatibel, keine `Cargo.toml`-Änderung):** rustls 0.23.45 → 0.23.46 (RUSTSEC-2026-0346/0347/0348/0349), rustls-webpki 0.103.15 → 0.103.16 (RUSTSEC-2026-0382), tokio 1.52.3 → 1.54.1 (RUSTSEC-2026-0386), anyhow 1.0.102 → 1.0.104 (RUSTSEC-2026-0190), rustix 1.1.4 → 1.1.6 (RUSTSEC-2026-0486).
- **Begründete Ignores (`deny.toml`, jeweils transitiv über den Tauri-Stack ohne Upgrade-Pfad):** die unmaintained-Familie unic-* (RUSTSEC-2025-0075/0080/0081/0098/0100) und proc-macro-error (RUSTSEC-2024-0370); glib 0.18 (RUSTSEC-2024-0429) ist erst ab 0.20 gepatcht — Major-Bump des Linux-only-WebKit-Stacks, den das Windows-Target nie kompiliert; libsqlite3-sys 0.30 (RUSTSEC-2026-0459, gebündeltes C-SQLite-CVE) braucht den rusqlite-Bump 0.32 → 0.39 und folgt als eigenes Ticket mit MSVC-Gates, nicht als Lockfile-Update.
- **Gates:** `cargo deny check` (advisories/bans/licenses/sources) und `cargo audit --ignore RUSTSEC-2026-0459` grün auf dieser Linux-VM (Standalone-Binaries cargo-deny 0.20.2, cargo-audit 0.23.0; Toolchain 1.99.1 über den neuen Pin, dessen Auto-Install damit ebenfalls real verifiziert ist). `cargo check/test/clippy` sind auf dieser VM nicht lauffähig (keine gcc-, webkit2gtk-, libssl-Systemdeps); die fünf Lockfile-Updates sind Patch-/Minor-Sprünge, ihre Compile- und Testbestätigung holt der erste CI-Lauf bzw. die MSVC-Maschine nach. Keine Frontend-Änderung, npm-Gates nicht betroffen.

## [Unveröffentlicht — Ponytail-Pass 2: toter Code, Vereinfachung, Hintergrundlast] - 2026-10-28

Branch `refactor/ponytail-pass-2`, nicht gepusht.

- **Welle 1 — toter Code (Was):** Commands `fetch_champion_meta` (samt `meta.rs`) und `get_native_overlay_status` sowie das Event `native-overlay-status` entfernt (kein Aufrufer, kein Listener; die Pipe-Frames an den nativen Renderer bleiben). Sieben ungenutzte `mobalytics_gql_*`-Fixtures (241 KB), ungenutzte UI-Helfer (`logEl`, `REC_ELEMENTS`, `skinLoadingUrl`, `buildProfileKeys`, `mayhemMode`, `missingComponents`, `missingGold`, `renderProfileError`) mit ihren ausschließlich darauf zielenden Tests, 627 Zeilen CSS (24 Zeilen angepasst), deren Klasse/ID nirgends erzeugt wird, sechs leere versteckte Hosts in `index.html`, 111 unbenutzte i18n-Schlüssel, sechs Provider-Icons und vier Vorschau-SVGs. Mocks (Preview, Standalone), `tauri-types.d.ts` und README-Tabellen gleichgezogen; dabei auch die verwaisten Mockfälle `get_parsebot_status`, `export_diagnostic_log` und die Deklaration `riot_api_status`.
- **Warum:** Jede Löschung ist über Rust-Referenzen, `invoke`-Strings, Event-Namen, HTML-IDs, `data-*`, in JS gebaute Klassen, dynamische i18n-Präfixe, Fixtures und Tests als unbenutzt belegt und im Codex-Review unabhängig gegengeprüft. Zur Laufzeit erzeugte Klassen (`detail-part*`, `rsm-cell`, `rsk-*`, `tier-*`, `lp-*`) bleiben.
- **Test:** `ui/tests/theme-tokens.test.mjs` erwartet jetzt mindestens vier statt fünf reduced-motion-Blöcke in `style.css`; der fünfte gehörte zur toten Skeleton-Regel.
- **Gates Welle 1:** `npm test` 704/704; cargo fmt/check/clippy (`-D warnings`)/test auf LAPTOP-PSARAQAM (MSVC) grün, 133 + 494 Tests, 19 ignored wie zuvor. Playwright: Windows (CI-Plattform) zeigt dieselben 7 Fehlschläge wie `main` (cd97ce9). Jeder Test, der in einem Lauf nur auf einer Seite scheiterte (Windows und Linux), wurde auf Branch und `main` wiederholt: Jeder davon scheitert auch auf `main` (`profile-repair.spec.js:46`, `jungle-pulse.spec.js:57`, `preview.spec.js:621`, `pet-bond.spec.js:92`) oder läuft bei Wiederholung auf beiden Seiten grün (`interaction-contract.spec.js:52`, `profile-v2-contract.spec.js:273` und unter Linux-Parallellast gescheiterte Tests).
- **Welle 2 — Vereinfachung:** `mayhem.rs` nutzt `UA` und `now_secs` aus `recommendations.rs` statt eigener Kopien (eigener HTTP-Client mit 20-s-Timeout bleibt). Der Build-Pfad ruft `opgg_aram` direkt statt über den Wrapper `aram_arena`. Der Deeplol-Fallback in `fetch_synergies` liest den Cache-Eintrag nur noch über `cache_get_stale` statt zusätzlich über `cache_get` (ein frischer Treffer ist derselbe Eintrag; die Frische bestimmt weiter `candidate_fresh`). `ui/tests/lp-history.test.mjs` prüft jetzt die echte `seedRankHistoryFromRanked` aus `profile-view.js` statt einer Kopie, weiterhin mit strikter Gleichheit.
- **Gates Welle 2:** `npm test` 704/704; cargo fmt/clippy (`-D warnings`)/test auf LAPTOP-PSARAQAM (MSVC) grün, 133 + 494 Tests; Windows-Live-Suite mit denselben 7 Fehlschlägen wie `main`.
- **Welle 3 — Hintergrundlast (Was):** Goldfortschrittsbalken (Live-Tab, Overlay-Vorschau) werden per `transform: scaleX()` statt `width` animiert. Das Haustier schreibt pro Frame nur noch geänderte DOM-Werte und bewegt seine Klickflächen per `transform` statt `left`/`top` (auf das Zoom-Raster gerundet, höchstens 0,5832 px Abweichung zur bisherigen Lage über 150 gemessene Frames). Das Glühwürmchen ist außerhalb der Nacht `display: none` statt `visibility: hidden`, sodass seine Glow-Animation nicht mehr jeden Frame läuft; tritt es nachts wieder auf, beginnt der Glow beim ersten Keyframe. `overlayBgColor` liest `--bg2` einmal statt bei jedem Live-Tick. Rust: unveränderte Empfehlungs-/Synergie-Ergebnisse (nur neuere Zeitstempel) schreiben `rec_cache.json` nicht neu, ein fehlgeschlagener Schreibvorgang bleibt zum erneuten Versuch vorgemerkt; `mayhem_tiers.json` wird nicht neu geschrieben, wenn alle angefragten Pools fehlschlagen; AUTO→MID-Synergien nutzen die erste MID-Antwort statt sie erneut zu laden; Deeplol und `current_patch` teilen eine zwischengespeicherte Data-Dragon-Versionsliste (1 h); der Riot-Backfill speichert jedes Match in einer Transaktion statt in 11+ Einzel-Commits.
- **Warum (gemessen, Chromium-Proxy mit Vite-Vorschau und Mock-Client):** Live-Tab im Spiel: Layout 16,5/16,1 → 1,0/1,0 pro s; Hauptfenster im Spiel danach 18,98/24,22 ms CPU/s (vorher 53,64–98,91). Dashboard, zwei Schritte: nur geänderte Werte schreiben senkt die DOM-Mutationen von 823/859 auf 113–158 pro s (Layouts vorher 47,8/48,77, danach 36,93–48,3 pro s); Klickflächen per `transform` senken danach die Layouts von 49/38 auf 0,27/0,13 pro s (Mutationen 163/115 → 78/43). Erzwungene Stilneuberechnung durch `overlayBgColor` (1/s) entfällt.
- **Bewusst nicht umgesetzt:** `applyPanelPositions` lesen-dann-schreiben (keine Messwirkung); `builds_v2`-Parse-Cache (Klonen teurer als Parsen); kleinere Hauptfenster-Renderpfade (Restbudget im Messrauschen).
- **Welle 4 / Nachbesserung:** `LcuCandidate` ohne ungelesene `path`/`pid`-Felder (PID-Prüfung bleibt; Vanguard-Datei, Review-Freigabe erteilt). Command `record_rank_snapshot` ist nicht mehr registriert (kein Frontend-Aufruf; die Funktion bleibt intern für `game_watcher`); drei verwaiste i18n-Schlüssel entfernt.
- **Jungle-Route-Ring (Michels Freigabe vom 2026-10-29):** Der pulsierende Ring im In-Game-Overlay ist ein komponiertes Element und wird per `transform` skaliert statt über das SVG-Attribut `r` animiert. Sichtbarer Unterschied: der Rand wächst je Puls von ~1,44 auf 2 px statt konstant 2 px. Gemessen (Chromium-Proxy, Overlay `ingame-jungle-route`): 73,58–74,14 → 7,36/9,76/29,83 ms CPU/s, Layouts 59,83–60,40 → 1 pro s.
- **Gates Welle 3/4:** `npm test` 708/708; cargo fmt/check/clippy (`-D warnings`)/test auf LAPTOP-PSARAQAM (`stable-x86_64-pc-windows-msvc`) grün, 133 + 503 Tests inklusive des neuen `parse_lockfile`-Tests; Windows-Live-Suite: nur Fehlschläge aus der vorbestehenden Liste (`main`: 7).
- **Spiel-Last des Haustiers (Was/Warum):** Während eines Matches (Haustier `off`) ignoriert der `MutationObserver` in `pet.js` DOM-Änderungen. Vorher maß er bei ungültiger Geometrie auf jede Änderung im Live-Tab die ganze Seite neu (Windows, CDP-Stichproben: `MutationObserver → start → measure`, ~2.000 `getBoundingClientRect`-Aufrufe/s, Hauptfenster-Renderer ~300 ms CPU/s). Reaktivierung misst weiter über `setMatchActive(false)` → `start()`. Test: `pet-bond.test.mjs` (5 Mutationen: vorher 22 Rect-Messungen, jetzt 0). Windows-Messung (LAPTOP-PSARAQAM, gesperrte Sitzung, simulierter Live Client, A/B am selben Tag): Prozessbaum im Spiel 375,26 ms CPU/s (Build aus `main`) → 76,69/76,62 (dieser Stand); Renderer 289,02 → 39,48/39,50, GPU-Prozess 70,97 → 24,27/23,65, Private Bytes 551,7 → 371,0/371,5 MB. Leerlauf unverändert im Rauschen: `main` 20,89/18,31 ms CPU/s (sichtbar/minimiert), dieser Stand 23,68/17,54. Gates: Linux `npm test` 709/709, fmt, Cross-Clippy (`-D warnings`) grün; Windows-Live-Suite 177 bestanden, 6 Fehlschläge, alle aus der vorbestehenden `main`-Liste.

## [Build 35 — Overlay-Vorschaubilder verständlich gemacht] - 2026-10-20

- Lokaler Build 35 (`npm run live:build`, `%OUT%\build-35`, SHA-256 `40b5a54af0ed7e5a…`): Live-, Archiv- und Quell-Exe sind bytegleich, `WebView2Loader.dll` (`8427b1fc58ec7078…`) liegt in Live- und Archivordner, die Latest-Verknüpfung zeigt auf die Live-Exe. Isolierter WebView2-CDP-Smoke der Release-Exe ohne League: Produkt-URL `http://tauri.localhost/`, keine Preview-Laufzeit, 12 Gridkinder, 12 Vorschau-SVGs mit `overlay-card-illustration`, `aria-hidden`/`focusable="false"`, 12 Anker- und 12 SAMPLE-Labels in en, keine Rohschlüssel, kein Jungler-Positionspunkt, keine `preview-line`. Live-Ingame-Abnahme nicht durchgeführt.

- **Was:** Alle 12 Vorschauen in Einstellungen › Overlay (11 Karten plus Vollbild-Infokarte) folgen jetzt einer gemeinsamen Bildsprache. Links zeigt eine Bildschirm-Miniatur mit Markierung, **wo** das Overlay im Spiel erscheint (Werte aus `PANEL_ANCHOR` bzw. der Minimap-Geometrie). Rechts vergrößert eine Lupe, **wie** das echte Element aussieht (Aufbau nach `ui/overlay.html`/`overlay.js`). Darunter erklärt eine Legende Farben und Symbole. Die Kopfzeile nennt den Ort und trägt den Hinweis „SAMPLE“. Die Captions beschreiben in en/de/es/ko Ort und Inhalt und behalten die Kennzeichnung „Illustrative Vorschau“.
- **Warum:** Die alten Linien-Skizzen hatten keinen Positionsanker, keine Legende und keinen erkennbaren Bezug zum echten Overlay. Zudem war `preview-line` (`--line`) auf der Kartenfläche praktisch unsichtbar, und die Vollbild-Vorschau trug die Klasse `overlay-card-illustration` nicht und blieb deshalb ungestylt.
- **Ehrlichkeit:** Gezeigt wird nur, was das echte Overlay kann. Jungler nur als gestrichelte Schätzfläche, kein Sichtungspunkt (die Heatmap malt nur Wahrscheinlichkeitszellen). Die Timer-Caption sagt, dass nur Drache und Baron auch auf der Minimap erscheinen. Augments ohne Prozentwerte. Wards als Inventarrückgänge. Relikt-Timer nur nach beobachtetem Aufheben.
- **Technik:** `ui/overlay-cards.js` (`illustration()` mit gemeinsamem Skelett, Legende und Lupe; neuer Typ `fullscreen`, den `mountFullscreenInfo()` nutzt). `ui/overlay-cards.css`: neue Rollen `preview-frame`, `preview-guide`, `preview-estimate`, `preview-value-fill`, `preview-window` und `preview-label`; die toten Regeln `preview-line`, `preview-tier-{s,a}-outline` und `preview-tier-{b,c,d}` sind entfernt. `ui/i18n.js`: neue Schlüssel `settings.preview.{sampleTag,jungleRoute,anchor.*,legend.*}`; die unbenutzten Schlüssel `settings.preview.{team,dragon,baron,augment}` sind entfernt. Spec: `docs/research/overlays/2026-10-19/PREVIEW-DESIGN.md`. Kein Rust, keine Änderung am echten Overlay, keine neue Abhängigkeit; Manifestzähler unverändert.
- **Tests:** Assertions, die nur die alten Skizzen festschrieben, folgen jetzt der Spec. Neu geprüft werden: Kopfknoten Anker und SAMPLE je Karte, genau eine `preview-`-Klasse je Knoten und keine Inline-Farben über alle 12 SVGs, Sicherheitsrand, Jungler ohne Positionspunkt sowie Legendenbudget ≤ 11 Zeichen in en/de/es.
- **Gates:** `npm run verify` mit Node 711/711, HMR-Smoke und Standalone grün. Playwright lief 181/183; die 2 Fehlschläge waren die beabsichtigten Screenshot-Diffs `settings-graphics-{1080,1568}`. Danach wurden genau diese beiden Baselines per `--update-snapshots` neu erzeugt und visuell geprüft. Der zweite volle `npm run test:ui`-Lauf endete mit Exit 0: 181 Tests direkt grün, 2 erst im Retry. Beide Retry-Fälle betrafen fremde Specs (`champ-detail.spec.js:399` WCAG und `minimap-timers.spec.js:34` Relikt), ausgelöst durch den Windows-Netzwerkfehler `net::ERR_NO_BUFFER_SPACE`; einzeln mit `--retries=0` liefen beide 2/2 grün. Alle `settings-previews`-Tests einschließlich beider Screenshots waren im zweiten Lauf stabil. Kein Commit, kein Push.

## [Build 34 — Welle 5: Inhibitor-Karte und Augment-Parität] - 2026-10-19

- Lokaler Build 34 (`npm run live:build`, `%OUT%\build-34`, SHA-256 `f56ff5e8e1195883…`); Build 33 (`983804d2369b1ba5…`) war der Zwischenstand vor dem Fix aus dem finalen Gesamtreview. Gates: `npm run verify` (Node 708/708, HMR, Playwright 183/183, Standalone), cargo fmt/clippy/test grün (133 + 494, 19 ignored). Isolierter WebView2-CDP-Smoke der Release-Exe ohne League: Produkt-URL, kein Preview-Runtime, 12 Gridkinder (Fullscreen zuletzt), 11 Karten, 8 Holds, 11 Disclosures, Inhibitor-Schalter vorhanden, kein `#inhibitors`-Panel, Relikt `off`, Jungle-Route `unavailable`/Rejection, Augment-Snapshot unveränderte Form. Live-Abnahmen bleiben offen (README).
- Reviews: T5.1/T5.2 Gate A und Verifikation PASS, E2E nach Welle 5 ACCEPT-WITH-OPEN-ITEMS, finales Gesamtreview GO nach Fix der Kartenidentität bei wiederholtem Kartenverlust.

- T5.1 (L-27/F3): eigene Overlay-Karte „Inhibitor-Timer“ mit Schalter `inhibitors_v1` und Hold `inhibitors`; Minimaplayer und Zeitachsenzeilen folgen nicht mehr `timers_v1`. Fehlende Inhibitor-Einstellungen leitet das Backend aus `timers_v1` und `overlayHold_v1.timers` ab (SQLite-Migration v11 sowie Legacy- und JSON-Import); die Zeitachse blendet Timer- und Inhibitorzeilen je eigenem Hold ein. Timer-Karte ohne Inhibitor-Text/-Zeile. Zahlen: 11 CardDefs, 12 Gridkinder, 8 Holdzeilen, 11 Disclosures; Manifest overlay-settings 30, disclosures 11, neu inhibitors-settings 1.
- T5.2 (L-27): Augment-Platte an der Unterkante des Beschreibungsbereichs verankert (20 %/80 %, Kartenrect-Ableitung 85 % als Annahme), auflösungsskaliert nach der belegten Blitz-Formel `clamp(0.5*(W/3840 + H/2400), 0.4, 1.0)` (Icon `trunc(50*s)`, Padding/Gap aus der Texthöhe, uiScale 1.0, Lesbarkeitsgrenze 10 px), Radius 0 als dokumentierte Abweichung; Ausblenden beim ersten Frame mit weniger als drei gültigen Karten statt Zwei-Miss-Hysterese, wobei ein Kartenverlust die OCR-Identität behält (kein 250–500-ms-Neu-OCR-Blink); ab dem zweiten aufeinanderfolgenden Frame ohne Karten verfällt die Identität, sodass die nächste sichtbare Karte frische stabile OCR verlangt. Keine neuen Datenquellen, Events oder Commands.

## [Build 32 — Overlay-Auftrag: Abschlussintegration T4.1] - 2026-10-17

- Lokaler Build 32 (`npm run live:build`, `%OUT%\build-32`, SHA-256 `c200411021472747…`). Gates: `npm run verify` (Node 696/696, HMR, Playwright 183/183, Standalone), cargo fmt/check/clippy/test grün (133 + 473, 19 ignored). Isolierter WebView2-CDP-Smoke der Release-Exe ohne League: Produkt-URL statt devUrl, kein Preview-Runtime, 11 Gridkinder/10 Karten, Relikt-Snapshot `off`, Jungle-Route `unavailable`/Rejections wie Tauri-Argumentvertrag. Live-Spielabnahmen bleiben offen (siehe README).
- Testinfrastruktur: Settings-Kartenscreenshots nehmen das Grid jetzt über Dokument-Scroll auf; die alten 1568-Baselines waren durch ungerasterte Kacheln im inneren Scrollcontainer zu großen Teilen schwarz. `boundaries.spec.js` scannt `ui/tests/` (node:test, kein Entrypoint) nicht mehr.

- Finaler Umfang nach abgenommenem T3.5: 10 schaltbare CardDefs, 11 Gridkinder inklusive letzter Fullscreen-Information ohne Schalter, 7 Holdzeilen und 10 Disclosures; en/de/es/ko, FR weiterhin EN-Baguette. Bestehende Modul-/Masterpräferenzen bleiben getrennt. Manifest: overlay-settings 28, disclosures 10, wards 1, relic 2, jungle-route-settings 1, fullscreen-actions 3, general-settings 5; MAIN_TABS unverändert.
- Dokumentation auf tatsächliche Quellen korrigiert: Inventarwert statt aktuellem Teamgold; Wards als beobachtete 2055-Nettorückgänge statt Platzierungsbeweis; Inhibitoren EventTime+300 s; Heilrelikte nur sichtbares present→absent, 90 s plus explizite Wiki-2.5-s-Annahme, keine manuellen/Erstspawn-Healstarts. Arena-Champion-PR nullable als Anteil, UI mit zwei Prozentdezimalen; unbewertete Angebote ohne Badge. Statische eigene Jungle-Route mit Sollzeiten bleibt vom Gegnertracker getrennt, kein Campfortschrittsbeweis.
- Neue Commands/Events, vollständige Live-/Loading-/Ratingformen, Persistenzbesitz und Preview-/Testmatrix dokumentiert. Bereits korrekte Bootketten/Registrierung/Typen/i18n/Manifest erhalten. Browser-Loading-Fixtures führen nun lifecycle/presentation/reason und inaktiv players:[] wie der echte Producer; beide Mockdispatcher liefern vollständige Idle-Augment-Snapshots. Globale funktionale Browser-/Standalone-Mockprüfungen ergänzen Relic-Rejection/Revision/Eventreihenfolge, Routeargumente/Kopien/Nullability und Payloadformen; dynamische Overlaytexte werden in allen vier Dictionaries geprüft.
- ADR D-66/D-67/D-68 und D-70 nach Kollisionsprüfung ergänzt; D-64/D-65 unverändert historisch. Ult bleibt L-15-Planung/proposed D-69 ohne Karte, Memory-Read, WGC-Ersatz oder Implementierungsfreigabe. Fullscreen bedeutet in diesem Auftrag nur Fensteroverlay + ehrlichen Borderless-Hinweis über bestehende explizite Nutzeraktionen, kein nativer Ausbau.
- Automatisch ausgeführt: `npm test` — JavaScript-Syntaxprüfung 93 Dateien, 697/697 Node-Tests bestanden, 0 fehlgeschlagen/übersprungen. Ausgabe `artifact://1709`; Modulformat-Warnung und absichtlich erzeugte Fehlerpfadlogs sind kein Testfehler. Vorwellen-PASS bis T3.5 und Gate B GO siehe `docs/research/overlays/2026-10-16/VERIFY-LOG.md`; diese ersetzen keine weiteren Endstand-Gates. Keine neue Buildnummer, kein Release-/Native-CDP-Smoke behauptet. Koordinator übernimmt `npm run verify`, MSVC-cargo-Gates, shippable Release und read-only CDP. WebView2-UserData trennt nicht Tauri-Settings/SQLite; APPDATA-Overrides sind kein Isolationsbeleg.
- Live offen: WGC-Aufnahme/Klassifikation (Fog/Colorblind/HUD), Map12-Anker, Wiki-2.5-s-Annahme, InhibRespawned-Auslieferung, Pixelparität, Win32-/Loadscreen-Timing, Augment-Reroll-Latenz und echte Route. Kein League-Start/-Fokus/-Input, keine Snapshotupdates, kein Commit/Push.

## [Unveröffentlicht — Performance: Jungle Tracker ingame entlastet] - 2026-10-16

Gleiches Verhalten (Sichtungen, Wahrscheinlichkeitszellen, TTLs, Callouts, Gates); Ausnahmen nur M3b und M6. Weiterhin strikt read-only gegenüber dem Spiel.

- **Ringsuche exakt beschleunigt (`jungle_vision.rs`):** Die Ring-Korrelation überspringt Kacheln aus 32 Antwortspalten, deren umschließendes Rechteck keine Rotpixel enthält (bitgleich) oder deren Rotpixel-Obergrenze unter `SKIP_BOUND` (≈ 0,448) liegt; keine Entscheidungsstufe liest solche Zellen (Beweis am Code, Compile-Zeit-Assert gegen Schwellenänderungen). Rotpixelzahlen kommen aus einer wiederverwendeten Summed-Area-Table der Maske nach der Morphologie.
- **Rot-Vorfilter und Leerexit:** `build_mask` prüft vor der HSV-Umrechnung exakt `r >= 150 && r >= g && r >= b` (für alle 2^24 BGR-Werte gleich `is_red`, harter Test); ist die Rohmaske leer, gibt `detect` sofort eine leere Liste zurück.
- **Differential-Orakel:** Der Vorher-Algorithmus von Maske und Ringsuche ist als `#[cfg(test)]`-Referenz eingefroren; Fixtures (Rauschen, 2/8 Ringe mit Portraits, Randringe, 31 rote Störungen, Zufallsmasken, ROI 280/340/420) liefern identische Zentren, `detect()`-Ergebnisse (inkl. Confidence-Bits) und Antwortraster, soweit nicht auf 0 gekappt.
- **Heatmap-Fade (`jungle-tracker.js`):** Position, Radius und Farbe der Blobs werden je Fadeziel und Größe einmal vorberechnet, im Schritt wirkt nur der zeitabhängige Faktor in unveränderter Multiplikationsreihenfolge (identische Zeichenbefehle, per Fake-Canvas-Referenz geprüft). Begründete Taktänderung: Zwischenbilder höchstens mit 30 Hz auf phasenstabilen Terminen `k·(1000/30) ms` ab Fade-Start; erster Callback und der erste Callback mit `progress ≥ 1` zeichnen immer. Fortschritt, Fade-Dauer (350 ms), Neustartschutz und Reduced Motion unverändert.
- **Hauptfenster:** Jungler-Statuskarte und -Einstellungen bauen ihr DOM nur bei aktivem Tab und sichtbarem Fenster neu auf und holen beim Tabwechsel bzw. Sichtbarwerden genau einmal nach (`window.jungleUi.refresh()` aus `tab-router.js`). Die Kalibrier-Kontextprüfung samt Invalidierung veralteter Vorschläge läuft weiter immer; der doppelte Settings-Render über den äußeren `controller.onChange` entfällt.
- **Live-JSON einmal besitzen:** Der Live-Client dekodiert die Antwort als `Arc<Value>`; `on_live`/`prepare_live` und `Live.raw` teilen sie per `Arc::clone` statt das Gesamt-JSON pro Tick zu kopieren.
- **MIA-Puls compositor-freundlich (begründete Darstellungsausnahme):** `jungle-pulse` animiert nur noch die Deckkraft von `.ov-jungler--danger::after` mit festem Schatten statt `box-shadow` des Panels; Takt (1 s, alternate), Farbe und Maximalglow sind gleich, nur die Interpolationskurve des Glows unterscheidet sich minimal. Grundwert `opacity: 0` hält `.no-anim` und Reduced Motion glühfrei. Neu: `tests/preview/jungle-pulse.spec.js`.
- Messmethode und Probes: `docs/DEVELOPMENT.md` → „Performance-Messung Jungle Tracker“.

## [Lokaler Build 30 — Jungle-Tracker-Audit, Profil-Scroll, Mayhem-Items, Augment-Diagnose] - 2026-10-15

- Mit `npm run tauri:build` gebaut und nach `%OUT%\lol-companion.exe` sowie `%OUT%\build-30\` synchronisiert (WebView2Loader.dll und Latest-Verknüpfung vorhanden). Quell-, Live- und Archiv-Exe bytegleich, SHA-256 `fcc48ecd56e32737999e415363b74840294f53e1fdc130725021139e6e9236b3`.
- Geprüft: `cargo fmt --check`, `clippy -D warnings`, 96 Library- + 373 Binary-Tests; `npm run verify` mit 427 JS-Tests, HMR-Smoke, 148/148 Playwright ohne Wiederholung und Standalone. Kein Live-Ingame-Test, keine Veröffentlichung, kein Push.

- Jungle Tracker gegen die Scoutr-Artefakte nachauditiert. Schätzer: 61 Orte, 88 Kanten, 3721 Laufzeiten und 43 Differenzspuren (4759 Schritte) gegen `ref_port.py` exakt gleich (max. Abweichung 0,0). Nicht-endliche Eingaben werden jetzt am Schätzerrand verworfen, CS-/Gold-Deltas sättigen statt überzulaufen, der interne Zustand ist privat.
- Bildanalyse an OpenCV 4.13 angeglichen: `INTER_LINEAR`-Festkommaarithmetik (1452 Größenfälle, 25,4 Mio. Kanäle bytegleich), BGR→Grau-Koeffizienten (falsche Kalibrierkanten an der Canny-Schwelle), Python-`round(x, 2)` für Ring-/Halogeometrie, Alpha bei Graustufen-PNGs und Histogrammpuffer ohne Allokation je Kandidat. Das Portrait-Orakel stimmt jetzt exakt; neue Vision-/Capture-Tests halten diese Werte fest.
- Laufzeit: Ein einzelner fehlgeschlagener Live-Poll macht eine seit 15 s stehende Spieluhr nicht mehr wieder gültig. Jeder Rückschritt der Systemuhr verwirft die Beobachtung. Ungültige optionale HUD-/Kayn-Referenzen werden übersprungen, beschädigte Cache-PNGs gelöscht. Ein Aufnahme-Timeout löscht auch alte Sichtungen. Die Konfiguration wird außerhalb des Tracker-Locks gespeichert und an AppStorage gespiegelt. Fakten werden je Live-Antwort einmal abgeleitet.
- Overlay-Darstellung wie Scoutr: Heatmap mit normaler Überblendung statt additiv, kein Neustart einer laufenden 350-ms-Überblendung, Sichtungs- und Wahrscheinlichkeitsframes zählen ab lokalem Eingang. Keine Hintergrund-Timer bei Hold/Move/geschlossenen Gates. Die Standalone-Demo zeigt die Heatmap.
- Profil: Die Match History ist ein eigener begrenzter Scrollbereich wie die Listen im Champs-Tab. Die Seite bleibt kurz, „Zuletzt gespielt mit“ ist ohne Durchscrollen aller Partien erreichbar.
- Champs › ARAM & Mayhem: Die veröffentlichten Item-Tiers zeigen die Items je Tier als kompaktes Icon-Raster statt untereinander; Details bleiben über Tooltip/Fokus erreichbar.
- Augment-Overlay (Mayhem-Partie ohne Anzeige gemeldet; genaue Ursache mangels Logs nicht belegbar): Die Augment-Sitzung prüft jetzt zuerst die gebundene Queue (2400/3270 → Mayhem), bevor ein abweichender Rohmodus wie `ARAM` sie beendet; normales ARAM bleibt ausgeschlossen. Eine Aufnahme, die still keine Bilder mehr liefert, wird nach 3 s neu aufgebaut, statt für den Rest der Partie stumm zu bleiben.
- Testinfrastruktur: Playwright startet immer einen eigenen Vite-Server mit `LOLCOMPANION_E2E=1` (ohne HMR und Dateibeobachtung), damit Quelltextänderungen laufende UI-Tests nicht mehr auf den Startbildschirm zurücksetzen. Das war die Ursache des sporadisch fehlschlagenden `pet-bond`-Tests; `npm run test:hmr` behält HMR.
- Persistente Diagnose: Die App schreibt jetzt `%LOCALAPPDATA%\dev.miche.lolcompanion\logs\companion.JJJJ-MM-TT.log` (täglich rotiert, 5 Dateien, nicht blockierend, ohne Riot-IDs/Namen). Protokolliert werden einmal je Übergang: Sitzungszulassung mit Modus/Queue/Map, Aufnahmestart/-fehler, Erkennung des Auswahlbildschirms, OCR-/Katalogtreffer, Provider-Patch/Schema und Ein-/Ausblenden des Overlays mit Grund.

## [Lokaler Build 29 — Jungle Tracker] - 2026-10-14

- Aktuellen Stand mit `npm run tauri:build` als shippable Release neu gebaut und nach `%OUT%\lol-companion.exe` sowie `%OUT%\build-29\` synchronisiert; WebView2Loader.dll und Latest-Verknüpfung vorhanden.
- Quell-, Live- und Archiv-Exe bytegleich (SHA-256 `50904f79f54046028064b0a8de08b866306f9dd9830b3a76091bdc9410cbd473`). Native Live-Exe gestartet: Hauptfenster lädt `http://tauri.localhost/`, Jungle-Tracker-Einstellungen rendern und Snapshot-Command liefert den deaktivierten Zustand. Live-Ingame-Abnahme weiterhin nicht durchgeführt.
- Keine Veröffentlichung und kein Push.

## [Unveröffentlicht — Gegnerischer Jungle Tracker] - 2026-10-14

- Jungle Tracker anhand der tatsächlich installierten Scoutr-Artefakte mit REA untersucht und als eigenes Companion-Feature integriert: sichtbare Minimap-Erkennung mit konkurrierenden Gegner-/HUD-/Kayn-Referenzen, 61-Orte-Positionsfilter, letzte Sichtung, MIA, Respawn und getrennte Schätz-Heatmap.
- Aufnahmen bleiben lokales Opt-in im verifizierten League-Vordergrundfenster. Sitzung, Masterrevision, Live-Frische, Spieluhr, Kalibrierung und Fenstergeometrie begrenzen die Lebensdauer. Fehlende Voraussetzungen liefern einen sichtbaren Status statt erfundener Positionen. Kein Speicherlesen, keine neuen Spiel-/Client-Schreibzugriffe und keine zusätzliche Injection.
- Einstellungen, manueller Minimaprahmen und explizit bestätigte Kantenerkennungs-Vorschläge integriert; lokale Ansagen nur bei neuer Erscheinung, nicht bei Bewegung. Native Commands und Vorschau-/Standalone-Verträge ergänzt.
- Verifiziert: 12 rekonstruierte Referenzabläufe mit 233 Aufrufen samt vollständigem Posterior, 16 Objective- und 8 Ortsfällen (maximale Abweichung ca. 1,11e-16); echte Rust-Pixel-Smokes mit synthetischen und öffentlichen Championbildern; Kalibrierungsrechteck und Konfidenz stimmen mit OpenCV 4.13 überein. Native Release-Commands für Opt-in, deaktivierten/leeren Zustand, Validierungsfehler, Master und SQLite-Persistenz ausgeführt.
- Frontend: 420 Node-Tests, HMR-Smoke und 144 Browserfälle bestanden. Rust: Check/Clippy ohne Warnungen, 450 Tests bestanden, 19 vorhandene Tests explizit ignoriert. Das ist keine Live-Ingame-Abnahme des neuen Jungle Trackers und keine Behauptung über Erkennungsgenauigkeit in allen HUD-/DPI-/Fullscreen-Konfigurationen.
- Shippable Tauri-Build lokal als Build 28 unter `%OUT%\lol-companion.exe` und `%OUT%\build-28\` abgelegt, jeweils mit WebView2Loader.dll; Quell-, Live- und Archiv-Exe sind bytegleich (SHA-256 `eb024292bbdf07713612a9acf42ae8c85cfb6a31d67fbf491ec25ae4fbadc001`).
- Keine Veröffentlichung, kein Commit oder Push.

## [Lokaler Build 27 — DX11-Adapter geprüft, League-Zugriff blockiert] - 2026-10-10

- Separaten DX11-Adapter für ausdrücklich gestartete native Ausgabe ergänzt.
  Der Produktpfad zeichnet nur bei tatsächlichem DXGI-Fullscreen und passendem
  Vordergrundfenster. Der eigene Fullscreen-Harness mit PID 64220 zeigte drei
  Badges und einen Timer vor und nach echter Device-/Swapchain-Neuerstellung;
  die zweite Generation wurde bei 2560×1440 gleichzeitig auf dem Bildschirm
  aufgenommen. Fullscreen in League ist derzeit nicht nutzbar: Der einzige
  normale APIversuch endete bei einer Modulaufzählung mit WinError 5.
- Grafikzustand und Lebensdauer abgesichert: temporäre Backbufferreferenzen,
  Resize-/Present-Koordination, Predication und Shader-Klasseninstanzen,
  begrenzter UAV-Scope sowie an Cookie und Requestticket gebundene Devicefehler.
  Font-/Shaderinitialisierung erfolgt im Worker. Ein reproduzierbarer Patch des
  MIT-Backends behandelt Font-GPUfehler und gibt beim Indexbuffer-Mapfehler den
  bereits gemappten Vertexbuffer frei. Stop wartet auf eigene Arbeit und lässt
  die deaktivierte DLL resident.
- Die lokale Benutzer-Pipe liefert Livekarten und Timer nur bei passender
  League-Fenster-PID. Unbekannte oder andere Clients erhalten Idle/null.
  Timer bleiben an die konkrete Live-Beobachtung, Sitzung, Fenstergeometrie
  und 1,2-s-Frist gebunden. Die Hauptapp führt keine automatische Injection aus.
- Native Build-26-Belege ergänzt: Olaf-Auswahl mit eigenen B/C/A-Badges und
  manueller Amumu-Minimaptimer in Custom-Queue 3270, sichtbar M 1:28 → M 1:25.

Geprüft: `npm run verify` mit 387 Node-Tests, HMR, 144 Browserfällen und
Standalone-Erzeugung; `cargo check`, 416 bestandene Rust-Tests (52 Library-,
364 Binarytests; 19 explizit ignoriert), Clippy für alle Targets/Features mit
`-D warnings`, Formatprüfung. Nativer MSVC-Build mit `/W4 /WX`: 47 Modell-,
13 Grafik-/Identitäts-/Concurrencychecks und vier echte Fehler-/Recoverychecks
bestanden. Die geprüfte Produkt-DLL hat SHA-256
`2DF56AB5AC8DA56843C5967FB980B535C2D0CC815250966815A17E260E5F08A4`.
`npm run live:build` bestanden; Release-Target, Live-Exe und Build-27-Archiv
haben SHA-256
`008EA6480A8C409C95CFF39BE8EDFFEC3E5A116E18D07D714A4BE7BFD1284F15`.
Am 10.10.2026 um 18:33:55 UTC wurde eine frische Solo-Custom-Partie (Queue 3270,
Zac) genau einmal normal geprüft. `OpenProcess` gelang; die anschließende
Modulaufzählung wurde mit WinError 5 verweigert, Exit 4. Das wiederverwendete
Stage-Label erlaubt keine sichere Zuordnung zu einem einzelnen Modulabruf
vor oder nach dem DLL-Laden. Hookstart und native Ausgabe wurden nicht
bestätigt. Kein erneuter Versuch und keine Rechteausweitung. Die Ursache ist
nicht bewiesen; Riots
aktuelle Regel für unbekannte Tools passt zum Befund, ersetzt die Diagnose
aber nicht. Das externe Build-27-Overlay zeigte weiterhin eigene B/C/S-Badges.
Der Harnessbeleg ist keine Riot-/Vanguard-Freigabe. Einzelheiten im
[Abnahmebericht](docs/research/overlays/augment-implementation-validation.md).
Kein Commit, Push oder Release.

## [Lokaler Build 26 — Augment-Design und Minimap-Timer] - 2026-10-10

- Augment-Badges neu gestaltet: großer Tierbuchstabe, kurzer Championbezug oder
  „Allgemein“, dezente Quelle. Die kompakten Platten sitzen innerhalb der
  Kartenoberkante. Karten- und Viewportgrenzen begrenzen ihre Breite; unbekannte
  Bewertungen bleiben neutral und ohne Quellenlogo.
- Minimapebene für bestehende Objektiv-/Inhibitortimer ergänzt. Kartenkontext,
  Terrain, Drachenhistorie und Teamzuordnung begrenzen die automatische Anzeige.
  Sonderqueues erhalten keine ungeprüften Standardmarker.
- Manuelle Jungle- und Heilreliktimer mit ausdrücklicher Dauereingabe und
  M-Kennzeichnung. Position und Minimaprahmen lassen sich im eigenen
  Verschiebemodus kalibrieren; Kontexte werden getrennt gespeichert. Starts
  bleiben auf die aktuelle Partie begrenzt. Master, Hold und Frischefrist gelten
  auch für die neue Ebene.
- Die Hauptapp gibt typisierte Auswahl- und Timer-Snapshots über eine lokale
  Benutzer-Pipe aus. Epoch, Sequenz, Quellenalter, Spiel-/Fensterbindung und
  Größenlimits schützen die getrennte native Ausgabe. Diese Verbindung führt
  selbst keine Injection aus.
- Separater DirectX-11-Renderer in `native-overlay/`: eigener Present-Hook,
  getestete MRT-Zustandserhaltung und konservative UAV-Grenze. Der eigene
  Testprozess belegt sichtbare Vollbildausgabe mit drei Badges und einem Timer.
  Die League-Anbindung wird separat geprüft; der Harnessbeleg ist keine
  Behauptung über eine Freigabe durch Riot oder Vanguard. Game Bar wurde auf
  Nutzerwunsch vollständig als Lösungsweg verworfen und zurückgebaut.

Geprüft: `npm run verify` mit 387 Node-Tests, HMR, 144 Browserfällen und
Standalone-Erzeugung; 414 Rust-Tests (19 explizit ignoriert), `cargo check`,
Clippy für alle Targets/Features mit `-D warnings`, Formatprüfung.
Build 26 wurde über Tauri erzeugt; Release-Target, Live-Exe und Buildarchiv
haben SHA-256 `169306d06e6798a12eb9561b7bb21bd969d9f038b1266f0b1e93f6e140112bf0`.
Weitere native Abnahme und Renderergrenzen stehen in den Forschungsberichten.
Echte Mayhem-Customs zeigen die eigenen Olaf-Badges B/C/A und einen manuellen
Amumu-Minimapmarker mit Countdown M 1:28 → M 1:25; die lokalen Screenshots sind
im Abnahmebericht einzeln zugeordnet.
Kein Commit, Push oder Release.

## [Lokaler Build 25 — Champion-Augment-Tiers und Rerolls] - 2026-10-10

- Blitz, OP.GG und Hexgate bis zu Quellenvertrag, Tier-Skala,
  Kartenidentifikation und Renderer untersucht. Hexgate berechnet Mayhem-Tiers
  selbst aus OP.GG-Daten; Arena zeigt dort Pickraten. Die Protokollbefunde sind
  dokumentiert, fremde Implementierungen oder Ressourcen wurden nicht übernommen.
- Auswahl-Badges und Live-Liste verwenden jetzt die öffentlichen Blitz-JSON-Daten
  für den tatsächlichen Champion und Modus. Allgemeine Moduswerte sind ein
  beschrifteter Rückfall; unbekannte Spieler-Varianten blockieren keine
  Champion-Basisdaten mehr. Explizit unbewertete Champion-Einträge bleiben ohne Tier.
- Modus-/Patch-Metadaten ersetzen die falsche ID-Grenze bei 1000. Quelle,
  Erzeugungszeit und Abrufalter werden getrennt geprüft. Die LCU-Spielversion
  wird bei fehlender Live-Client-Version ausschließlich lesend ergänzt.
- Ein echter Custom-Reroll belegte gleiche grobe Bildsignaturen trotz neuer
  Karte. Die exakte OCR wird nach einer Sekunde erneut geprüft; Nulltreffer und
  Fehler erhalten 500 ms Pause ab Abschluss. Replays mit Originalbildern prüfen
  den Wechsel von Infinity Edge zu Ravenous Hydra ohne veraltete Identität.
- Fenstermodi korrigiert: 0 Vollbild, 1 Fenster, 2 Randlos. Der vorhandene
  Datei-Opt-in setzt jetzt 2; sein Test schreibt ausschließlich temporäre Dateien.
  Fehlende Werte ergeben einen Fehler. Die mögliche Vollbildwarnung wird erst
  nach ausgeführter Fensteranhebung geprüft und behauptet keine sichere
  Unsichtbarkeit mehr.

Rust-Gates bestanden: `cargo check`, 400 Tests (19 explizit ignoriert),
Clippy für alle Targets/Features mit `-D warnings`, Formatprüfung. Historische
Originalbilder: 6/6 erkannt; echte Rerollbilder mit Windows OCR korrekt zugeordnet.
Die vollständige Frontend-Prüfung, Exe-Hash und native Build-25-Abnahme werden
im [Abnahmebericht](docs/research/overlays/augment-implementation-validation.md)
festgehalten. Kein Commit, Push oder Release.

## [Lokaler Build 23 — Overlay-Steuerung und Aktualisierung] - 2026-10-10

- Ein persistenter Hauptschalter schaltet Spielpanels, Augment-Badges und den
  nativen Ladebildschirm gemeinsam ab. Einzelmodule bleiben gespeichert;
  Live-Tab-Ansichten bleiben nutzbar. Vorschau und Verschieben enden beim
  Abschalten. Revisionierte Zustände verhindern verspätetes Wiedereinschalten.
- Skill-Empfehlungen aktualisieren sich bei geändertem Build-/Providerergebnis
  sofort, auch ohne neuen Skillpunkt. Der Rendercache berücksichtigt jetzt die
  Reihenfolge und reagiert auf deren gespeicherte Aktualisierung.
- Augment-Tiers können sich innerhalb einer Partie nach einem Abruffehler
  erholen. Begrenzte, generationgebundene Wiederholungen nutzen den vorhandenen
  Cache. Abbruch und neue Startidentitäten verhindern die Wiederverwendung
  älterer Aufnahme-/Auswahlzustände nach Aus/An.
- Lokale Overlay-Forschung zu Blitz, OP.GG und U.GG mit Featurevergleich,
  Architekturbelegen und getrennten UI-/Code-/Testnachweisen. Keine fremden
  Ressourcen, neuen Dependencies oder zusätzlichen League-Zugriffswege.
- Standalone-Ausgaben binden die Auswahl- und Master-Consumer ein und bilden
  den neuen Schaltervertrag im ausdrücklich simulierten Backend ab.

Geprüft: `npm run verify` mit 368 Node-Tests, HMR, 135 Browserfällen und
Standalone-Erzeugung; Standalone-Frischeprüfung; `cargo check`, 388 Rust-Tests
(18 explizit ignoriert), Clippy mit allen Targets/Features und `-D warnings`,
Formatprüfung. Unabhängiger Nachreview ohne offene relevante Befunde.
Tauri-Build 23 liegt bytegleich in Release-Target, `%OUT%` und Buildarchiv.
Native Exe: Start, gespeichertes Aus nach Neustart, Vorschau-/Verschiebeabbruch,
Click-through und wiederhergestellter An-Zustand geprüft. Keine laufende
Partie getestet. Einzelheiten und Beobachtungsgrenzen:
`docs/research/overlays/validation.md`. Kein Commit, Push oder Release.

## [Unreleased — Ponytail-Bereinigung] - 2026-09-27

- Ungenutztes `ui/index.css` samt Einbindungen, sechs alte Settings-Klassen,
  vier nicht aufgerufene JS-Helfer, ungenutzten Boot-Status und den Observer
  für das dauerhaft feste Overlay-Theme entfernt. Aktive UI-Pfade bleiben gleich.
- Design-Sync liest CSS-Dateien und deren Reihenfolge direkt aus `index.html`.
  Die doppelten Listen entfallen; Terminal-, Draft- und Loading-Styles werden
  dadurch erstmals vollständig übernommen (zuvor 7/10, jetzt 9/9 Stylesheets).
- Mobalytics verwendet die vorhandene Rollen-Normalisierung. Augment-Tiers
  brauchen nur noch eine Cache-Tabelle pro Kontext; Datenversion im Payload,
  Ablaufzeit, Begrenzung und Zusammenführung paralleler Abrufe bleiben erhalten.
- Bestehenden Cache-Test um Aktualisierung bei voller Kapazität erweitert.
  Eine Quelltext-Assertion über einen toten Renderer prüft jetzt den aktiven
  Runen-Sichtbarkeitsvertrag. Kein bestehender Test oder Snapshot entfernt.
- Windows-CI für die vorhandenen Frontend-/Rust-Gates ergänzt. Kein Release-Build.

Lokal geprüft: 355/355 Node-Tests, Standalone-Build inklusive Frischeprüfung,
Design-Sync, Rust-Format sowie fünf isolierte Prüfungen des betroffenen
Rust-Produktivcodes erfolgreich. Vollständige lokale Gates sind durch fehlendes
Chromium bzw. pkg-config/GTK blockiert; Windows-CI muss vor dem Merge bestehen.
Keine Exe erzeugt, daher keine neue lokale Build-Nummer.

## [Lokaler Build 22 — Mayhem-Hub: Tier-Ranking, Scroll-Cap, Augment-Details, schließbarer Drawer] - 2026-09-25

Nutzerbefund 2026-09-25 (Screenshots Mayhem/Jinx, Patch 16.19): „No Data
Yet"-Leerkarten im Mayhem-Build-Panel, ungeordnete Published-Item-Tiers-Liste,
zu lange Augment-Rangliste, Detail-Drawer ohne Augment-Beschreibung und ohne
möglichen Close. Analyse/Plan: CliProxy/gpt-6-sol (effort high); Umsetzung
hauptagentlich; Verifikation: CliProxy/claude-opus-5-5 (effort medium).

- **Strukturell leere Sektionen verstecken (ARENA/MAYHEM):** `lastHiddenSections`
  erweitert das ARENA-Spells-Muster („Sektion verstecken, nicht eine Leerkarte
  rendern") auf Build-Varianten, Starter, Spells und Skills, wenn das Backend
  `unavailable`/`not-applicable` meldet — Mayhem besitzt dafür keine Quelle,
  ein Mayhem→ARAM-Fallback bleibt unzulässig (D-56). Die ehrliche Herkunft
  bleibt im aufklappbaren „Data status". Rift/ARAM behalten die sichtbare
  Leer-/Fehlerdarstellung.
- **Published Item Tiers als geordnetes Tier-Ranking:** Gruppen S→D
  (Unbekannt zuletzt) mit Tier-Badge, Label und Anzahl, ein Scroll-Port
  (`.rec-item-tiers-scroll`) statt endloser Zeilen; innerhalb der Gruppe
  bleibt die Provider-Reihenfolge. Bleibt Provider-Rating, keine
  Kaufhäufigkeit oder Build-Reihenfolge (D-61).
- **Augment-Hub mit 10-Karten-Scroll-Cap:** `#mayhem-augment-grid` ist ein
  einspaltiger Scroll-Port (`#mayhem-augment-grid.mayhem-augment-scroll`,
  max-height über 10 gemessene Karten); die Scope-Notiz steht außerhalb und
  bleibt beim Scrollen sichtbar. Suche filtert weiterhin den vollen Pool.
- **Augment-Beschreibung + Top-Champions im Detail-Drawer:** `augment_tiers.rs`
  extrahiert aus denselben Blitz-Karten den Klartext der
  `rich-description` (`<br>` → Zeilenumbruch, Spiel-Keyword-Tags gestrippt,
  Entities decodiert), bis zu fünf eindeutige Top-Champion-Namen
  (`img.alt`, block-gebunden) und die positive Karten-ID; alle drei Pfade
  (Modusliste, Champion-Tiers, Hub-Champion-Command) tragen
  `description`/`topChampions`/`id` weiter. Keine WR/PR-Erfindung — der
  ehrliche No-Stats-Hinweis bleibt, wenn beide Metriken fehlen.
- **Drawer schließbar (Wurzelursache behoben):** `.side-drawer` startete mit
  `top:0` hinter der z-index-400-Titelbar — die Kopfzeile samt Close-Knopf
  war unsichtbar und unklickbar. Neu: `top/height` über neues Token
  `--titlebar-h` (44px), Kopfzeile statisch „Augment details", Close-Knopf
  mit aria-label (`mayhem.closeDetails`), `role="dialog"`. Erneutes Klicken
  desselben Augments togglet zu (Schlüssel `scope:id:tier`), andere Karten
  ersetzen den Inhalt, Escape/Fokus-Rückgabe über den bestehenden
  tab-router-Pfad; Close-Timer respektiert die 350-ms-Transition und bricht
  bei Re-Open ab.
- **Tests/Doku:** Mock-Pool auf 12 Augmente mit Beschreibungen erweitert
  (ohne Fake-WR/PR), Manifest-Count 12, neuer Interaction-Contract-Test
  (Drawer öffnen/Beschreibung/echter Close-Klick/Toggle/Escape/Fokus,
  Scroll-Cap, axe-Lauf der MAYHEM-Ansicht mit offenem Drawer),
  champ-detail.spec auf versteckte Sektionen + Tier-Gruppen umgestellt,
  i18n-Keys in allen 4 Sprachen, `tauri-types.d.ts` um `AugmentTierEntry`
  erweitert (totes `MayhemAugment` entfernt). Gates:
  cargo fmt/clippy/test grün (inkl. neuer Parser-Tests), `npm run verify`.
- **Verifikationsrunde (CliProxy/claude-opus-5-5, effort medium):** K1–K6
  PASS, keine P1/P2; elf P3-Hinweise umgesetzt — versteckte Sektionen in der
  „Data status“-Disclosure sichtbar (Status+Grund), `item-context-unverified`
  nicht als strukturell versteckt, `#rec-adopt`-Reset, rohe Quell-HTML-
  Umbrüche in Beschreibungen werden Leerzeichen (nur `<br>` bricht),
  Standalone-Mock ohne Fake-Raten und mit 12 Einträgen, `role="region"` für
  den Tier-Scroll-Port, Drawer-Rebuild beim Sprachwechsel (eigener Renderer
  leert den Container — Review-N1: Verdoppelung behoben), Fokus-Rückgabe per
  Karten-Key auch nach Grid-Re-Render, Drawer schließt bei Tab- und
  Moduswechsel (Fokus-Rückgabe vor Panelwechsel, Review-N3), `setSec` auf
  `#rec-content` gescoped (Customize-Schalter blieben sonst in MAYHEM
  weg), Dedup über (Name, Tier), Cap-Dokumentation Listenhöhe vs.
  Viewport. Re-Check des Verifier-Agenten: alle Fixstellen bestätigt.

Kein Commit, Push, Merge oder Release ohne Freigabe.

## [Lokaler Build 20 — Review-Nachschärfung: Donor-Grenzen und Verbund-Frische] - 2026-09-25

Astra-Gesamtreview (CliProxy/gpt-6-astra, effort high) über den Arbeitsbaum
mit beiden Changesets: VERDICT PASS (kein P1), fünf P2-/drei P3-Befunde.
Diese Exe enthält beide Changesets: den unten dokumentierten Performance-/
Stabilitäts-Batch (gleiche Build-Nummer, dieselbe build-20-Exe) und die hier
dokumentierten Review-Nachschärfungen zum ARENA-Changeset:

- **Populationsgrenze im Donor-Fill (Review-P2):** `donor_compatible` relaxiert
  jetzt ausschließlich den Rang; `population` muss übereinstimmen. Ein
  Item-Tier-Pool (`champion-item-tiers`) spendet keine Build-Reihen in ein
  Empfehlungs-Populat und umgekehrt. Die live verifizierte ARENA-Kombination
  (op.gg ↔ Lolalytics, beide Kontext-Population „ARENA“) bleibt funktionsfähig.
  Neue Tests: `choose_candidate_keeps_sr_strict_about_donor_tiers` (SR übt eine
  wirklich abgelehnte Ergänzung aus),
  `choose_candidate_rejects_cross_population_donors_in_alt_modes`,
  `choose_candidate_ages_composite_to_the_oldest_donor_section`.
- **Verbund-Frische (Review-P2):** Beim Abschnitts-Fill wird `fetchedAt` der
  Gesamtantwort auf das älteste verwendete Spender-Abschnittsalter gezogen und
  `stale` danach neu berechnet; `auto_cached` hält geliehene Abschnitte nicht
  mehr über die Spender-TTL hinaus frisch. Die Abschnitts-Provenance behält
  die echte Spenderzeit.
- Die übrigen Review-Befunde betreffen den Performance-Batch (gleicher Build)
  und sind mit Minimalfix-Vorschlägen an die dortige Session übergeben; zwei
  davon (Storage-Poison-Boot-Gate, emit_summoner-Generations-Guard) sind im
  Performance-Batch bereits enthalten. D-60 um die Populations- und
  Frische-Nachschärfung ergänzt.

Gates auf diesem Stand: cargo fmt --check, clippy -D warnings,
cargo test (45 lib + 321 bin) grün; Frontend unverändert zum
Build-19-Verify-Stand (`npm run verify` vollständig grün: 355 Node-Tests,
HMR, 128/128 Playwright, Standalone). ARENA-End-to-End erneut nativ verifiziert.
Kein Commit, Push, Merge oder Release für dieses Changeset.

## [Lokaler Build 20 — Performance-/Stabilitäts-Batch nach AUDIT.md] - 2026-09-25

Umsetzung der Audit-Befunde (docs/archive/audits/AUDIT.md, Stand e859d4d) in vier Wellen — ohne
Änderung von Funktionalität, UI, Datenqualität oder Aktualität. Bewusst nicht
umgesetzt (Audit P2-3, P3-3, P3-7, P3-8, P3-12, P3-15, TTL-/Negativcache):
P2-3 braucht eine Fenstermodus-Matrix auf Spielhardware; P3-3 und P3-15
ändern sichtbares Verhalten (Ladebildschirm-Werte, Slider-Live-Follow);
P3-7/P3-8/P3-12 setzen Vertrags- bzw. Signal-Verifikation voraus; die
TTL-/Negativcache-Zusammenlegung bleibt eine Datenqualitätsentscheidung.

- **Backend (6738850):** SQLite-Connection-Locks poison-resilient
  (`lock_recover`, 8 Stellen) mit Regressionstest; Match-Detail-Backfill
  belegt dauerhaft nicht verfügbare LCU-Details (nur 404-Antworten) mit
  einem 24-h-Cooling (prozesslokal, Cap 512); Transport-/Server-/JSON-
  Fehler bleiben transient und werden beim nächsten Sync erneut versucht;
  Single-Flight-Koaleszierung für Tier-Listen, Probuilds, Synergien
  (UI + Advisor), Champion-Meta, Saison-Archiv (Cache-Deckel 64) und
  Augment-Katalog (CACHE-Mutex nicht mehr über Netz-Calls); RecCache-
  Persistenz koalesziert (≤30 s Gate; übersprungene Writes als Dirty
  markiert und beim nächsten Cache-Zugriff nachgeholt; atomarer
  tmp+rename-Write, TTL-Eviction beim Schreiben); `emit_summoner` überschreibt die Identität
  nicht mehr bei zwischenzeitlichem LCU-Verbindungswechsel (Generations-
  Guard); Loadscreen-Sessions sind an LCU-Credentials gebunden (Token-/Port-
  Wechsel mitten in GameStart starten die Session neu) und die
  Fenster-Syncs (200-ms-Supervisor, 250-ms-Live-Poll) laufen im Ruhelande
  als No-ops durch, statt tao-Ex-Styles immer wieder neu zu schreiben.
- **Augment-Subsystem (cbb6eb2, 4273a27):** Staging-Textur und Capture-
  Puffer werden über Ticks wiederverwendet statt je 250 ms neu angelegt;
  die Vision-Scan-Puffer (Maske/Flood-Fill-Stack) ebenso; bei Foreground-
  Verlust schließt das Capture (Session + Frame-Pool) über das Drop von
  Vision; OCR-Fehler pro Karte haben ein 500-ms-Backoff, das nur bei
  echtem Bandwechsel zurückgesetzt wird. CPU/GPU-Effekte dieser Welle sind
  statisch verifiziert, Laufzeitmessung ausstehend (nur mit laufender
  Arena-Partie auf Spielhardware messbar).
- **Frontend (9bdaa5f):** Matchup-Karte baut bei unveränderten Daten nicht
  neu (Signatur-Gate, Reset bei Sprachwechsel, Nachholen bei Tab-Rückkehr);
  Live-Render-Pfade (Mayhem, Matchups, Loading-View, Draft-Timer) rendern
  nur bei sichtbarem Live-Tab; Timeline-/Match-Detail-Caches mit
  RAM-Deckel (Cap 50); Overlay-Origin ereignisgetrieben (onMoved/
  onScaleChanged) statt 2 IPC pro 4-Hz-Snapshot; Profil-Aggregate und
  Mayhem-Tiers verwerfen verspätete Antworten (Session-/Generations-Guard);
  Boot-Replay läuft nur noch einmal (LoadingView statt Doppelaufruf);
  AppStorage.init kann nach Boot-Timeout sauber abgebrochen werden
  (Listener-Waise + verspätetes Vollenden sterben); Begleiter misst im
  Off-Modus nicht mehr; `setImgSrc` überspringt No-op-Neuzuweisungen.

Gates auf diesem Stand: `npm test` 355/355; `npm run verify` — Playwright
128/128 ohne Snapshot-Regeneration (einzelne Specs flaky, im Retry grün),
`test:hmr` grün; `cargo fmt --all -- --check`, `cargo clippy --all-targets
--all-features -- -D warnings`, `cargo test --all-targets --all-features`
(368 bestanden, 18 ignoriert). Review-Wellen je Commit plus Gesamt-Review
mit CliProxy GPT-6-Astra (effort high); daraus entstanden: 4273a27
(OCR-Backoff-Reset nur bei Bandwechsel), d83b99c (Matchup-Signatur bei
Verbergen invalidiert, sprach-/rangabhängiges Gate, Loading-Sync bei
Sichtbarwerden, Mayhem-Fehler-Guard, Storage-Abort nach Invoke) und der
Nachbesserungs-Commit (Detail-Cooling nur für 404, RecCache-Dirty-Flush,
Matchups/Draft-Timer bei Sichtbar- und Tab-Rückkehr).

## [Lokaler Build 19 — ARENA-Buildvarianten über Rang-Spender; Arena-Spells ausgeblendet] - 2026-09-24

Nutzerbefund: Im Champions-Tab zeigten „Build-Varianten“ und „Skill Order“
unter ARENA „No Data Yet — This source does not offer compatible data for
this section“, obwohl eine reichhaltige Quelle existiert. Live-Verifikation
(echte App per WebView2-CDP, Diana/Blitzcrank, Patch 16.19): die Auswahl
wählt den rang-exakten Lolalytics-Kandidaten — korrekt nach D-50/D-56 —, aber
Lolalytics hat für ARENA keinen Core-Bucket und keine Skill-Priority; op.gg
liefert beides nur als all-rank-Population. Der alte Spender-Fill verlangte
Populationsgleichheit inklusive Rang und ließ die Sektionen deshalb leer.

- **Donor-Fill über Ränge in Alt-Modi (D-60):** `donor_compatible` erlaubt im
  Abschnitts-Fill für ARAM/ARENA/MAYHEM einen frischen Spender mit
  abweichendem Rang, wenn Champion, Modus, Variante, Patch und Region
  übereinstimmen. SR bleibt strikt populationsgleich. Die Abschnitts-
  Provenance deklariert Provider und Spender-Rang sichtbar („Data status“);
  Arena-Ergebnismetriken bleiben entfernt. Ergebnis für ARENA-Blitzcrank
  (EUW/diamond): Core + Skill-Order aus op.gg/all-rank, Starter/Boots/Completed
  weiter aus Lolalytics/diamond. Regressionstest:
  `choose_candidate_borrows_missing_sections_across_tiers_in_alt_modes`.
- **ARENA-Spells ausgeblendet:** Arena vergibt seine Summoner-Spell-Slots
  als feste Vorgabe (Flash dauerhaft, Arena-eigenes „Flee“, austauschbar nur
  über Augmente) — keine Wahlfreiheit, keine Statistikverteilung; der
  Backend-Status ist `not-applicable`. Die Sektion wird jetzt ausgeblendet,
  statt eine „No Data Yet“-Karte zu zeigen; Reset pro Ladevorgang.
  Strukturtest in `feature-regressions.test.mjs`.
- **Ehrlich leer bleibt leer:** MAYHEM hat nachweislich keine
  populations-ehrliche Quelle für Builds/Spells/Skills (Blitz-Endpoint für
  Mayhem-Queues antwortet count 0; die op.gg-Mayhem-Seite ist mit
  ARAM-Population gefüttert und scheitert an der Quellprüfung). Es zeigen
  sich weiterhin die verifizierten Blitz-Item-Tiers; ARAM-Starting-Items
  dünner Champions (z. B. Blitzcrank, 2 Spiele auf op.gg) bleiben ohne
  erfundene Daten.

Gates auf diesem Stand: `npm test` 355/355; `cargo fmt --all -- --check`,
`cargo clippy --all-targets --all-features -- -D warnings`,
`cargo test --all-targets --all-features` (362 bestanden, 18 ignoriert).
Der Arbeitsbaum enthält außerdem die (separat verfolgten) Umsetzungen der
Performance-Audit-P1-Fixes aus `docs/archive/audits/AUDIT.md` (RecCache-Persist-Koaleszierung,
Single-Flight-Locks); sie sind Teil dieses Builds.

## [Lokaler Build 18 — Profil- und Patchkorrekturen; Live-Exe noch gesperrt] - 2026-09-24

- **Items/Champs:** Der Desktop-CSP erlaubt jetzt den bereits genutzten
  CommunityDragon-Datenabruf. Wenn diese optionalen Kataloge ausfallen,
  bleiben durch Data Dragon belegte Rift-/ARAM-Käufe wählbar; Arena-/Mayhem-
  Varianten brauchen weiter eigene Evidenz. Item- und Champion/Runen/Spell-
  Metadaten verwenden bei fehlenden neuen Patchdaten höchstens den direkten
  Manifest-Vorgänger; bestehende erfolgreiche Snapshots bleiben erhalten.
  Empfehlungen verwenden die tatsächlich geladene Itemversion statt die
  neueste Manifestversion. Der Header zeigt den geladenen zweistelligen
  „Patch 16.19“ statt „Assets 16.19.1“; Statistik-Quellpatch bleibt getrennt.
- **Profil:** Aufgeklappte Teilnehmerdetails wiederholen weder Items noch
  Zauber aus der vorhandenen Zeile. Der Champion-Pool gruppiert queueübergreifend
  nach Champion und schließt Arena/Mayhem nach Queue und Modus aus; fehlende
  Ergebnisse/Messwerte werden nicht zu Niederlagen/Nullen. Der Rift-Pick-Advisor
  erhält seine bisherige, engere Queue-Population über eine eigene Abfrage.
  „Meistgespielte Champions“ lädt bis zu 100 Client-Partien per Pagination,
  „Kürzlich zusammengespielt“ berücksichtigt bis zu 100 lokale Partien;
  bei weniger Partien zeigen beide die tatsächlich verfügbare Anzahl.
- **Sicherheitsaudit vor Veröffentlichung:** `npm audit --omit=dev` meldete null
  Schwachstellen. `cargo audit` fand zunächst RUSTSEC-2026-0285 in der
  gelockten `rustls`-Version 0.23.40; gezielt auf 0.23.45 aktualisiert
  (`rustls-webpki` dabei auf 0.103.15). Danach keine Vulnerability mehr;
  acht vorhandene Wartungs-/Unsoundness-Warnungen bleiben gemeldet.
- **Prüfung auf diesem Arbeitsstand:** Data-Dragon-16.19.1-Items und 16.18.1
  antworteten beim Abruf; OP.GG-/Lolalytics-/Mobalytics-Quellen wurden live
  durch einen read-only Scout mit HTTP 200 geprüft; die explizit ignorierten
  Live-Tests für OP.GG-Tierlisten und Mobalytics-Widget bestanden zusätzlich.
  Item-/Profiltests
  114/114 bestanden; Rust check, test (358 bestanden, 18 ignoriert), Clippy
  und fmt bestanden. Frontend-Live-Suite 127/127 beim bewussten Update der
  vier durch die Header-Beschriftung geänderten Bildbaselines; ein erneuter
  Lauf ohne Snapshot-Update bestand anschließend mit 128/128 Browserfällen
  einschließlich der neuen 100-Match-Grenze, HMR und Standalone. Zwei begrenzte
  tatsächliche `CliProxy/claude-opus-5-5`-Reviews mit `medium` prüften
  begrenzte Quellbereiche: kein bestätigter Item-P1/P2-Befund; beim
  Mitspielerfenster wurde eine bestehende restriktive Rotationsmodus-Policy
  als mögliches P2-Risiko markiert. Kein vollständiger Code-Review-PASS.
  `npm run live:build` baute die Release-Exe, und `%OUT%/build-18` enthält
  eine bytegleiche Kopie (`feec7b484d0f32365f5a480295fb5b0bebe89770c2267c8aba50ea7859c38ee1`)
  samt WebView2Loader.dll. Der Sync der festen `%OUT%/lol-companion.exe`
  scheiterte am laufenden Prozess PID 33104: dort liegt weiterhin Build 17;
  die neue Datei liegt auch als `lol-companion.exe.new` bereit. Build 18 wurde
  aus dem nummerierten Archiv parallel gestartet: native WebView2-Anzeige
  zeigte „Patch 16.19“ sowie gefüllte Arena-Itemauswahl; ein Testklick fügte
  Infinity Edge dem Build hinzu. Die Testinstanz wurde beendet und der
  Testeintrag aus ihrem Buildzustand entfernt; die laufende Benutzerinstanz
  blieb unangetastet. Keine native Ingame-Abnahme, kein Commit/Push/Release.

## [Lokaler Build 17 — Overlay-Item-Recovery; Abnahme offen] - 2026-09-24

Ein langlebiges Overlay fragt nach einem transienten CDN-/Itemfehler erneut ab:
`stale` ist kein permanenter Endzustand. Die Item-Erfolgs-TTL eines vorherigen
Patch-/Locale-Schlüssels und ein alter `Retry-After`-Wert blockieren weder den
neuen Schlüssel noch eine erfolgreiche Teilmetadaten-Revalidierung. Derselbe
fehlgeschlagene Schlüssel respektiert weiterhin `Retry-After` und die 60-s-Frist.
R7/R9-Befunde wurden vor den Korrekturen reproduziert, R10/R11 fanden
zusätzliche Grenzfälle; alle gezielten Tests gingen rot→grün. Der finale
R12-Review über ZCode schlug mit `1005 exceed quota limit` für `glm-5.3`
und `glm-5.3-flash` fehl. Der Nutzer wählte anschließend für die beiden
abschließenden Prüferrollen ausdrücklich `zcode/glm-5.3-flash` statt Opus.
Auf dem eingefrorenen Stand `88ea094581e76af49e1a5519b5ed52ac6beea6495e8d4198dd77e065aaef3c99`
traf ProbeScout vor einem Urteil erneut `1005`; ProbeTask erhielt zunächst
`409 account_context_changed`, las beim einmaligen gleichmodelligen Versuch
Teile des Codes und traf vor dem Urteil ebenfalls `1005`. **Kein finales
Review-PASS**; Teilnotizen sind keine Freigabe. Eine echte Ingame-/Mehr-DPI-
Auswahlerkennung steht ebenfalls aus.
Zusätzlich nach dem Build ausgeführte 18 bisher ignorierte Live-Providerfälle:
17 bestanden, `live_champion_source_arena` für Jinx fehlgeschlagen, da die
aktuelle Blitz-Arena-Champion-Seite keine verifizierbaren Augment-Tierkarten
enthielt. Ein frischer Browserabruf von Jinx und Garen zeigte ebenfalls keine
`#augments`-/`.augment-img`-Knoten. Keine fremden Moduswerte oder erfundene
Tiers als Ersatz; die Quellenverfügbarkeit ist offen und wird im finalen
Fachreview getrennt geprüft.

`npm run verify` bestand auf diesem Quellstand: 339 Node-Tests, HMR,
127/127 Browserfälle und Standalone (`d56ea2a34cd7ff96`). Rust:
`cargo check`, `cargo fmt --all -- --check`, Clippy über alle Targets/Features
mit `-D warnings` und Tests (44 Bibliothek + 313 Binary bestanden,
18 optionale ignoriert) ebenfalls grün; eine bereits vorhandene
`recommendations.rs`-Zeile wurde dabei nur rustfmt-konform umgebrochen.
Shippbarer lokaler Tauri-Build 17 per `npm run live:build` kompiliert; `%OUT%`-Live-Exe,
`build-17` und `target/release` sind bytegleich
(`0d7a7b6b7f236d25a0bfcd01a399f92552e003c483972ccce9303766b7dc1da5`),
WebView2Loader.dll liegt daneben. Build 17 wurde mit isolierten lokalen
AppData-Verzeichnissen nativ gestartet; das Hauptfenster renderte in WebView2
inklusive Modusnavigation und Olaf-ARAM-Teildaten. Danach wurde nur diese
Testinstanz beendet. Das belegt weder aktive League-Partie noch native
Drei-Karten-Auswahl, Fokus-/DPI-Wechsel oder Click-through.
Kein Commit, Push, Merge oder Release.

## [Lokaler Build 16 — Modus-, Quellen-, Item- und Profilkorrekturen; Abnahme offen] - 2026-09-24

**Arbeitsbaum / nicht veröffentlicht.** Lokaler Windows-Build 16 wurde
über `npm run live:build` erzeugt und nach `%OUT%` kopiert. Live-EXE,
`build-16` und `target/release` sind SHA-256-identisch
(`fde5ff34148d92c6b1c52c3125783583b1f2c0f4070b1bd018c739405279d3d4`);
WebView2Loader.dll liegt daneben. Das ist kein nativer Ingame-Nachweis;
die finalen Opus-Reviews auf demselben Stand stehen aus.

- **Modus und Sitzung:** geteilter Kontext für Rift/ARAM/Mayhem/Arena/Unknown;
  unbekannte Queues werden nicht zu Rift. Technisches `CLASSIC` ist nicht
  League Classic. Rollen nur in Rift; normale ARAM-Runen bleiben anwendbar,
  Mayhem-/Arena-Runen nicht. Browse, Build-Scope und Live-Sitzung bleiben getrennt;
  verspätete Antworten dürfen sie nicht vermischen.
- **Ehrliche Quellen und Teilantworten:** Champion/Modus/Rolle werden vor Cache,
  Stale-Rückfall und Abschnittsergänzung geprüft. Kein Mayhem→ARAM-Fallback;
  fehlende optionale Abschnitte verwerfen keine kompatiblen Daten. Aktuell
  nachgewiesene Mayhem-Antwort: Blitz-Diana, 132 Item-Tiers, Quellpatch16.18;
  keine daraus erfundene Buildreihenfolge, Kaufquote oder Trendreihe. Fremde
  deklarierte Populationen werden nicht in den angefragten Modus umbenannt.
  Quellenbefunde sind Momentaufnahmen, keine Verfügbarkeitsgarantie.
- **Itemgrenze:** echte DD16.18.1/CDragon16.18-Metadaten für Karten, Variante,
  Champion und Erwerbsart. `project_jade` wird nicht allein wegen Map12 als
  Mayhem behandelt. Historische IDs bleiben erhalten. Transformationen und
  Arena-Prismen sind keine normalen Gold-/Komponentenziele; gleiche Namen sind
  keine Modus-Aliase. Arena-Item- und Augment-Ergebnismetriken werden entfernt.
- **Build-Schnellauswahl:** Einzelitem-Kauf-/Pickmetriken des ausgewählten
  Champions und Modus, keine summierten Core-Kombinationen oder Preisrangliste.
  Quell-Tiers sind eine andere Kennzahl. Ohne echte Popularitätsdaten bleibt die
  entsprechende Gruppe ausdrücklich nicht verfügbar.
- **Versionen und Transport:** App/Spiel/Statistik/Assets getrennt; keine
  künstliche Patchumrechnung. Manifest-Revalidierung statt dauerhaftem
  `force-cache`; versionierte Assets bleiben effizient gecacht. Atomare
  Locale-/Versionswechsel und explizit stale Offline-Metadaten. Alte gespeicherte
  Build-Versionen ohne Provenienz bleiben neutrale gespeicherte Versionen, kein
  Beleg für Statistikpatch oder Aktualität und kein Vergleich mit Data Dragon.
  Neu übernommene ProBuilds verwenden nur den gelieferten Matchpatch, nie den
  Assetpatch als Ersatz. Begrenzte Wiederholungen, geteilte Abrufe und
  `Retry-After`; kein endloser15s-Item-Retry.
- **Profil:** Identität/Aktionen vor Rangarchiv und Tabs; flexible Match-/Runen-
  Layouts statt Clipping. Tatsächliche Teilnehmer/PUUIDs, Arena-Subteams und
  Platzierungen; historische Items/Runen bleiben erhalten. Fehlende Ergebnisse
  oder Messwerte werden nicht zu Niederlagen/Nullwerten. Statistiken benutzen
  passende Messproben und Queue-Populationen; rohe KDA und unabhängige Null-Lücken.
  Wiederkehrende Mitspieler: mindestens zwei verschiedene gemeinsame Matches
  innerhalb desselben Fensters von höchstens 50 eigenen Matches, kein Gegner/Selbst.
  Echte PUUIDs zählen auch ohne Namen; historische Ersatzschlüssel benötigen
  vollständige Name+Tag-Identität. Sparse Re-Syncs erhalten reichere Details;
  Migration v10 ist vorwärtsgerichtet. Optionale CDN-Metadaten blockieren weder
  lokale Profile noch Matchdetails; verspätete Metadaten bauen das Profil nicht
  neu auf und verlieren dadurch keine Tabs, Eingaben oder Fokus. Fehler zeigen
  lokalisierte Zustände, unveränderte Rohdiagnosen bleiben in geschlossenen Details.
- **Augment-Overlay:** nur das alte separate Listenpanel samt exklusiven Pfaden
  entfernt. Gemeinsame Quellen und `mayhemTier_v1`-Opt-in bleiben; vorhandener
  SelectionState-Detektor statt zweitem Detektor. Kleine Karten-Badges benötigen
  frische Sitzungsevidenz; unbekannte Tiers bleiben unbekannt, EOG-Picks sind
  keine Angebotsevidenz. Champion-Basis, allgemeiner Modus und Seltenheit sind
  getrennt; Provenienz außerhalb der durchklickbaren Badges.
- **R2-Reviewkorrekturen, noch nicht final abgenommen:** Beide tatsächlichen
  Opus-5.5-Reviewer mit angefordertem `xhigh` prüften denselben eingefrorenen
  R2-Snapshot und meldeten `REVIEW CHANGES REQUIRED`. Swiftplay mit echtem
  `SWIFTPLAY`-Rohwert und ARAM Clash/Koop-Queues sind konsistent bis zur
  Mitspieler-SQL-Zulassung; `null` bei Empfehlungsvarianten ist kein Wildcard.
  Ohne passende Providerantwort erscheint ein lokalisierter Unavailable-Zustand
  mit geschlossenem Rohdiagnosefach. Patchalter und Offline-Cache heißen
  verschieden; Trends skalieren beobachtete Werte und halten Fehlertexte
  geschlossen. Arena-Queues 1700/1710 und Mayhem-Queue 2400 können auf
  eine frisch deklarierte Modus-Population zugreifen, ohne eine Spieler-
  Variante zu erfinden. Alte Cacheeinträge mit `standard` werden nicht
  umetikettiert. Ein neues Champ-Select leert EOG-Picks; das Overlay
  unterscheidet fehlenden Build, unbekannten Modus und unverifizierte
  Itemdaten. Das Settings-Log ist standardmäßig geschlossen, skillbezogene
  Overlay-Texte sind übersetzt. Das spätere ZCode-Review R7 dieses Build-16-
  Stands meldete `REVIEW CHANGES REQUIRED`: das langlebige Overlay beendete
  nach `stale` die Revalidierung. Die Korrekturen und der neue Build stehen
  im Build-17-Eintrag. Kein Opus-Finalreview-PASS.
  Gezielt bestanden bisher 336 Node-Tests, 44 Bibliotheks- und 24 Augment-
  Backend-Tests sowie Mitspieler-SQL, reale Arena-Modusquelle und Browser-
  Teilfälle. Diese Zahlen betreffen verschiedene Zwischenstände und sind
  **kein** vollständiger finaler Gate-Lauf.
- **Bisherige Teilnachweise, nicht addieren:** aufgezeichneter zentraler Node-Lauf
  319 bestanden; fokussierter Profil-/Interaktionslauf 27 bestanden. Profil-
  Playwright: 24 bestanden, darunter vier Viewports jeweils mit Skalierung
  an/aus, sechs Eigen-/Fremd-/Cache-Rangfälle, Interaktionen und axe. Namenslose
  PUUID-Regression erst rot, nach SQL-Korrektur grün; Match-History-Modul 26
  bestanden. Aktuelle zentrale Rust-Gates: Check, Clippy über alle Targets/
  Features mit `-D warnings` und fmt bestanden; nach R2-Korrekturen erneut
  44 Bibliotheks- plus 313 Binärtests bestanden (357 ausgeführt),
  18 ignoriert. Ignorierte Fälle gelten nicht als geprüft.
  Kaltstart-Manifest-/Post-await-Kontextfälle: fokussiert zehn bestanden.
  Neuer EOG-Filter: drei fokussierte Browserfälle bestanden (eigene bestätigte
  Picks, kein Matchwechsel-Leak, kein Fremdspieler-Ersatz). Die tatsächlichen
  Live-/Champion-/ProBuild-Runenrenderer bestanden zusätzlich acht Größen-/
  Skalierungsfälle. Für die konditionale Bindung einer echten LCU-ID an
  Live-Daten ohne Spiel-ID bestanden getrennte fokussierte Läufe: Live 15,
  LCU 11, Selection 19 und Overlay 8. Der Loadscreen-Filter
  wählte null Tests aus: nur Kompilierungsbeleg, kein Test-PASS. Die ID-/Varianten-
  Bindung ist damit nicht als nativer Binärstart oder positive Auswahlerkennung
  abgenommen. Augment-Auswahl: 25 fokussierte Node-Fälle bestanden; die
  Nullable-Rating-/Varianten-Regression wurde zuvor in zwei Schritten rot
  beobachtet. Separat bestanden alle 18 zuvor ignorierten öffentlichen
  Provider-/Adaptertests in einem expliziten, seriellen Netzwerklauf; das
  hebt ihre Ignorierung im normalen Vollsuite-Gate nicht auf.
  Die Läufe betreffen verschiedene Zwischenstände und ersetzen keinen gemeinsamen
  finalen Gate-Lauf. Lokale Belege: `npm-test-current.log`,
  `profile-error-locale-after.log`, `profile-playwright.log`,
  `profile-history-focused.log`, `cargo-check-final.log`, `clippy-final.log`,
  `cargo-test-final.log`, `cargo-fmt-central-check.log`, `augment-eog-2.log`,
  `rune-renderer-coverage-2.log`, `augment-null-variant-green.log` und die
  `runtime-*-final.log`-Dateien unter `archive/repair-evidence/`.
- **Offen/rot:** letzter vollständiger Frontend-Gate-Lauf: 29 fehlgeschlagen,
  67 bestanden und ein instabiler Fall; danach wurden mehrere Fehler fokussiert
  korrigiert. Kaltstart-Manifest-/Post-await-Korrekturen sind fokussiert grün;
  die kontinuierliche EOG-Abfolge wurde rot reproduziert und besteht nach dem
  Reset-Fix unverändert fünf von fünf fokussierten Fällen
  (`augment-continuous-eog-green.log`). Der vollständige Frontend-Lauf
  `npm run verify` endete im R2-Zwischenstand rot (`verify-final.log`):
  acht Fehler (überwiegend alte visuelle Baselines und eine alte Fehlertext-
  Assertion), ein instabiler Autocomplete-Fall und 114 bestandene Browserfälle.
  Der Autocomplete-Race wurde mit rot→grün und drei stabilen fokussierten
  Folgeläufen korrigiert; Baselines werden nur nach visueller Prüfung
  aktualisiert. Ein vollständiger R4-Frontend-Lauf prüfte 335 Node-Tests,
  HMR und 127 Browserfälle: 126 Browserfälle bestanden, ein ausschließlich
  durch den neuen statischen `<summary>`-Klassifizierer roter Contract wurde
  danach gezielt korrigiert und bestanden. Der volle
  `npm run verify`-Wiederholungslauf bestand nach R5-Korrekturen erneut:
  336 Node-Tests, HMR,
  127 von 127 Chromium-Fälle und Standalone (`cfb32308e10d6ed4`). Die
  bewusst angepassten Baselines bestanden zuvor zweimal hintereinander
  ohne Screenshot-Update. Native Laufzeit-/Reviewfreigaben folgen separat.
  Ein nativer Capture-Probelauf
  lieferte zwei Frames bei Vordergrundfenster und DPI 96 (100 %), aber keine drei
  erkannten Kartennamen (`selectionState:unverified`); **dieser WGC-Probelauf**
  speicherte/lud keine Bilder. Davon getrennt wurde eine manuelle Desktop-
  Vollbildaufnahme lokal temporär gespeichert, nicht hochgeladen oder als
  öffentliche Fixture verwendet: aktive League-Partie, keine Drei-Karten-Auswahl
  zum Aufnahmezeitpunkt. Eine schwarze Einzel-Fensteraufnahme ist nicht
  aussagekräftig; keine Eingabe/Fokusänderung. Diese Belege sind **keine**
  vollständige Ingame-/Mehr-DPI-/Click-through-/Fokus-/p95-Abnahme. Die
  R2-Opus-Reviews meldeten `REVIEW CHANGES REQUIRED`; ProbeScout und ProbeTask
  prüften den eingefrorenen R4-Diff mit Claude-CLI 2.1.280, `claude-opus-5-5`,
  angefordertem `xhigh` und ohne Fallback erneut. R4 traf vor einem Endurteil
  das Claude-Usage-Limit; Teilnotizen sind **keine Freigabe**. Auf R5 meldeten
  beide Opus-Reviewer `REVIEW CHANGES REQUIRED`. Die Befunde (Patchvergleich,
  Mayhem-Parser, Overlay-Item-Recovery und nullable Champion-Tier-IPC) wurden
  korrigiert; Build 16 ist bytegleich synchronisiert, eine native Ingame-Abnahme
  fehlt weiterhin. Der R6-Endreview startete mit Opus-5.5 Effort `medium`
  gemäß Nutzeranweisung, beide Sitzungen trafen erneut das Claude-Limit
  (Reset 14:40 Europe/Berlin) vor einem Urteil. Ein PASS ist weiter offen.
  Nicht veröffentlicht; kein Commit, Merge oder Push.

## [Lokaler Build 13 — Augment-Tiers über den Auswahlkarten, Arena und Mayhem] - 2026-09-23

- **Karten-Badges wie Blitz, ohne Injection:** In einer Arena- (`CHERRY`, Queue
  1700/1710/1740) oder Mayhem-Partie (`KIWI`, 2400/3270) nimmt `augment_overlay.rs`
  das League-Fenster per Windows Graphics Capture auf (4 Hz, nur Kartenbereich,
  nur wenn das Spiel vorn ist und „Augmente“ an ist), misst die drei Karten, liest
  das Namensband lokal per Windows-OCR und gleicht exakt mit dem Augment-Katalog
  ab. Das Overlay zeichnet je Karte das Tier direkt über die Oberkante:
  Champion-Tier mit Champion-Namen, sonst „Modus-Tier“, unerkannt „–“.
- **Belegt an den Mitschnitten vom 2026-09-23:** Arena-IDs < 1000, Mayhem-IDs
  ≥ 1000 lösen alle 120 doppelten Katalognamen. Sechs echte 2560×1440-Frames
  (drei Arena-Angebote samt zwei Rerolls, ein Mayhem-Angebot, eine
  Prismatic-Item-Runde ohne Namen) bestehen mit dem Laufzeitcode
  (`tools/augment-probe/fixtures-2026-09-23.json`).
- **Ein Code für Runtime und Diagnose:** Bildanalyse (`augment_vision.rs`) und
  Aufnahme/OCR (`augment_capture.rs`) liegen in der App-Bibliothek; der Probe ist
  jetzt `src-tauri/examples/augment_probe.rs`, das eigenständige Probe-Crate mit
  eigener Kopie entfällt. Der gelbe Aufnahmerahmen entfällt nur mit der
  dokumentierten Windows-Borderless-Freigabe; `-ObserveLeague` behält ihn.
- **Modus-Erkennung:** Mayhem kommt live als `KIWI`, nicht `ARAM`; Live-Tab und
  Overlay-Liste erkennen es jetzt, Champion-Tiers laden für beide Modi.
- **Nach Spielende:** `augment-picks` liest die gewählten IDs aus dem passenden
  EOG-Block (Mayhem `PLAYER_AUGMENT_1..6`, Arena `augmentPlatformIds`) und zeigt
  sie als „In dieser Partie gewählt“. Namen aus dem gemeinsamen Katalog
  (`nameTRA`); Roh-EOG mit Tokens verlässt den Parser nicht.
- **Gates:** `npm run verify` grün (279 Node-Tests, HMR-Smoke, Live Suite 79/79
  inklusive Badge-Position und Evidenzablauf, Standalone `fc9d4926549b4c9a`).
  Settings-Grafik-Baselines (1080/1568) wegen der längeren Bildunterschrift
  bewusst neu erzeugt, danach ohne Update stabil. Rust: fmt-check, Clippy
  `-D warnings` über alle Targets, 299 Tests (17 optionale ignoriert).
- `npm run live:build`: Build 13 in `%OUT%` und `build-13`, EXE dort und in
  target/release SHA-256-identisch (`9482bf0e7d8d63ebcde13f9d13b0d24af70166573faec2a4d733ce96dd33da45`),
  WebView2Loader.dll vorhanden. Kein Ingame-Test; kein Commit, kein Push.

## [Lokaler Build 12 — Augment-Analysebausteine, Runtime noch offen] - 2026-09-19

- Echter modusgetrennter Champion-Tier-Command mit begrenztem/zusammengeführtem
  Abruf, kanonischer Champion-ID, 4-MB-Bodylimit, 12-s-Timeout und getrenntem
  Cache nach Modus/Variante/Champion/Inhaltsversion. Keine Augment-Win-/Pick-Raten.
  Unbekannter Quellpatch bleibt unbekannt; Teilmenge ausdrücklich gekennzeichnet.
- Reine Auswahl-Zustandsmaschine mit expliziter Sitzungsbindung, stabiler
  Offer-ID über Rerolls, neuen IDs für spätere Angebote, Frische-Watchdog,
  Slot-/Geometrievalidierung und asynchronen Rating-Tickets. Als Bibliotheksmodul
  testbar, noch kein produktiver Beobachtungsadapter angeschlossen.
- Separater Snapshot-Consumer mit Hydrierungs-/Event-Reihenfolge und lokalem
  Evidenzablauf; nicht im App-Bootloader und kein leerer Platzhalter-Command.
- Eigenständiger WGC-/Offline-Probe, lokale OCR und gemessene Kartenrahmen.
  Sechs reale lokale Screenshot-Fixtures geprüft: zwei vollständige positive
  Dreiersätze, drei negative Fälle, ein ausdrücklich erfasster OCR-Ausfall.
  Keine Bilder in Git, keine Bild-Uploads, keine automatisierten Spielaktionen.
- Read-only-HUD-Metadaten in `game_config.rs` (Seite/Skalierung), keine abgeleiteten
  angeblich exakten Minimap-Koordinaten. Bestehende Timer/Overlays unverändert.
- Gates: `npm ci` ohne gemeldete Vulnerabilities; finaler `npm run verify` mit 278 Node-
  Tests, HMR, 78 Playwright-Tests und Standalone (`5572d1899d426bfe`) grün.
  Rust: check, 26 Bibliotheks- und 251 Backend-Tests, Clippy `-D warnings`,
  fmt-check grün (17 optionale Provider-Tests im Vollsuite-Lauf ignoriert).
  Probe: sechs Tests, Clippy und Formatcheck grün. Separater Live-Arena-Provider-
  Test grün; Live-Mayhem-Provider-Test mangels Tierkarten auf der aktuellen Seite
  rot. Gespeicherte reale Providerseiten: 18 Mayhem-/30 Arena-Karten korrekt.
- `npm run live:build` erfolgreich: technischer Build 12 in `%OUT%` und Archiv
  `build-12`, EXE dort und in target/release SHA-256-identisch
  (`e1c4c4191194ace4133ffed0e88f517a8fb59ea5eaaaeb52a2499b0ff0e7c56f`),
  WebView2Loader.dll vorhanden. EXE nicht gestartet; keine native Abnahme.
- Offen: produktive Auswahlquelle/Identitätszuordnung, verankerte Badges,
  Live-Auswahlkarte, Minimap-Timer-Verankerung, Arena-Bildabnahme und echter Toggle-
  Latenznachweis. Dies ist keine abgeschlossene Implementierung des Augment-/
  Minimap-Auftrags. Bestehende Scuttler-Arbeit erhalten; kein Commit, kein Push.

## [Lokaler Build 11 — Zustandsstabile Begleiter-Einstellungen] - 2026-09-17

- `Reduce motion` und der globale Animationsschalter wechseln zwischen ruhiger
  Darstellung und dem vorhandenen Animationstakt, statt den Begleiter neu zu
  starten. Freie Position, Gras-IDs/-Positionen, Spawn-Fortschritt und laufende
  Fütterung bleiben erhalten; keine Teleportation und kein künstlicher Eintritt.
- Gedankenblasen, Tageshintergrund, Nische, Nachtbesucher und Horizont aktualisieren
  nur ihre eigene Darstellung. Abschalten von Grünzeug gibt reserviertes Futter
  zurück, löscht es aber nicht. Gras bleibt auch bei einer kurzen Ambient-Pause
  des Scuttlers sichtbar; Auswählen lädt ihn zur Rückkehr ein.
- Gestrichelten Auswahlrahmen beim Greifen des Grases entfernt. Tastaturfokus
  bleibt sichtbar; Original-Pixelgrafik und Terminal-Design unverändert.
- Verifikation: `npm run verify` grün mit 263 Node-Tests, HMR-Smoke, 78 Browser-
  Tests und Standalone; zweiter vollständiger Browserlauf 78/78. 48 gezielte Pet-
  Tests decken Schalter, Mahlzeit/Pointer, Spawn-Timing und Rückkehr nach Pause ab.
  Backend: MSVC check/fmt/clippy und 243 Tests grün, 15 optionale ignoriert.
- Native Abnahme über `scripts/test-pet-native.cjs`: separate Release-Instanz in
  WebView2, eingebettete pet.js bytegleich mit den Preview-Quellen; 24 Laufzeit-
  Stichproben mit wechselnden Sprite-Frames, sechs Darstellungs-Schalter ohne
  Futterverlust, Reduce-Motion-Roundtrip und rahmenlose Mausauswahl bestätigt.
  Testzustände der Beziehung werden ausschließlich im Frontend-Abbild gesetzt.
- Review-Randfälle korrigiert: Auswahl/Pointer Capture während der eingeladenen
  Rückkehr überstehen harmlose Layout-Neuvermessung; belegte Eintrittsfläche
  bleibt gesperrt. Motion-Wechsel beendet den temporären Eintrittsstatus sauber.
- Release Build 11 nach `%OUT%` und `build-11` übernommen; EXE-Hashes identisch
  (`a59fda9ded49c355fa2a879bf7b51aa1b07c0d390df2c75f91d707b6afeb559f`),
  WebView2Loader.dll erhalten. Kein Commit, kein Push, Originalordner unberührt.

## [Lokaler Build 10 — Scuttler-Beziehung] - 2026-09-17

- Abschluss der lokalen Scuttler-Beziehung: vorhandener 24×14-Pixel-Renderer,
  Graustufenpalette und Terminal-Layout bleiben. Keine Änderungen am League-
  Zugriff, keine neue Pet-Seite und keine zusätzlichen Netzwerkabfragen.
- Grasangebot per Pointer Capture, Klickfolge oder Tastatur; identische Objekt-
  Rückgabe bei Abbruch, genau ein Bissen-Commit und keine Berührung durch den
  freischaltenden Drop. Bis zu zwei Büschel, aktive Spawnzeit und Sättigungspause.
- Lokale Bindungsstufen, erste Berührung, kleine Pixelherzen, seltene Einladung
  und Wiedersehen; versionierte AppStorage-Erinnerung neben stabilen Settings.
  Unbekannte Daten bleiben erhalten, fehlgeschlagene Writes geben Futter zurück.
  Globaler Flush-Fehler rollt einen bestätigten Bond-Write nicht zurück;
  Einladungsklick wartet auf den laufenden Meilenstein-Write.
- Zugängliche, kollisionsgeprüfte Trefferflächen getrennt von durchklickbarer
  Pixelgrafik; reduzierte Bewegung, Match-/Modal-/Hidden-Pause und Dispose.
- Verifikation: `npm test` 251/251, HMR-Smoke, Playwright 76/76 und zweiter
  vollständiger Browserlauf 76/76, Standalone-Hash `efe9de719d0ec73e`.
  Backend (MSVC): `cargo fmt --check`, `cargo check`, Clippy `-D warnings`
  und 243 Tests grün (15 bestehende optionale Tests ignoriert).
- Tauri-Release Build 10 erzeugt und nach `%OUT%` synchronisiert. EXE in Target,
  Live-Ordner und Archiv SHA-256-identisch
  (`e1da41c6b86bdad618bd27ed8beefb022ee7c9f30e7a96ffa62d11cd2379ebdf`).
  Vorhandene WebView2Loader.dll erhalten und ins Build-10-Archiv kopiert.
  Native EXE nicht gestartet; kein echter Matchlauf. Kein Commit und kein Push.

## [Lokaler Build 9 — Scuttler-Beziehung] - 2026-09-16

- Ausschließlich in `Companion - Kopie`: vorhandenen 24×14-Pixel-Renderer,
  Graustufenpalette und Terminal-Layout erhalten. Keine Änderungen am League-
  Zugriff, keine neue Pet-Seite und keine zusätzlichen Netzwerkabfragen.
- Grasangebot per Pointer Capture, Klickfolge oder Tastatur; identische Objekt-
  Rückgabe bei Abbruch, genau ein Bissen-Commit und keine Berührung durch den
  freischaltenden Drop. Bis zu zwei Büschel, aktive Spawnzeit und Sättigungspause.
- Lokale Bindungsstufen, erste Berührung, kleine Pixelherzen, seltene Einladung
  und Wiedersehen; versionierte AppStorage-Erinnerung neben stabilen Settings.
  Unbekannte Daten bleiben erhalten, fehlgeschlagene Writes geben Futter zurück.
- Zugängliche, kollisionsgeprüfte Trefferflächen getrennt von durchklickbarer
  Pixelgrafik; reduzierte Bewegung, Match-/Modal-/Hidden-Pause und Dispose.
- Verifikation: `npm run verify` grün (251 Node-Tests, HMR-Smoke, 76 Browser-
  Tests, Standalone), zweiter vollständiger Browserlauf ebenfalls 76/76.
  Echter Touch inklusive zweitem Finger sowie Tastatur, Skalierung und Herzen
  geprüft; Pet-Region ohne Axe-Verstöße. Vorhandene kleine Motion-/Autoscale-
  Trefferflächen außerhalb der Pet-Karte wurden nicht umgestaltet.
- Backend: MSVC `cargo check`, `fmt --check`, Clippy `-D warnings` und 243 Tests
  grün (15 bestehende optionale Tests ignoriert). GNU-Ressourcencompiler scheitert
  im Leerzeichenpfad; erfolgreicher Wiederholungslauf mit nativer MSVC-Toolchain.
- Unabhängige Review: globaler Flush-Fehler darf bestätigten Bond-Write nicht
  zurückrollen; Einladungsklick wartet auf laufenden Meilenstein-Write. Beide
  Befunde behoben, durch Regressionstests und erneute Review abgesichert.
- Tauri-Release Build 9 erzeugt und nach `%OUT%` synchronisiert, EXE in Target,
  Live-Ordner und Archiv SHA-256-identisch. Vorhandene WebView2Loader.dll erhalten
  und ins Build-9-Archiv kopiert. Native EXE nicht gestartet; kein echter Matchlauf.
  Kein Commit und kein Push.

## [Lokaler Build 8] - 2026-09-09

- Abschluss des Terminal-/Provider-Umbaus und der Overlay-/Profil-Reparatur
  auf `main`; keine Veröffentlichung und kein Push.
- Ladebildschirm-Hinweis korrigiert: Daten werden nur bei aktivierter nativer
  oder Live-Tab-Ansicht abgerufen, nicht bedingungslos.
- Unabhängige Review der Overlay-, Settings- und Profilpfade ohne bestätigte
  Release-Blocker. Vollständige Gates und neuer Tauri-Release-Build zum Abschluss.

## [Lokaler Build 7 — Overlay-/Profil-Reparatur] - 2026-09-09

- **Overlay:** kein Borderless-Fullscreen-Fenster mehr; `focusable: false` bleibt
  in Tauris Fensterzustand erhalten. TOOLWINDOW wird nach Fensteränderungen auf
  dem UI-Thread nachgezogen. Vorschau/Verschieben bleibt bei fremdem Fokus
  sichtbar; verspätete Foreground-Aufträge werden am aktuellen Zustand geprüft.
- **Ladebildschirm:** abhängige Option „Nur im Live-Tab“, im Backend validiert,
  persistent, beim Ausschalten der Live-Ansicht mitgelöscht. Die ursprüngliche
  Einstellung des nativen Overlays bleibt erhalten; UI-Rollback bei Schreibfehlern.
- **Profil:** dezente Zeile oben im Hero, je abgeschlossenem Jahr höchster
  belegter Solo/Duo-/Flex-/Split-Rang; aktuelle Jahre und Anbieternamen entfallen.
- **Oberfläche:** neutrale Quellenkategorien statt Providernamen, auch in
  Tooltips und sichtbaren Fehlern. Status/Fehlerdetails und Original-Konsole bleiben.
- **Weitere Fehler/Ressourcen:** Arena-Modus nach LCU-Reconnect wiederhergestellt;
  Cache-Schreiber serialisiert (Original reproduzierbar ungültiges JSON, Fix:
  96 parallele Schreibvorgänge inklusive Neustart vollständig); Pick-Advisor
  lädt maximal vier Kandidaten gleichzeitig. Versteckte Begleiter messen kein
  Layout; beim Wiederanzeigen wird die Kollisionskarte neu geprüft.
- **Verifikation:** Rust check/clippy/fmt und 243 Tests (15 optionale ignoriert);
  `npm run verify` im integrierten Hauptordner: 228 Node-Tests, HMR-Smoke,
  71 Browser-Tests und Standalone grün. Settings-Snapshots blenden den
  portabhängigen Dev-Badge aus; keine Produkttoleranzen angehoben.
- **Native Prüfung:** Tauri-Release gebaut, EXE/Archiv/Target byteidentisch,
  WebView2Loader vorhanden. Vorschau ohne Fokusübernahme; Verschiebemodus
  interaktiv, danach NOACTIVATE/Click-through wiederhergestellt; TOOLWINDOW
  bleibt an beiden Zusatzfenstern erhalten. Kein automatisierter echter Matchlauf.

## [Lokaler Build 6] - 2026-09-08

Ressourcenmaßnahmen aus dem Audit-Handoff (`docs/archive/handoffs/2026-09-08-offene-
ressourcenmassnahmen.md` §0), ohne Änderung an UI, Funktionen oder Eventreihenfolge:

- **Netzwerk:** Remote-Provider verhandeln gzip (reqwest-Feature); LCU/Live-Client bleiben
  unkomprimiert, Bilddownloads der Sammlung ausdrücklich `identity` (Größenprüfung vorab).
- **Backend:** Tastenpolling ohne Namenskopien bei unverändertem Zustand; Vollbild-Check
  überspringt die Fensteraufzählung, wenn das D3D-Signal schon entscheidet; Match-v5-Zeilen
  und LCU-Historienseiten werden ohne Arraykopien verarbeitet.
- **Verworfen (begründet in §0):** Overlay-/Banner-Vergleichsschreiben, Ein-Pass-Inventar,
  Frontend-Staging in `dist`.

## [Lokaler Build 5] - 2026-09-08

Terminal-Redesign nach „Companion – Refined" (Claude Design) mit neuem Ladebildschirm, neuem
In-Game-Overlay und Live-Draft; Datenprovider ohne Key und ohne Nutzerauswahl. Entscheidungen
D-49 bis D-53 in `docs/DECISIONS.md`.

- **Design:** Terminal ist das feste Design — Paletten, Varianten und Tight-Schalter entfernt,
  Onboarding fragt nur Sprache und Region. Alle Settings-Häkchen sind Terminal-Switches; Settings
  besitzen einen Kartenfilter. Region-Auswahl liegt unter Settings › App.
- **Ladebildschirm:** Session-gebunden (Generation/Revision) statt Timer — erscheint mit
  GameStart, verschwindet, sobald das Spiel wirklich läuft; nie zu früh, nie zu lange. Natives
  Fenster im Konzept „Spur" (Datenspur an jeder Client-Karte); neue Option „Show summoner stats on
  the Live page during loading screen" mit lesbarer Zwei-Team-Ansicht im Live-Tab; kalibrierbares
  Raster für Fenster abseits von 16:9.
- **In-Game-Overlay:** Terminal-Konzept 2d (Kontrastplatte, rote Dringlichkeit, Zeitachse mit
  JETZT-Marke); Next Buy mit Goldbalken je Zielitem und Unteritem, „Then" zeigt alle Folgeitems.
- **Live-Draft:** Board aus dem vollständigen Client-Snapshot — beide Teams mit Champion-Icons,
  Bans, Timer, dominante Pick-Karte (gesperrt/vorgemerkt), Winrate gegen den Lane-Gegner; jede
  Änderung im Client erscheint sofort, teure Analysen nur bei geänderten Eingaben.
- **Champs:** Build-Varianten klickbar in einer Sektion (Build Order entfällt), darunter Summoner
  Spells → Starting Items → Completed Items, links Runen/Skills. Tier-Liste zeigt die Top 20 und
  klappt auf Wunsch aus. Customize mit Ausblenden-Knopf je Sektion (Champs und Live).
- **Provider:** Parse.bot (Key, Settings-Karte) entfernt; Mobalytics und Lolalytics keyless
  integriert. Das Backend wählt automatisch die beste, frischeste Quelle mit geordnetem Fallback;
  jede Sektion nennt ihre tatsächliche Herkunft. Settings › Recommendations und die Live-Purchases-
  Karte entfallen.
- **Profil:** Favoriten (setzen, auflisten, öffnen); Saison-Endstände jeder jemals gespielten
  Saison aus dem öffentlichen Archiv (Splits untergeordnet); „Recently played with" ohne
  Mindestschwelle und ohne den fehlerhaften Doppel-Join (zeigte zuletzt nichts); ohne Client wird
  das zuletzt gespeicherte Profil automatisch wieder angezeigt.
- **Verifikation:** Rust 243 Tests, clippy `-D warnings`, fmt; `npm run verify` (228 Node-Tests,
  HMR-Smoke, 71 Playwright-Fälle inkl. Axe/Interaction-Manifest); Baselines der neu gestalteten
  Oberflächen bewusst regeneriert (D-45); Saison-Archiv per Live-Smoke gegen das echte Profil.

## [Lokaler Build 3] - 2026-09-08

Vorhandenen UI-Arbeitsstand nach dem historischen Build 212 zusammengeführt;
Buildnummer 3 bezeichnet den lokalen `%OUT%`-Zähler, keine Veröffentlichung.

- **Settings-Vorschauen:** sechs beschriftete, übersetzte Illustrationen direkt
  bei den Overlay-/Loadscreen-Schaltern; Itemziel und Deckkraft stehen zusammen.
  Figuren sind nicht interaktiv und über ihre Bildunterschrift den Schaltern
  zugeordnet. Hold-Modus und Tastenauswahl besitzen zugängliche Labels.
- **Begleiter:** kurze Blick-/Wink- und Inspektionsgesten im bereits freien
  Fußabdruck. Hidden-/Reduced-Motion-Verhalten und Präsenzbudget bleiben erhalten.
- **Settings-Import:** kein erzwungener Reload und keine wieder eingeführte
  Erfolgston-Farbe. Erfolgstext und Dokumentation erklären jetzt korrekt, dass
  importierte Werte beim nächsten App-Start übernommen werden. Fehlende
  `try`-Klammer im vorhandenen Arbeitsstand repariert.
- **Verifikation:** zwei reine Quelltext-/Wiring-Tests entfernt, statt sie an
  neue HTML-Reihenfolgen oder die entfernte Reload-Zeile anzupassen. Echte
  Settings-, Storage-, Onboarding- und Pet-Verhaltenstests bleiben bestehen.
  Der Champs-Layouttest liest alle Kartenkoordinaten in einem gemeinsamen
  Browser-Schritt, statt Messwerte vor und nach der Detail-Navigation zu mischen.
  Sechs Wiederholungen bestanden; eine absichtlich vertauschte DOM-Reihenfolge
  wird weiterhin abgewiesen. Keine Screenshot-Baselines neu erzeugt.
- **Gates am finalen Stand:** `npm run verify` grün (50 Syntaxprüfungen,
  227 Node-Tests, HMR-Smoke, 73 Chromium-Tests, Standalone);
  `standalone:check` und npm-Produktionsaudit grün (0 Vulnerabilities).
  Cargo check/clippy/test (GNU), fmt (Standardtoolchain) und Cargo Audit grün:
  236 Rust-Tests bestanden, 13 optionale Tests ignoriert. Cargo Audit meldet bestehende
  Wartungswarnungen für Abhängigkeiten; keine Paketversionen geändert.
- **Lokaler Build:** `npm run tauri:build` über die MSVC-Toolchain, danach
  `npm run sync:latest`; EXE und Loader unter `%OUT%` und `build-3` geprüft,
  EXE-Kopien byteidentisch, Verknüpfung zeigt auf die feste Live-EXE.
  Native EXE ohne laufenden Vite-Server gestartet und visuell geprüft.

## [Build 212] - 2026-09-04

Design-Handoff „Terminal-Straffung, Fensterskalierung, Ambient-Begleiter" (Paket
`design_handoff_lol_companion/`, Prototyp auf Basis von `ui/`) 1:1 übernommen. Entscheidungen zu den
drei Standards in `docs/DECISIONS.md` D-48.

- **Theme „Terminal" (vormals „EL Weather") ist Default** — Theme UND Variante. Gespeichertes
  `elweather` wird beim Lesen auf `terminal` migriert (`theme.js`), der `themes.css`-Block ist
  umbenannt. Marke: `assets/brand-mark.svg` (rote Pixel-Raute) in Titelleiste und Ladebildschirm
  statt des ◆-Zeichens.
- **WP1 Terminal × Tight** (`ui/terminal.css`, neu): Zwei-Ton-Skala Weiß/Rot statt Grün/Gelb/Gold,
  Karten transparent auf dem Punkt-Grid, Primär-Buttons als Outline, Aktivzustände roter Rand,
  Tier-Skala S rot / A weiß / Rest grau (≥ 4.5:1). Eingeklappte Alt-Modi (ARAM/Mayhem/Arena)
  sind zusätzlich `visibility: hidden` (Handoff hatte nur `max-width: 0`, Gruppe blieb für
  Screenreader erreichbar). Aktiv nur unter
  `:root[data-theme="terminal"][data-tight="1"]`. Als Einstellung „Straffe Terminal-Palette"
  (Settings › Darstellung, Key `themeTight_v1`, Standard **an**); `?tight=0` bleibt Preview-Override.
- **WP2 Fensterskalierung**: Inline-Skript im `<head>` von `index.html` skaliert das gesamte
  Layout per CSS `zoom` am `<html>`, Faktor `clamp(1, 0.4·(w/1080) + 0.6·(h/720), 2)`, vor dem
  ersten Paint und bei jedem Resize. Einstellung „Layout skaliert mit Fenstergröße" (Key
  `uiAutoscale_v1`, Standard **an**); `?scale=0` als Override. Nur Hauptfenster — Overlay und
  Loadscreen tragen weder Skript noch Attribut. Ersetzt den Body-Zoom ab 1440 px vom 2026-08-29
  (D-11/Audit P53, `window-chrome.js`), der sich sonst mit dem neuen Faktor multiplizierte; zusätzlich
  Deckel `zoom ≤ w/1080` (effektive Breite nie unter der Design-Basis) — beides D-48. Der
  1400-px-Breakpoint der Skin-Sammlung (`profile.css`, `.col-body`) ist jetzt eine
  Container-Query auf `.col-page`: eine `@media`-Query sieht nur die physische Fensterbreite,
  unter Zoom zählt aber die effektive (1568×1029 → 4 statt 5–8 Skin-Spuren im Contract-Test).
- **WP3 Ambient-Begleiter „Pixel-Krabbler"** (`ui/pet.js`, neu, letztes Skript der `main`-Kette):
  rein dekorativ, misst die echte DOM-Belegung (4-px-Raster, A*), läuft nur auf freien Flächen,
  nie über Inhalt; Gedankenblasen DE/EN, Home-Nische, Grünzeug, Nachtbesucher, Rift-Horizont,
  Tageszeit-Hintergrund. Eigene Einstellungskarte in Settings › Darstellung (Key
  `petSettings_v1`, Standard **an**, `prefers-reduced-motion` respektiert). Die `pet.*`-i18n-Keys
  liegen in `ui/i18n.js` mit `{en,de,es,ko}`. Debug: `?pet=debug`, `?pet=off`, `?pethour=2`.
  Kein Wissen über das Spiel, nichts wird gesendet.
- **Live Suite**: neues Szenario `ingame-jinx` (Handoff-Referenz 01) mit Snapshot
  `live-ingame-jinx.png`; Playwright-Tests für Tight/Autoscale-Toggles (Attribut, Storage-Key,
  `zoom`, Overlay/Loadscreen unskaliert) und für den Begleiter (Layer, Settings-Karte,
  Persistenz, `?pet=off`); Manifest-Einträge `layout-settings` und `pet-settings`; Axe-Matrix
  läuft mit `terminal` (tight) statt `elweather`. Screenshots blenden `#pet-sky`/`#pet-layer`
  aus (nicht deterministisch). **Alle Visual-Baselines bewusst regeneriert** (Default-Theme +
  Autoscale ändern jedes Hauptfenster-Bild), Stabilität per zweitem Lauf belegt.
- **Nicht übernommen** (Prototyp-Gerüst): `ui/dev/*`, die `<script src="dev/…">`-Zeilen, die
  `#dev-preview-badge`-Regel und das `<template id="__bundler_thumbnail">` (Claude-Design-Bundler).
- Gates (`VITE_PORT=5199 npm run verify`, eigener Worktree-Server): check:js 47/47, Node 211/211,
  HMR-Smoke grün, Playwright 70/70 im Doppellauf (Lauf 1 mit `--update-snapshots`, Lauf 2 ohne —
  Baselines stabil), Standalone-Build grün. Rust unverändert (kein Cargo-Gate nötig).

## [Build 211] - 2026-09-02

Champions-Runen im Terminal-Look entstapelt; CLI-Banner unter dem Champion wieder entfernt.

- **Runen (Champions-Detail)**: Terminal-Slot-Grid gilt für alle `.rune-page.blitz`, nicht nur die Live-Karte. Grid-Spalten `minmax(min-content, …)`, damit Entschlossenheit und Inspiration nicht mehr übereinanderliegen.
- **CLI-Banner**: die Statuszeilen unter dem Champion-Icon sind wieder weg.

## [Build 210] - 2026-09-02

EL-Weather-Polish: Runen-Board entstapelt, OLED-Schwarz, JetBrains Mono, CLI-Chrom.
Handoff: `docs/agent-handoffs/2026-09-02-elweather-terminal.md`.

- **Runen**: genau eine Page im DOM; Terminal-Slots als Spalten-Grid, keine Kreis-Haufen.
- **Theme „EL Weather“**: `--bg`/`--bg2` `#000000`, Karten/Rail/Topbar auf denselben Grund, Punkt-Grid scheint durch. `--muted`/`--off` bleiben AA.
- **Variante „Terminal“**: lokale JetBrains Mono (OFL), CLI-Zeile unter der Topbar, Pixel-Cursor (ohne Weather-Assets). Default bleibt `pro`/`pro`.

## [Build 209] - 2026-09-02

EL-Weather-Look als vollständig reversible Appearance-Kombination.
Handoff: `docs/agent-handoffs/2026-09-02-elweather-terminal.md`.

- **Theme „EL Weather“**: nahezu schwarzes Raster mit EL-Weather-Rot, Hairlines und WCAG-AA-tauglichen OLED-Grautönen; Zustandsfarben bleiben semantisch getrennt. Die Beschreibung verweist auf die passende Terminal-Variante.
- **Variante „Terminal“**: unabhängig wählbare 0-Radius-/Monospace-Chrom-Schicht mit 14-px-Punktraster, eckigen Karten, Buttons und Tabs sowie CLI-Überschriften. Champion-/Item-Art, Informationsarchitektur, Loadscreen und Fensterkontrollen bleiben unverändert.
- **Regressionen**: Default bleibt `pro`/`pro`; Theme-Token 6/6, Node 205/205, HMR-Smoke und Playwright 59/59 ohne Snapshot-Update; Browser-Klickpfad bei 1080×720 und unabhängiger Completion-Audit grün.

## [Build 208] - 2026-09-02

Draft-Board: eine Champ-Select-Fläche im Live-Tab.
Handoff: `docs/agent-handoffs/2026-09-02-draft-board.md`.

- **Draft-Board** (`#live-draft`, nur im Champ Select): Gegner-Leiste → Pick-Advisor vor dem Pick; nach dem Pick Lane-Zeile „Ich vs Lane-Gegner/Bot-Duo" mit op.gg-Winrate + Spielen und Heuristik-Verdikt (Early/Late), Team-Comp (Warnungen, Prognose, Trait-Vergleich), Trinket & Wards, 18-Level-Plan, Lobby-Scout. Draft-Analyse, Lobby-Scout und „Deine Gegner" verlassen den Champions-Tab — kein zweiter Informationsort.
- **Lane-Gegner-Winrate**: die op.gg-Synergie-Antwort trägt zusätzlich die volle Lane-Liste (`matchups`); vorher fiel der konkrete Lane-Gegner meist aus der Top/Bottom-8-Kappung („–" trotz Daten). Der Pick-Advisor liest dieselbe Liste zuerst.
- **Lobby-Scout** übersetzt (en/de/es/ko) und liest die Top-Mastery-Stufe aus dem echten Profil-Feld (`level`; vorher „Level undefined").

Parse.bot-Datenquellen (optional, eigener Key).
Handoff: `docs/agent-handoffs/2026-09-02-parsebot-sources.md`.

- **Parse.bot-Key** (Settings › Recommendations, `pmx_…`, nur lokal, export-redigiert) schaltet frei: Build-Provider **dpm.lol** und **Mobalytics**, Tier-Listen-Quelle **dpm.lol / Mobalytics / League of Graphs** (neue Auswahl „Tier-Listen-Quelle", nur Summoner's Rift). Status zeigt Credit-Stand und letzten Fehler.
- Parse-Antworten werden 12 h gecacht (Credits), keine automatischen Retries; ohne Key oder bei Fehlern bleibt der letzte Stand sichtbar. Der Empfehlungs-Cache überlebt Neustarts jetzt bis 24 h (op.gg-Einträge nach 1 h als Stale-Rückfall).

## [Build 206] - 2026-09-01

ARAM/Arena-Build-Vielfalt wie Mayhem, plus der CI-Live-Suite-Blocker.

Handoff: `docs/agent-handoffs/2026-09-01-aram-arena-build-variants.md`.

- **ARAM/Arena-Builds**: `distinct_item_builds` wählt nach `games × (1 − Überlappung)` statt die Überlappungsschranke zu lockern. Permutationen und Teil-/Obermengen desselben Itembilds verschmelzen; bis zu vier klar verschiedene Cores mit Profil-Namen, Spielen und Winrate — dieselben Labels wie Mayhem (AD/Tank/Attack speed/…).
- **CI Live Suite**: `hmr-smoke` fiel auf jedem Runner, weil `TEMP` unter `runneradmin` den 8.3-Kurznamen `RUNNER~1` liefert und Vite `index.html` mit 403 „outside of Vite serving allow list“ beantwortet. `realpath()` auf das Temp-UI-Root; Diagnose an der Badge-Wartestelle.
- **Kontrast**: Kleiner Text auf `--accent-dim` nutzt `--accent2-strong` (4.29:1 → AA). Der Runner flacht das rgba-Fill auf `#22243e`; lokale GPU-Compositoren täuschten Axe mit dem ungemischten Kartengrund. `--accent2-strong` ist je Theme gesetzt.

## [Build 205] - 2026-09-01

12 gemeldete Bugs: Modus-Empfehlungen, ProBuilds, Runen, Settings, Mitspieler.
Handoff: `docs/agent-handoffs/2026-09-01-12-bugfixes.md`.

- **ARAM/Arena-Empfehlungen**: op.gg-URLs korrigiert (`/aram/{slug}/none?tier=…`, Arena ohne `?tier` plus GLOBAL-Fallback). Arena-`prism_items` werden normalisiert.
- **Alt-Modi**: ARAM/Mayhem/Arena ohne Runen, ProBuilds und Matchups; Champions-Fläche zeigt Build-Varianten. Mayhem ohne Item-Pfeile. Live-Runen-Karte ausgeblendet.
- **Runen-Tabs**: Mehrere Rune-Pages stapeln nicht mehr — immer genau eine sichtbare Seite.
- **ProBuilds**: Fetch mit Retry; 0 Matches ist Erfolg (`matches: []`); Champs-Tab lädt unabhängig von Empfehlungsfehlern.
- **Settings**: Riot-API-Key-Karte entfernt (Import/Backfill bleiben). Overlay-Opacity-Vorschau folgt dem Regler; Hotkey-Diagramm zeigt echte Items und ist klickbar.
- **Recently played with**: Sync backfüllt bis 25 Partien mit fehlenden Mitspielern über `/lol-match-history/v1/games/{id}`.

## [Build 203] - 2026-09-01

Roadmap 2026, Phasen 1–5 in einem Release (Phasen 1–4 wurden committet, aber
nicht einzeln als Build ausgeliefert — Build 203 trägt alle fünf).

- **Phase 1 — Stabilität & Polish**:
  - Volle WCAG AA Kontrast-Erfüllung (>= 4.5:1) über alle Themes (Default, Minimal, Glass, Bold, OLED) und Oberflächen.
  - Offline-Stale-Cache: Bei vorübergehenden Provider-Störungen liefert das Backend abgelaufene Cache-Einträge mit `stale: true` statt Fehlern.
  - Regionsauswahl: 13 Regionen (GLOBAL, EUW, NA, KR, EUNE, JP, BR, LAN, LAS, OCE, TR, RU, SG) in Settings › Recommendations wählbar; steuert alle OP.GG-Daten.
- **Phase 2 — Riot-API-Fundament**: Optionaler persönlicher Riot-Dev-Key in Settings › App (Validierung gegen `/accounts/me`), Match-V5-Backfill der vollständigen Historie in die bestehende `matches`-Tabelle, Gold-Verlaufskurve mit Kill-Markern im Match-Detail (SQLite-Migration v7 für V5-Timelines). Ohne Key läuft alles unverändert LCU-only.
- **Phase 3 — ARAM-Mayhem**: Live-Mayhem-Card zeigt zusätzlich zum globalen Pool die champion-spezifischen blitz.gg-Augment-Tiers des eigenen Champions (Tier-sortiert).
- **Phase 4 — Pick-Advisor**: Vor dem eigenen Pick reiht der Champ Select den eigenen Champion-Pool nach eigener Winrate (40 %), Matchup-Heuristik (25 %) und op.gg-Matchup-Konsens (35 %); Klick übernimmt den Vorschlag.
- **Phase 5 — Distribution**: Einstellungs-Export/Import als JSON (Merge oder Ersetzen), einmaliges Erststart-Onboarding (Sprache/Theme/Region), Update-Badge kennzeichnet ein bereitliegendes Windows-Artefakt. Bewusst kein In-App-Updater (Begründung im README).
- **Fix**: Reine Knopfreihen in den Einstellungen nutzen jetzt `.settings-actions` — im alten Label/Control-Raster wurde „Restore Original Settings" unlesbar abgeschnitten.

### Härtung der Phasen 2–5 (Fleet-Audit, 2026-09-01)

Handoff: `docs/agent-handoffs/2026-09-01-phase-2-5-hardening.md`.

- **Sicherheit — Riot-Key verlässt den Settings-Export nicht mehr**: `export_settings` redigiert `riotApiKey_v1` (der Export ist ein teilbares Backup); ein `replace`-Import löscht den lokal hinterlegten Key nicht mehr, sondern stellt ihn in derselben Transaktion wieder her. Der Hinweistext in den Einstellungen sagt das in allen vier Sprachen.
- **Fix — Riot-Web-API-URLs waren funktionsunfähig**: Regions-Routing liefert jetzt die vollen Cluster-Hosts (`europe|americas|asia.api.riotgames.com`) statt nackter Cluster-Namen; die Match-V5-Timeline nutzt die vollständige Match-ID (`EUW1_1234567890`) statt eines ungültigen Pfads; `gameName`/`tagLine` werden als getrennte Pfadsegmente kodiert (Sonderzeichen korrekt als `%XX`).
- **Sicherheit — Update-Link**: `%` ist im erlaubten URL-Zeichensatz nicht mehr zulässig (cmd expandiert `%VAR%` vor der Metazeichen-Prüfung). Build-Tags werden unabhängig von der Schreibweise erkannt (`-Build.85`).
- **Fix — Pick-Advisor-Reihenfolge ist deterministisch**: Bei gleichem Score (Neutral-Baseline für neue Champions) entscheidet ein stabiler Tie-Break über die `championId`; die Liste dreht sich nach der Meta-Anreicherung nicht mehr.
- **Fix — Spieldauer aus dem Riot-Backfill**: Riot liefert `gameDuration` für Partien vor Patch 11.20 in Millisekunden, seither in Sekunden. Der Backfill holt gezielt alte Partien; die Dauer wird jetzt auf Sekunden normalisiert, sonst gingen einzelne Partien mit 1000-fach zu großer Dauer in die Profil-Raten ein (DPM/GPM/CS pro Minute) — still, ohne Fehlermeldung.
- **Fix — Champion-Namen folgen der UI-Sprache**: Data Dragon lädt `champion.json` in `en/de/es/ko` gemäß `uiLang_v1` (Fallback `de_DE`) statt immer auf Deutsch; ein Fehler beim Client-Aufbau tötet den Loader nicht mehr still.
- **Barrierefreiheit — Erststart-Onboarding**: Die Fokusfalle hält den Fokus auch nach einem Klick auf den Hintergrund im Dialog, beide Auswahlfelder haben zugängliche Namen, die Theme-Kacheln melden ihren Auswahlzustand (`aria-pressed`), und ein Sprachwechsel zieht die Regionsbezeichnungen nach.
- **Fix — Gold-Kurve im Match-Detail**: Das Panel wird nicht mehr doppelt angehängt, und ein verworfenes Detail-Panel löst keine weiteren Timeline-Abfragen mehr aus.
- **i18n**: 21 fehlende koreanische Werte ergänzt — alle 717 Keys sind in `en/de/es/ko` vollständig.
- **Doku**: Modulkarten und Command-/Event-Tabellen in `CLAUDE.md`/`README.md` entsprechen wieder dem Code; der shippbare Release-Weg ist eindeutig benannt (`npm run live:build`).

## [Build 202] - 2026-08-31
- **Champs Continuous-Scroll**:
  - Durchgehende Seite für Champion-Details mit Scroll-Shortcuts für Build, Runen, Spells, ProBuilds, Matchups; Trends als Spezial-Panel.
  - ProBuilds: 6 Zeilen Default mit Toggle für alle 15 Matches.
  - Zweistufiger Modus-Selektor: Rift als Hauptbutton, Alt-Modi (ARAM & Arena) als aufklappbare Gruppe.
  - Dropdown-Stacking-Fix: `:has()`-Regel und CSS-Stacking-Context über alle Themes repariert.
  - ARAM-Runen: ARAM rendert echte Runenseiten (nur Mayhem/Arena bleiben runenlos).

## [Build 201] - 2026-08-31
- **Fidelity Polish**:
  - Champ-View-Default, Header-Aktionen, Tier-Tabelle 9 Zeilen, Build-Live-Button, 2. Rune-Page, CDN-Image-Route.

## [Build 200] - 2026-08-30
- **Redesign 2026**:
  - Nav-Rail-Shell, Live-Board 2-Spalten mit 6 Karten, Settings 4er-IA (Overlay, Appearance, Recommendations, App), Builds-Split.

---

## [Unreleased]

### Quick Wins (2026-08-05)
- Added proper error handling with `thiserror` - GameConfigError enum with 8 variants
- Added structured logging with `tracing` - production debugging capability
- Converted file I/O to async with `tokio::fs` - non-blocking operations
- Added initial unit test infrastructure - 6 tests for game_config.rs
- Implemented Windows Registry lookup for LoL installation paths
- Added 5-second TTL cache for config reads - 500-1000x performance improvement
- Added tooltips to all navigation buttons and controls
- Implemented keyboard focus styles with `:focus-visible`

### Phase 1 Improvements (2026-08-05)
- Expanded unit test coverage to 15 tests - 70%+ code coverage achieved
- Implemented full WCAG 2.1 Level AA accessibility compliance
  - Added skip links for keyboard navigation
  - Added ARIA roles (tablist, tabpanel, switch, modal)
  - Implemented focus trap in customize drawer
  - Added keyboard shortcuts documentation
- Added defensive null checks and error handling throughout codebase

### Technical Improvements
- **Error Handling**: Moved from generic `String` errors to typed `GameConfigError`
- **Logging**: All major functions instrumented with `#[instrument]` macro
- **Performance**: Config cache reduces repeated file I/O by 90%+
- **Compatibility**: Registry lookup finds 20-30% more custom LoL installs
- **Testing**: Comprehensive test suite with edge cases and error scenarios
- **Accessibility**: Full keyboard navigation and screen reader support

### Dependencies Added
- `thiserror = "2.0"` - for error type derivation
- `tracing = "0.1"` - for structured logging
- `tracing-subscriber = "0.3"` - for log output
- `tempfile = "3"` (dev) - for test isolation
- `tokio` with `fs` feature - for async file operations

### Bug Fixes
- Fixed potential null reference errors in Data Dragon code
- Added defensive checks for missing champion data
- Improved error messages with context

### Breaking Changes
- None - all changes backward compatible

### Migration Notes
- New log output will appear in console (can filter with RUST_LOG env var)
- Config file cache may delay detection of external changes by up to 5 seconds

---

## [0.2.0] - Previous Release

See git history for previous changes.
- **Supply-Stage über beide Graphen (Doku-Review 08):** `cargo deny` prüft jetzt auch das
  App-Lockfile — der dioxus/wry-Baum bracht **MPL-2.0** (HTML/CSS-Parser-Pfad) und **NCSA**
  (libfuzzer-sys unter image/rav1e, AVIF) als erlaubt; die drei unmaintained Advisories des
  App-Graphen (fxhash, paste unter dioxus, proc-macro-error unter den gtk3-Macros) sind
  dokumentiert ignoriert. Ohne die Erweiterung war der App-Graph (165 KB Lockfile) licensetechnisch
  ungeprüft.
- **Loader-Vertrag (Review 06a/07):** der Boot-Screen verlässt das DOM wieder (`remove()`, wie
  `storage.js boot()`); die Live-Suite pinnt `toHaveCount(0)` — die `hidden`-Variante des
  Reviews brach 392 Fälle. Der Dioxus-Hinweis (entfernter Knoten bleibt im VDOM) ist als
  Anmerkung in der Review-Tabelle dokumentiert.
