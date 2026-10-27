# Augment-Bewertungen: Diagnose des aktuellen Companion-Pfads

Stand: 10. Oktober 2026. Untersucht wurde der lokale, noch nicht committete
Build-23-Stand. Produktdateien wurden für diese Diagnose nicht geändert.
Öffentliche Providerseiten wurden ohne Anmeldung per GET geladen. Die
Bildprüfung nutzte vorhandene, ausdrücklich zugeordnete League-Aufnahmen vom
23. September; es wurde keine neue Live-Aufnahme gestartet.

## Ergebnis

Der aktuelle Kartendetektor erkennt die vorhandenen echten Arena- und
Mayhem-Auswahlen. Die Bewertungskette übernimmt jedoch keine Champion-Tiers.
Bei unbekannter Variante bleiben nur allgemeine Modus-Tiers auf wenigen Queues
übrig; bei einer expliziten Variante lädt die Runtime überhaupt keine Tiers.
Das ist mit echten öffentlichen Antworten und unverändertem Produktionscode
reproduziert. Es ist keine bestätigte vollständige native Abnahme.

Ein konkretes Beispiel: **From Beginning To End**, CommunityDragon-ID **1038**,
hat auf der aktuellen öffentlichen Jinx-Mayhem-Seite **S**, in der allgemeinen
Mayhem-Liste dagegen **A**. Companion kann im erlaubten unbekannten
Mayhem-Kontext ausschließlich das allgemeine A übernehmen. Der vorhandene
Champion-Index wird im Runtime-Lader mit `null` gespeist.

## Öffentliche Daten und Reproducer

Die folgenden Antworten wurden am 10. Oktober lokal geladen und mit
`augment_tiers::parse_champion_tiers` beziehungsweise `parse_mode_tiers`
ausgewertet:

| Quelle | Erkannte Einträge |
|---|---:|
| [Blitz: Arena-Modusliste](https://blitz.gg/lol/arena-augments) | 278 |
| [Blitz: Jinx Arena](https://blitz.gg/lol/champions/jinx/arena) | 34 |
| [Blitz: Mayhem-Modusliste](https://blitz.gg/lol/aram-mayhem-augments) | 216 |
| [Blitz: Jinx Mayhem](https://blitz.gg/lol/champions/jinx/aram-mayhem) | 18 |
| [CommunityDragon: englischer Katalog](https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/cherry-augments.json), Arena-IDs | 272 |
| Derselbe Katalog, Mayhem-IDs | 282 |

Der deutsche Katalog wurde ebenfalls öffentlich geladen. Innerhalb der jeweils
getrennten englischen Moduskataloge gab es keine doppelten exakten Namen.
Alle 216 Mayhem-Providernamen konnten nach der bestehenden Tier-Normalisierung
einem Mayhem-Katalognamen zugeordnet werden.

Lokale Diagnoseartefakte liegen unter
`archive/repair-evidence/augment-provider-diagnosis/`:

- `run-probe.cjs` und `results.jsonl`: Provider- und Runtime-Vertragsprüfung.
- `build-offline-probe.cjs` und `offline-augment-probe.exe`: Bildprüfung mit
  aktuellen Produktionsmodulen und dem bestehenden `augment_probe.rs`.
- `fixture-results.json`: Ergebnis des unveränderten Repository-Fixturechecks.
- `arena-mode.html`, `mayhem-mode.html`, `jinx-arena.html`, `jinx-mayhem.html`,
  `cherry-en.json` und `cherry-de.json`: die öffentlichen Antworten.

`run-probe.cjs` extrahiert `TierIndex`, `load_tiers`, den Ausdruck für
`tier_supported` sowie `Context` und `envelope` direkt aus den aktuellen
Quelldateien. Die Parser, Bildfunktionen und SelectionState werden als
unveränderte Rust-Module eingebunden. Lediglich der Tauri-AppHandle und der
Netzwerkcache sind im isolierten Lader-Replay durch eine bereits geparste frische
öffentliche Modusantwort ersetzt. Der Replay behauptet keine echte
LCU-Sitzung, OCR-Beobachtung oder geladene native App.

Reproduktion aus der Repository-Wurzel:

```powershell
node archive/repair-evidence/augment-provider-diagnosis/run-probe.cjs
node archive/repair-evidence/augment-provider-diagnosis/build-offline-probe.cjs
node tools/augment-probe/check-fixtures.mjs `
  'C:\Users\miche\Desktop\arena-capture-2026-09-23' `
  'archive/repair-evidence/augment-provider-diagnosis/cherry-en.json' `
  'archive/repair-evidence/augment-provider-diagnosis/offline-augment-probe.exe' `
  tools/augment-probe/fixtures-2026-09-23.json
```

Die Diagnose wurde mit der bereits installierten GNU-Rust-Toolchain und deren
vorhandenen gelockten Abhängigkeiten kompiliert. Der normale Cargo-Example-Build
scheiterte vorher in der Tauri-Ressourcenerzeugung an `windres`/`gcc` mit
`unrecognized command-line option '-\'`. Die anschließende direkte
Rust-Kompilierung der aktuellen Module und des unveränderten Examples bestand.
Ein Build dieser Diagnose ist keine Produktfreigabe.

## Die Vertragslücke liegt an mehreren Übergängen

1. **Provider verlangt eine benannte Variante, obwohl die Quelle sie nicht
   belegt.** `augment_provider::Context::new` weist `None` zurück.
   `fetch` akzeptiert nur `standard`; `envelope` kopiert diese angefragte
   Variante in die Antwort. Die öffentliche URL trägt keine Variante, und der
   HTML-Parser belegt keine getrennte Standard-/Bravery-/Custom-Population.
   `standard` ist dadurch eine Anforderung des lokalen Vertrags, kein aus der
   Quelle gewonnener Beleg (`augment_provider.rs:27,192,209`).
2. **Runtime ruft den Championprovider nicht auf.** `load_tiers` lädt nur
   `MayhemTiers::pool` und ruft danach
   `TierIndex::from_envelopes(&Value::Null, ...)` auf. `Some(variant)` führt
   sofort zum leeren Index (`augment_overlay.rs:663`).
3. **Der Startpfad schließt zusätzlich Kontexte aus.** `tier_supported` ist nur
   für `variant == None` und Arena 1700/1710 oder Mayhem 2400 gesetzt. Arena
   1740 und Mayhem 3270 erreichen den Quellenabruf gar nicht
   (`augment_overlay.rs:612,638`).
4. **Der Index lässt Championdaten bei unbekannter Variante nicht zu.** Selbst
   wenn man die echte Jinx-Antwort direkt übergibt, enthält der Champion-Index
   bei `None` null Einträge. Bei `Some("standard")` enthält er dagegen 34
   Arena- beziehungsweise 18 Mayhem-Einträge. Genau dieser Kontext wird vom
   Runtime-Lader zurückgewiesen (`augment_overlay.rs:106`).
5. **Backend und Frontend besitzen dieselbe weitere Sperre.**
   `SelectionState::apply_rating` und `AugmentSelection.rating` erlauben bei
   `modeVariant:null` nur allgemeine Modus-Tiers auf 1700/1710/2400. Ein Fix
   ausschließlich am Lader reicht daher nicht aus
   (`augment_selection.rs:504`, `ui/augment-selection.js:97`).

| Replay-Kontext | Runtime lädt? | Runtime Champion | Runtime Modus | Champion-Index bei direkter passender Übergabe |
|---|---|---:|---:|---:|
| Arena 1700, Variante unbekannt | ja | 0 | 278 | 0 |
| Arena 1740, Variante unbekannt | nein | 0 | kein Abruf | 0 |
| Arena, Variante `standard` | nein | 0 | 0 | 34 |
| Mayhem 2400, Variante unbekannt | ja | 0 | 216 | 0 |
| Mayhem 3270, Variante unbekannt | nein | 0 | kein Abruf | 0 |
| Mayhem, Variante `standard` | nein | 0 | 0 | 18 |

Die Queue-Sperren sind ausdrücklich in D-59 dokumentiert. Sie pauschal zu
entfernen würde die bestehende Provenienzregel verletzen. Die notwendige
Änderung ist ein belegbarer Quellpopulationsvertrag, der Spieler-Variante und
Anwendbarkeit einer Champion-/Modus-Basisbewertung getrennt beschreibt.

Die aktuelle öffentliche
[Riot-Queueliste](https://static.developer.riotgames.com/docs/lol/queues.json)
nennt 1700/1710 als Arena und 2400 als ARAM: Mayhem; 1740/3270 stehen dort
nicht. Der autorisierte historische LCU-Mitschnitt belegt jedoch 1740 als
**Bravery Arena**, `gameMode:CHERRY`, `modeVariant:null`. Der dazugehörige
Live-Mitschnitt liefert `rawChampionName:game_character_displayname_Kled`.
Der separate Mayhem-Mitschnitt belegt 2400, `gameMode:KIWI` und ebenfalls
`modeVariant:null`. Eine fehlende benannte Variante ist damit ein tatsächlich
beobachteter API-Zustand.

## Kartenerkennung auf echten Bildern

`shots/000717.jpg` und `shots/001545.jpg` wurden zunächst visuell geprüft.
Beide zeigen eine offene Auswahl mit drei lesbaren Karten. Danach bestand der
unveränderte Fixturecheck mit frischem englischem CommunityDragon-Katalog:

| Bild | Modus | Ergebnis |
|---|---|---|
| `000717.jpg` | Arena | Goliath 41, Dematerialize 171, Jeweled Gauntlet 48 |
| `000725.jpg` | Arena | Goliath, Lightning Strikes, Jeweled Gauntlet |
| `000729.jpg` | Arena | Goliath, Lightning Strikes, Clown College; rechte Karte vergrößert |
| `001165.jpg` | Arena | Blade Waltz, Goliath, Dual Wield |
| `000005.jpg` | Arena | Drei Itemkartenrahmen, korrekt keine Augment-Identität |
| `001545.jpg` | Mayhem | Porcupine 2139, Apex Inventor 1002, Recursion 1068 |

Ergebnis: **6 von 6 Fällen bestanden**, darunter fünf vollständige echte
Drei-Augment-Angebote. Die ersten gemessenen Laufzeiten betrugen 255–330 ms je
Offlinebild. Diese Probe führt zusätzlich Szenen-OCR aus; ihre Zeit ist weder
die Runtime-Ticklatenz noch ein nativer p95-Messwert.

Bei 2560×1440 beträgt die aktuelle ROI `(512,172,1536,835)`.
Im Arena-Bild 717 wurden unter anderem der linke Rahmen
`(592,239,430,710)` und der rechte Rahmen `(1537,230,431,714)` gemessen.
Im Mayhem-Bild 1545 lagen die Außenrahmen bei `(583,257,429,684)` und
`(1559,251,433,692)`. Diese vollständigen Rahmen liegen innerhalb der ROI;
die dortige Beschneidung ist für diese echten Fälle kein Fehler.

Die benachbarten Arena-Bilder 714–716 bestätigen den Einstieg: 714 hat keine
erkannten Karten; 715 und 716 bereits jeweils drei Rahmen und drei Namen.
Die Zustandsmaschine verlangt keinen zuvor erkannten geschlossenen Dialog:
Eine gültige `Visible`-Beobachtung erzeugt aus `Idle` direkt ein Angebot.
Die Runtime wartet vor OCR lediglich auf zwei ausreichend stabile Namensbänder.

`text_key` normalisiert Groß-/Kleinschreibung und Leerraum. Der OCR-Abgleich
bleibt exakt; `tier_key` entfernt zusätzlich Satzzeichen für den
Providerabgleich. Lokalisierte Namen bestimmen die erkannte Katalog-ID, der
englische Name derselben ID ist der Provider-Schlüssel. In den geprüften echten
Bildern funktionierte diese Zuordnung. Eine neue deutsche In-Game-Auswahl
wurde damit nicht geprüft.

## Weitere abgegrenzte Beobachtungen

- Die aktuelle Arena-Modusseite enthält 35 Karten mit Provider-IDs ab 1000,
  darunter Warlock Juicebox 2132 und Final Form 1344. Diese Namen fehlen im
  Arena-Katalogausschnitt; 243 von 278 Modusnamen passen zum Arena-Katalog.
  Die URL allein rechtfertigt deshalb keine blinde Umdeutung aller Provider-IDs
  in Arena-IDs. Der jetzige Namensabgleich gegen den getrennten Katalog
  übernimmt diese 35 Einträge nicht als erkannte Arena-Karten.
- Der Champion-Slug Wukong wurde öffentlich gegengeprüft:
  `/monkeyking/arena` leitet auf `/MonkeyKing/arena` um und liefert 200;
  `/wukong/arena` liefert 404. Der bestehende fallunabhängige Pfadvergleich
  akzeptiert den korrekten Data-Dragon-Slug. Hier wurde kein Fehler gefunden.
- `read_cards` speichert bei erfolgreicher OCR mit keinem Namensmatch
  `Ok(None)` die gelesene Signatur. Ein unverändertes Band wird danach nicht
  erneut gelesen (`augment_overlay.rs:1009`). Das ist ein nachvollziehbares
  Erholungsrisiko, aber mit den hier geprüften echten Angeboten wurde kein
  dauerhaft verlorener Name reproduziert. Kein Fix auf dieser Beobachtung
  allein.
- Die bereits vorhandene 60-Sekunden-Tiererneuerung samt generationsgebundenem
  Commit ist im aktuellen Build enthalten. Die ältere Auditbeschreibung eines
  ausschließlich einmaligen Abrufs trifft auf diesen Stand nicht mehr zu.

## Priorität für die Umsetzung

1. **Quellpopulation und Spieler-Variante trennen.** Champion-/Modus-Basis und
   eventuelle variantenspezifische Bewertungen müssen ihre eigene belegte
   Anwendbarkeit tragen. Weder `null` noch ein vom Aufrufer eingesetztes
   `standard` darf einen Quellbeleg vortäuschen. Das betrifft Provider-Envelope,
   TierIndex, SelectionState und Frontend gemeinsam.
2. **Den Championpfad tatsächlich anschließen.** Verifizierte Champion-ID,
   kanonischer Slug und Modus müssen den Providerabruf bestimmen. Champion-Tier
   hat Vorrang; allgemeine Modusdaten sind ein ausdrücklich beschrifteter
   Fallback desselben Providers. Der echte Jinx-Fall S gegen A eignet sich als
   Regression, weil er einen wirklichen Verhaltensunterschied zeigt.
3. **Providerübernahme vollständig durchführen.** TierIndex hardcodiert aktuell
   `blitz.gg`; eine Übernahme der Mayhem-Daten aus ProviderDeepDive benötigt
   zusätzlich einen echten normalisierten Providervertrag. Provider und Skala
   eines Angebots dürfen nicht unbemerkt vermischt werden. Arena-Blitz und der
   Mayhem-Provider brauchen jeweils ihren eigenen dokumentierten Kontext.
4. **Quellen- und Capture-Prüfung getrennt abnehmen.** Ein vorhandener
   Quellenindex muss bei einer echten erkannten Auswahl Bewertungen liefern.
   Dann folgen native WGC-Prüfung während sichtbarer Karten, Reroll,
   Einklappen/Wiederöffnen, Alt-Tab, DPI und tatsächliche Badge-Geometrie. Die
   bestandenen Offlinebilder ersetzen diese Schritte nicht.

Nach Produktänderungen bleiben `npm run verify` sowie die vorgeschriebenen
Rust-Gates verbindlich. Diese reine Diagnose hat keine vollständigen
Produktgates erneut ausgeführt und keinen Push ausgelöst.
